"""Tests of the always-run gate. Run: python3 tools/always-gate/tests/test_gate.py   (Python 3.11 or newer; no network)

Every case is a list of what GitHub shows for one commit, judged by gate.py's own functions, with a fake `gh` that
records every request, so no case needs the network. The gate's own workflow is workflow 1 in every case; its own
runs (started by the events that run from main) must never count.
"""
from __future__ import annotations

import fnmatch
import json
import re
import sys
import unittest
from dataclasses import replace
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import gate  # noqa: E402
from gate import Check, GateError, Own, Required, Run, Snapshot, Status  # noqa: E402

GATE_WORKFLOW = 1  # the gate's own workflow id
GATE_NAME = "Gate - all checks"  # the gate's own workflow name
GATE_JOB = gate.CONTEXT  # "All checks pass": the status's name; no job of the gate's workflow has it
OWN = Own(run_id=100, workflow_id=GATE_WORKFLOW)
T0 = "2026-12-01T10:00:00Z"
T0_EPOCH = gate.parse_time(T0)
# The answer GitHub gave to the sweep's query for the repository's open pull requests (2 pages, cut to a few of them): see
# Pulls. Recorded 5 Dec 2026; the pull requests are real, among them one each of failure, pending and success.
RECORDED_PULLS = json.loads((Path(__file__).resolve().parent / "graphql_pulls.json").read_text(encoding="utf-8"))
SWEEP_CRON = "7,17,27,37,47,57 * * * *"  # the schedule of the sweep (always-gate.yml)
AUDIT_CRON = "41 3 * * *"  # and of the audit


def at(seconds: float) -> str:
    """The time `seconds` after T0, as GitHub writes it."""
    return datetime.fromtimestamp(T0_EPOCH + seconds, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def run(id: int, name: str, workflow: int, status: str = "completed", conclusion: str | None = "success", created: str | None = None, attempt: int = 1, event: str = "pull_request") -> Run:
    """A workflow run. Unless `created` says otherwise it was created in the order of its id."""
    return Run(id, name, workflow, status, conclusion, suite_id=id * 10, created_at=created if created is not None else f"{id:08d}", attempt=attempt, event=event)


def check(id: int, name: str, run: Run | None, status: str = "completed", conclusion: str | None = "success") -> Check:
    return Check(id, name, status, conclusion if status == "completed" else None, run.suite_id if run else None)


def own() -> tuple[Run, Check]:
    r = run(100, GATE_NAME, GATE_WORKFLOW, "in_progress", None, event="pull_request_target")
    return r, check(1000, "Judge the checks", r, "in_progress")


def snap(*parts) -> Snapshot:
    """A snapshot with the gate's own run and job, plus the given runs, checks and statuses."""
    r, c = own()
    s = Snapshot([r], [c], [])
    for p in parts:
        {Run: s.runs, Check: s.checks, Status: s.statuses}[type(p)].append(p)
    return s


class Verdicts(unittest.TestCase):
    def judge(self, *parts):
        return gate.judge(snap(*parts), OWN)

    def test_all_passed(self) -> None:
        kernel = run(200, "Kernel", 2)
        v = self.judge(kernel, check(2000, "Format and lints", kernel), check(2001, "Test", kernel, conclusion="skipped"), check(2002, "Docs", kernel, conclusion="neutral"))
        self.assertTrue(v)
        self.assertEqual(v.passed, 3)
    def test_the_gates_old_startup_failures_and_scheduled_runs_are_not_counted(self) -> None:
        # Its `pull_request_target` runs ended startup_failure from 3 Dec 2026 on commits that are still open, and its
        # scheduled runs may share a commit with main's tip: none of them is another check's failure.
        old = run(101, GATE_NAME, GATE_WORKFLOW, "completed", "startup_failure", event="pull_request_target")
        scheduled = run(102, GATE_NAME, GATE_WORKFLOW, "in_progress", None, event="schedule")
        kernel = run(200, "Kernel", 2)
        v = self.judge(old, scheduled, kernel, check(2000, "Tests", kernel))
        self.assertTrue(v, v)
        self.assertEqual(v.passed, 1)
        # A run of the gate's file that a pull request started with its own code IS counted.
        theirs = run(103, GATE_NAME, GATE_WORKFLOW, "completed", "startup_failure", event="pull_request")
        self.assertEqual(len(self.judge(theirs, kernel, check(2000, "Tests", kernel)).failed), 1)
    def test_a_running_check_is_pending(self) -> None:
        kernel = run(200, "Kernel", 2, "in_progress", None)
        for status in ("queued", "in_progress", "waiting", "requested", "pending"):
            v = self.judge(kernel, check(2000, "Tests", kernel, status))
            self.assertFalse(v, status)
            self.assertFalse(v.failed, status)
            self.assertTrue(v.pending, status)
    def test_a_run_with_no_jobs_yet_is_pending(self) -> None:
        v = self.judge(run(200, "Kernel", 2, "queued", None))
        self.assertEqual(len(v.pending), 1)
    def test_every_bad_conclusion_fails(self) -> None:
        for conclusion in ("failure", "cancelled", "timed_out", "action_required", "startup_failure"):
            kernel = run(200, "Kernel", 2)
            v = self.judge(kernel, check(2000, "Tests", kernel, conclusion=conclusion))
            self.assertEqual(len(v.failed), 1, conclusion)
    def test_one_failure_among_passes_fails(self) -> None:
        kernel = run(200, "Kernel", 2)
        v = self.judge(kernel, check(2000, "A", kernel), check(2001, "B", kernel, conclusion="failure"), check(2002, "C", kernel))
        self.assertEqual(v.failed, ["Kernel: B (failure)"])
    def test_a_failed_job_is_not_forgiven_by_a_newer_pass_unless_it_is_the_guard(self) -> None:
        a = run(200, "Kernel", 2)
        b = run(201, "Kernel", 2)
        v = self.judge(a, b, check(2000, "Tests", a, conclusion="failure"), check(2001, "Tests", b))
        self.assertEqual(v.failed, ["Kernel: Tests (failure)"])
    def test_cancelled_is_forgiven_by_a_newer_pass_of_the_same_job(self) -> None:
        a = run(200, "Kernel", 2, conclusion="cancelled")
        b = run(201, "Kernel", 2)
        v = self.judge(a, b, check(2000, "Tests", a, conclusion="cancelled"), check(2001, "Tests", b))
        self.assertTrue(v)
        self.assertEqual(len(v.ignored), 1)
    def test_cancelled_is_not_forgiven_by_a_pass_of_another_job_or_workflow(self) -> None:
        a = run(200, "Kernel", 2, conclusion="cancelled")
        b = run(201, "Kernel build", 3)
        v = self.judge(a, b, check(2000, "Tests", a, conclusion="cancelled"), check(2001, "Build", b), check(2002, "Tests", b))
        self.assertEqual(v.failed, ["Kernel: Tests (cancelled)"])
    def test_cancelled_is_not_forgiven_by_an_older_pass(self) -> None:
        a = run(200, "Kernel", 2)
        b = run(201, "Kernel", 2, conclusion="cancelled")
        v = self.judge(a, b, check(2000, "Tests", a), check(2001, "Tests", b, conclusion="cancelled"))
        self.assertEqual(v.failed, ["Kernel: Tests (cancelled)"])
    def test_cancelled_while_a_newer_run_is_going_waits_for_it(self) -> None:
        a = run(200, "Kernel", 2, conclusion="cancelled")
        b = run(201, "Kernel", 2, "in_progress", None)
        v = self.judge(a, b, check(2000, "Tests", a, conclusion="cancelled"), check(2001, "Tests", b, "in_progress"))
        self.assertFalse(v.failed)
        self.assertEqual(len(v.pending), 3)  # the cancelled job waits, and so do the running job and its workflow run
    def test_cancelled_is_forgiven_by_a_newer_skipped_or_neutral_run_of_the_same_job(self) -> None:
        # A label starts a workflow whose jobs are skipped by their `if`; the run it replaced was cancelled.
        for conclusion in ("skipped", "neutral", "success"):
            a = run(200, "Variants", 6, conclusion="cancelled")
            b = run(201, "Variants", 6)
            v = self.judge(a, b, check(2000, "Native", a, conclusion="cancelled"), check(2001, "Native", b, conclusion=conclusion))
            self.assertTrue(v, conclusion)
            self.assertEqual(len(v.ignored), 1, conclusion)
    def test_cancelled_is_not_forgiven_by_a_newer_run_that_also_failed_or_was_cancelled(self) -> None:
        for conclusion in ("failure", "cancelled", "timed_out"):
            a = run(200, "Kernel", 2, conclusion="cancelled")
            b = run(201, "Kernel", 2, conclusion="failure")
            v = self.judge(a, b, check(2000, "Tests", a, conclusion="cancelled"), check(2001, "Tests", b, conclusion=conclusion))
            self.assertEqual(len(v.failed), 2, conclusion)
    def test_a_newer_queued_run_of_the_job_means_wait(self) -> None:
        a = run(200, "Variants", 6, conclusion="cancelled")
        b = run(201, "Variants", 6, "queued", None)
        v = self.judge(a, b, check(2000, "Native", a, conclusion="cancelled"), check(2001, "Native", b, "queued"))
        self.assertFalse(v.failed)
        self.assertTrue(v.pending)
    def test_a_cancelled_job_waits_while_a_newer_run_of_its_workflow_is_going_without_that_job_yet(self) -> None:
        # A matrix leg is named only after an upstream job finishes, so the newer run has no job of that name yet.
        a = run(200, "Kernel", 2, conclusion="cancelled")
        b = run(201, "Kernel", 2, "in_progress", None)
        v = self.judge(a, b, check(2000, "Test (part 3 of 16)", a, conclusion="cancelled"), check(2001, "Plan", b))
        self.assertFalse(v.failed)
        self.assertTrue(any("newer run of its workflow is going" in p for p in v.pending), v.pending)
    def test_that_wait_ends_when_the_newer_run_of_the_workflow_is_over(self) -> None:
        # The newer run finished and never made that job: nothing replaces the cancel, so it is a failure.
        a = run(200, "Kernel", 2, conclusion="cancelled")
        b = run(201, "Kernel", 2)
        v = self.judge(a, b, check(2000, "Test (part 3 of 16)", a, conclusion="cancelled"), check(2001, "Plan", b))
        self.assertEqual(v.failed, ["Kernel: Test (part 3 of 16) (cancelled)"])
    def test_a_going_run_of_another_workflow_does_not_excuse_a_cancel(self) -> None:
        a = run(200, "Kernel", 2, conclusion="cancelled")
        other = run(201, "Site", 3, "in_progress", None)
        v = self.judge(a, other, check(2000, "Tests", a, conclusion="cancelled"))
        self.assertEqual(v.failed, ["Kernel: Tests (cancelled)"])
    def test_a_going_older_run_of_the_workflow_does_not_excuse_a_cancel(self) -> None:
        older = run(190, "Kernel", 2, "in_progress", None)
        a = run(200, "Kernel", 2, conclusion="cancelled")
        v = self.judge(older, a, check(2000, "Tests", a, conclusion="cancelled"))
        self.assertEqual(v.failed, ["Kernel: Tests (cancelled)"])
    def test_a_guard_failure_waits_while_a_newer_guard_run_has_no_job_yet(self) -> None:
        a = run(200, "Test guard", 4, conclusion="failure")
        b = run(201, "Test guard", 4, "queued", None)
        v = self.judge(a, b, check(2000, "Test changes are explained", a, conclusion="failure"))
        self.assertFalse(v.failed)
        self.assertTrue(v.pending)
    def test_newer_is_the_runs_creation_time_not_the_check_id(self) -> None:
        # The older run was re-run after the newer one was cancelled: its job has the higher id, but it is not newer.
        old = run(200, "Kernel", 2, created="2026-12-01T10:00:00Z", attempt=2)
        new = run(201, "Kernel", 2, conclusion="cancelled", created="2026-12-01T11:00:00Z")
        v = self.judge(old, new, check(9000, "Tests", old), check(2001, "Tests", new, conclusion="cancelled"))
        self.assertEqual(v.failed, ["Kernel: Tests (cancelled)"])
    def test_a_newer_run_replaces_a_cancel_even_with_a_lower_id(self) -> None:
        # Made later but numbered lower: run 150 was created after run 300, so it is the newer.
        old = run(300, "Kernel", 2, conclusion="cancelled", created="2026-12-01T10:00:00Z")
        new = run(150, "Kernel", 2, created="2026-12-01T11:00:00Z")
        v = self.judge(old, new, check(3000, "Tests", old, conclusion="cancelled"), check(1500, "Tests", new))
        self.assertTrue(v)
    def test_same_creation_time_is_ordered_by_attempt_then_id(self) -> None:
        a = run(200, "Test guard", 4, conclusion="failure", created="2026-12-01T10:00:00Z", attempt=1)
        b = run(201, "Test guard", 4, created="2026-12-01T10:00:00Z", attempt=2)
        v = self.judge(a, b, check(2000, "Test changes are explained", a, conclusion="failure"), check(2001, "Test changes are explained", b))
        self.assertTrue(v)
    def test_a_guard_failure_followed_by_a_newer_skipped_or_neutral_run_stays_a_failure(self) -> None:
        for conclusion in ("skipped", "neutral"):
            a = run(200, "Test guard", 4, conclusion="failure")
            b = run(201, "Test guard", 4, conclusion=conclusion)
            v = self.judge(a, b, check(2000, "Test changes are explained", a, conclusion="failure"), check(2001, "Test changes are explained", b, conclusion=conclusion))
            self.assertEqual(len(v.failed), 1, conclusion)
    def test_a_run_waiting_for_approval_is_waited_for_not_failed(self) -> None:
        v = self.judge(run(200, "Kernel", 2, conclusion="action_required"))
        self.assertFalse(v.failed)
        self.assertEqual(v.pending, ["Kernel (workflow run waiting for approval)"])
    def test_a_check_of_another_workflow_with_the_gates_own_name_fails(self) -> None:
        other = run(200, "Something else", 9)
        v = self.judge(other, check(2000, GATE_JOB, other))
        self.assertEqual(len(v.failed), 1)
        self.assertIn("the gate's own name", v.failed[0])
        v = self.judge(check(3000, GATE_JOB, None))  # from no workflow at all
        self.assertEqual(len(v.failed), 1)
    def test_names_from_a_pull_request_cannot_start_a_command_or_break_a_line(self) -> None:
        evil = "x\n::add-mask::secret\r\n::set-output name=a::b 100% %0A `code` <b>"
        kernel = run(200, evil, 2)
        v = self.judge(kernel, check(2000, evil, kernel, conclusion="failure"), Status(evil, "failure"))
        lines = []
        for item in v.failed:
            lines.append(gate.annotation("error", item))
        text = gate.summary(v)
        for line in lines + text.splitlines():
            self.assertNotIn("\r", line)
        for line in lines:
            self.assertTrue(line.startswith("::error::") and "\n" not in line, line)
            self.assertNotIn("\n::", line)
            self.assertIn("%25", line)  # the % of "100%" is escaped
        for line in text.splitlines():
            self.assertFalse(line.startswith("::"), line)
        for item in v.failed:
            self.assertNotIn("\n", item)
        self.assertNotIn("`code`", text)  # a backtick cannot end the code span
    def test_required_jobs(self) -> None:
        need = [gate.Required("Sign-off", "Every commit is signed off"), gate.Required("Kernel", "Kernel checks pass")]
        signoff = run(200, "Sign-off", 5)
        kernel = run(201, "Kernel", 2)
        ok = snap(signoff, check(2000, "Every commit is signed off", signoff), kernel, check(2010, "Kernel checks pass", kernel))
        self.assertEqual(gate.check_required(ok, OWN, need), [])
        # one never ran
        gone = snap(signoff, check(2000, "Every commit is signed off", signoff))
        self.assertEqual(len(gate.check_required(gone, OWN, need)), 1)
        # skipped is not a pass for a required job (a pull request made its `if` false)
        skipped = snap(signoff, check(2000, "Every commit is signed off", signoff, conclusion="skipped"), kernel, check(2010, "Kernel checks pass", kernel))
        self.assertEqual(len(gate.check_required(skipped, OWN, need)), 1)
        # a job of that name in another workflow does not count
        fake = run(202, "Not Kernel", 8)
        decoy = snap(signoff, check(2000, "Every commit is signed off", signoff), fake, check(2020, "Kernel checks pass", fake))
        self.assertEqual(len(gate.check_required(decoy, OWN, need)), 1)
        # the newest run decides: an old success does not hide a newer skip
        old = run(190, "Kernel", 2)
        new = run(210, "Kernel", 2, conclusion="skipped")
        newest_skipped = snap(signoff, check(2000, "Every commit is signed off", signoff), old, new, check(1900, "Kernel checks pass", old), check(2100, "Kernel checks pass", new, conclusion="skipped"))
        self.assertEqual(len(gate.check_required(newest_skipped, OWN, need)), 1)
    def test_guard_failure_is_forgiven_by_a_newer_guard_pass(self) -> None:
        a = run(200, "Test guard", 4, conclusion="failure")
        b = run(201, "Test guard", 4)
        v = self.judge(a, b, check(2000, "Test changes are explained", a, conclusion="failure"), check(2001, "Test changes are explained", b))
        self.assertTrue(v)
    def test_guard_failure_after_an_older_guard_pass_fails(self) -> None:
        a = run(200, "Test guard", 4)
        b = run(201, "Test guard", 4, conclusion="failure")
        v = self.judge(a, b, check(2000, "Test changes are explained", a), check(2001, "Test changes are explained", b, conclusion="failure"))
        self.assertEqual(len(v.failed), 1)
    def test_guard_failure_alone_fails_and_while_a_newer_run_goes_waits(self) -> None:
        a = run(200, "Test guard", 4, conclusion="failure")
        alone = self.judge(a, check(2000, "Test changes are explained", a, conclusion="failure"))
        self.assertEqual(len(alone.failed), 1)
        b = run(201, "Test guard", 4, "queued", None)
        waiting = self.judge(a, b, check(2000, "Test changes are explained", a, conclusion="failure"), check(2001, "Test changes are explained", b, "queued"))
        self.assertFalse(waiting.failed)
        self.assertTrue(waiting.pending)
    def test_a_pass_replaces_a_failure_only_in_the_guard_workflow(self) -> None:
        # The guard's own self-test job is another job: its failure is not replaced by the other job's pass.
        a = run(200, "Test guard", 4, conclusion="failure")
        b = run(201, "Test guard", 4)
        v = self.judge(a, b, check(2000, "The test guard's own tests", a, conclusion="failure"), check(2001, "Test changes are explained", b))
        self.assertEqual(len(v.failed), 1)
    def test_a_check_from_no_workflow_is_judged_by_its_name(self) -> None:
        v = self.judge(check(3000, "External scan", None, conclusion="failure"))
        self.assertEqual(v.failed, ["External scan (failure)"])
        self.assertFalse(self.judge(check(3001, "External scan", None, "in_progress")))
    def test_statuses(self) -> None:
        self.assertTrue(self.judge(Status("ci/one", "success")))
        self.assertEqual(self.judge(Status("ci/one", "failure")).failed, ["ci/one (status failure)"])
        self.assertEqual(len(self.judge(Status("ci/one", "error")).failed), 1)
        v = self.judge(Status("ci/one", "pending"))
        self.assertFalse(v.failed)
        self.assertEqual(len(v.pending), 1)
    def test_run_that_could_not_start_fails(self) -> None:
        for conclusion in ("startup_failure", "failure", "timed_out"):
            v = self.judge(run(200, "Broken", 7, conclusion=conclusion))
            self.assertEqual(len(v.failed), 1, conclusion)
    def test_cancelled_run_with_no_jobs_is_forgiven_only_when_a_newer_run_of_it_exists(self) -> None:
        a = run(200, "Kernel", 2, conclusion="cancelled")
        self.assertEqual(len(self.judge(a).failed), 1)
        b = run(201, "Kernel", 2)
        v = self.judge(a, b, check(2010, "Tests", b))
        self.assertTrue(v)
        self.assertEqual(len(v.ignored), 1)
    def test_finished_run_with_jobs_is_judged_by_its_jobs(self) -> None:
        # A run that finished as skipped or success with only skipped jobs is not a failure.
        kernel = run(200, "Kernel", 2, conclusion="skipped")
        self.assertTrue(self.judge(kernel, check(2000, "Tests", kernel, conclusion="skipped")))

    def test_the_gates_own_runs_and_jobs_never_count(self) -> None:
        # Runs of its own workflow started by the events that run from main, this run and older ones, in any state.
        older = run(90, GATE_NAME, GATE_WORKFLOW, "completed", "cancelled", event="pull_request_target")
        later = run(91, GATE_NAME, GATE_WORKFLOW, "completed", "failure", event="workflow_run")
        v = self.judge(older, later, check(900, "Judge the checks", older, conclusion="cancelled"), check(910, "Judge the checks again", later, conclusion="failure"))
        self.assertTrue(v, (v.failed, v.pending))
        self.assertEqual((v.passed, v.ignored), (0, []))

    def test_a_run_of_the_gates_workflow_file_started_by_the_pull_request_is_counted(self) -> None:
        # A pull request can write the same path; only the events that run from main make a run the gate's own.
        fake = run(95, GATE_NAME, GATE_WORKFLOW, "completed", "failure", event="pull_request")
        v = self.judge(fake, check(950, "Hidden failure", fake, conclusion="failure"))
        self.assertEqual(len(v.failed), 1)

    def test_a_cancelled_run_with_no_job_is_replaced_by_a_newer_run_and_not_by_an_older_one(self) -> None:
        a = run(200, "Kernel", 2, conclusion="cancelled", created="2026-12-01T10:00:00Z")
        newer = run(201, "Kernel", 2, "in_progress", None, created="2026-12-01T10:05:00Z")
        v = self.judge(a, newer, check(2010, "Plan", newer, "in_progress"))
        self.assertFalse(v.failed)
        self.assertEqual(len(v.ignored), 1)
        older = run(190, "Kernel", 2, created="2026-12-01T09:00:00Z")
        v = self.judge(a, older, check(1900, "Plan", older))
        self.assertEqual(len(v.failed), 1)

    def test_a_status_named_like_the_gate_is_its_own_and_not_counted(self) -> None:
        for state in ("pending", "success", "failure"):
            self.assertTrue(self.judge(Status(GATE_JOB, state)), state)

    def test_only_the_newest_attempt_of_a_job_counts(self) -> None:
        # A re-run keeps the suite and the name and has higher ids; the attempt it re-ran no longer counts.
        kernel = run(200, "Kernel", 2, attempt=2)
        v = self.judge(kernel, check(2000, "Tests", kernel, conclusion="failure"), check(2005, "Tests", kernel))
        self.assertTrue(v, (v.failed, v.pending))
        v = self.judge(kernel, check(2000, "Tests", kernel), check(2005, "Tests", kernel, conclusion="failure"))
        self.assertEqual(len(v.failed), 1)
        v = self.judge(kernel, check(2000, "Tests", kernel, conclusion="failure"), check(2005, "Tests", kernel, "in_progress"))
        self.assertFalse(v.failed)
        self.assertTrue(v.pending)

    def test_the_same_job_name_in_two_workflow_runs_is_not_collapsed(self) -> None:
        a = run(200, "Kernel", 2)
        b = run(201, "Kernel", 2)
        v = self.judge(a, b, check(2000, "Tests", a, conclusion="failure"), check(2010, "Tests", b))
        self.assertEqual(v.failed, ["Kernel: Tests (failure)"])

    def test_a_log_and_status_line_with_a_name_in_it_is_one_line(self) -> None:
        evil = "x\n::stop-commands::abc"
        kernel = run(200, "Kernel", 2, "in_progress", None)
        v = self.judge(kernel, check(2000, evil, kernel, "in_progress"))
        text = gate.describe(v)
        self.assertEqual(len(text.splitlines()), 1, text)
        self.assertFalse(any(line.startswith("::") for line in gate.summary(v).splitlines()))


class Decide(unittest.TestCase):
    """The rules that need the clock: what is required and not yet seen is pending for the grace time, then a failure."""

    NEED = [Required("Sign-off", "Every commit is signed off"), Required("Kernel", "Kernel checks pass")]

    def parts(self, signoff: bool = True, kernel_done: bool = True):
        kernel = run(200, "Kernel", 2, created=T0)
        parts = [kernel, check(2000, "Kernel checks pass", kernel)] if kernel_done else [kernel]
        if signoff:
            s = run(201, "Sign-off", 5, created=T0)
            parts += [s, check(2010, "Every commit is signed off", s)]
        return parts

    def decide(self, parts, seconds: float, **kw) -> gate.Verdict:
        return gate.decide(snap(*parts), OWN, self.NEED, T0_EPOCH + seconds, **kw)

    def test_everything_required_ran_and_passed(self) -> None:
        self.assertEqual(self.decide(self.parts(), 5).state, "success")

    def test_a_required_job_not_seen_yet_is_pending_within_the_grace_time(self) -> None:
        v = self.decide(self.parts(signoff=False), 60)
        self.assertEqual(v.state, "pending")
        self.assertIn("waiting for it to be created", v.pending[0])

    def test_a_required_workflow_created_after_ninety_seconds_is_waited_for_not_failed(self) -> None:
        # The first workflow ran at T0; the sign-off workflow is created four minutes later.
        self.assertEqual(self.decide(self.parts(signoff=False), 240).state, "pending")
        late = run(201, "Sign-off", 5, "in_progress", None, created="2026-12-01T10:04:00Z")
        self.assertEqual(self.decide(self.parts(signoff=False) + [late], 241).state, "pending")
        done = run(201, "Sign-off", 5, created="2026-12-01T10:04:00Z")
        self.assertEqual(self.decide(self.parts(signoff=False) + [done, check(2010, "Every commit is signed off", done)], 300).state, "success")

    def test_a_required_job_that_never_appears_fails_after_the_grace_time(self) -> None:
        v = self.decide(self.parts(signoff=False), gate.GRACE + 1)
        self.assertEqual(v.state, "failure")
        self.assertIn("did not run on this commit", v.failed[0])

    def test_the_late_judging_is_final_whatever_the_clock(self) -> None:
        self.assertEqual(self.decide(self.parts(signoff=False), 5, grace_over=True).state, "failure")

    def test_a_required_job_that_ended_skipped_fails_after_the_grace_time(self) -> None:
        s = run(201, "Sign-off", 5, created=T0)
        parts = self.parts(signoff=False) + [s, check(2010, "Every commit is signed off", s, conclusion="skipped")]
        self.assertEqual(self.decide(parts, 5).state, "pending")
        self.assertEqual(self.decide(parts, gate.GRACE + 1).state, "failure")

    def test_nothing_checked_is_pending_then_a_failure(self) -> None:
        # The pull request made every other workflow vanish, or it conflicts and only the gate runs.
        self.assertEqual(gate.decide(snap(), OWN, self.NEED, T0_EPOCH, grace_over=False).state, "pending")  # no first run to count the grace from
        self.assertEqual(gate.decide(snap(), OWN, self.NEED, T0_EPOCH, grace_over=True).state, "failure")
        v = gate.decide(snap(), OWN, [], T0_EPOCH, grace_over=True)  # even with nothing required
        self.assertEqual(v.state, "failure")
        self.assertIn("nothing to pass", v.failed[0])

    def test_a_failure_or_a_running_check_is_not_hidden_by_the_grace_time(self) -> None:
        kernel = run(200, "Kernel", 2, created=T0)
        v = self.decide([kernel, check(2000, "Tests", kernel, conclusion="failure")], 5)
        self.assertEqual(v.state, "failure")
        going = run(200, "Kernel", 2, "in_progress", None, created=T0)
        self.assertEqual(self.decide([going, check(2000, "Tests", going, "in_progress")], gate.GRACE + 100).state, "pending")


class FakeGh:
    """A `gh` that answers from a dict of scenarios and records every call (and every status it is asked to set).
    `runs`, `checks` and `statuses` are what GitHub shows for any commit; `by_sha` gives a commit its own (the sweep
    reads one commit after another). `pulls` are the rows of the open pull requests: GitHub's list for a commit, and
    what the sweep's GraphQL query answers (`page_size` rows to a page, each with the gate's status that `statuses`
    gives its commit and its `rollup`); `graphql` instead gives recorded pages, served one after the other."""

    def __init__(self, runs=(), checks=(), statuses=(), pulls=None, own=(100, 1), fail_first=0, fail_reads=False, fail_posts=False, by_sha=None, page_size=50, graphql=None) -> None:
        self.fail_reads, self.fail_posts = fail_reads, fail_posts
        self.runs, self.checks, self.statuses = list(runs), list(checks), list(statuses)
        self.pulls, self.own, self.by_sha = pulls if pulls is not None else [], own, by_sha or {}
        self.page_size, self.graphql = page_size, graphql
        self.calls: list[list[str]] = []
        self.posts: list[dict[str, str]] = []
        self.fail_first = fail_first

    @staticmethod
    def run_row(r: Run) -> str:
        return json.dumps({"id": r.id, "name": r.name, "workflow_id": r.workflow_id, "status": r.status, "conclusion": r.conclusion, "check_suite_id": r.suite_id, "created_at": r.created_at, "run_attempt": r.attempt, "event": r.event})

    @staticmethod
    def check_row(c: Check) -> str:
        return json.dumps({"id": c.id, "name": c.name, "status": c.status, "conclusion": c.conclusion, "suite": c.suite_id})

    def of(self, path: str, what: str) -> list:
        """What GitHub shows (`runs`, `checks` or `statuses`) for the commit the path is about."""
        m = re.search(r"head_sha=(\w+)|/commits/(\w+)/", path)
        sha = (m.group(1) or m.group(2)) if m else None
        return self.by_sha[sha][what] if sha in self.by_sha and what in self.by_sha[sha] else getattr(self, what)

    def pulls_page(self, args: list[str]) -> str:
        """The answer to the sweep's query (`-f after=<cursor>` asks for the page after the one that gave the cursor)."""
        opts = dict(kv.split("=", 1) for flag, kv in zip(args, args[1:]) if flag == "-f")
        if self.graphql is not None:
            ends = [page["data"]["repository"]["pullRequests"]["pageInfo"]["endCursor"] for page in self.graphql]
            return json.dumps(self.graphql[ends.index(opts["after"]) + 1 if "after" in opts else 0])
        start = int(opts["after"][1:]) if "after" in opts else 0
        nodes = []
        for row in self.pulls[start:start + self.page_size]:
            statuses = self.of(f"/commits/{row['head']}/status", "statuses")
            posted = next((st.state for st in statuses if st.context == GATE_JOB), None)
            status = {"context": {"state": posted.upper()} if posted else None} if statuses else None
            commit = {"oid": row["head"], "status": status, "statusCheckRollup": {"state": row["rollup"].upper()} if row.get("rollup") else None}
            nodes.append({"number": row["number"], "state": row["state"].upper(), "baseRefName": row["base"], "headRefOid": row["head"], "updatedAt": row["updated"], "commits": {"nodes": [{"commit": commit}]}})
        more = start + self.page_size < len(self.pulls)
        return json.dumps({"data": {"repository": {"pullRequests": {"pageInfo": {"hasNextPage": more, "endCursor": f"c{start + self.page_size}"}, "nodes": nodes}}}})

    def __call__(self, args: list[str]) -> str:
        self.calls.append(args)
        if args[1] == "graphql":
            if len(self.calls) <= self.fail_first or self.fail_reads:
                raise GateError("API rate limit exceeded")
            return self.pulls_page(args)
        path = next(a for a in args[1:] if not a.startswith("-") and "/" in a)
        if len(self.calls) <= self.fail_first or (self.fail_reads and "/statuses/" not in path) or (self.fail_posts and "/statuses/" in path):
            raise GateError("API rate limit exceeded")
        if "/statuses/" in path:
            self.posts.append({**{kv.split("=", 1)[0]: kv.split("=", 1)[1] for kv in args if "=" in kv and not kv.startswith("repos")}, "sha": path.rsplit("/", 1)[1]})
            return ""
        if "/actions/runs?" in path:
            return "".join(self.run_row(r) + "\n" for r in self.of(path, "runs"))
        if "/check-runs" in path:
            return "".join(self.check_row(c) + "\n" for c in self.of(path, "checks"))
        if "/status?" in path:
            return "".join(json.dumps({"context": s.context, "state": s.state}) + "\n" for s in self.of(path, "statuses"))
        if "/actions/runs/" in path:
            return json.dumps(list(self.own)) + "\n"
        if "/commits/" in path and path.split("?")[0].endswith("/pulls") or re.search(r"/pulls\?state=open&base=\w+&per_page=100$", path):
            return "".join(json.dumps(p) + "\n" for p in self.pulls)
        raise AssertionError("unexpected call " + path)

    def paths(self) -> list[str]:
        return ["graphql" if c[1] == "graphql" else next(a for a in c[1:] if not a.startswith("-") and "/" in a) for c in self.calls]


def pr_row(number: int = 7, state: str = "open", base: str = "main", head: str = "abc", updated: str = T0, rollup: str | None = None) -> dict:
    """An open pull request as GitHub lists it; `rollup` is the state of its head's checks and statuses together."""
    return {"number": number, "state": state, "base": base, "head": head, "updated": updated, "rollup": rollup}


NODE = ["repository", "pullRequests", "nodes"]


def node_error(index: int, message: str = "Something went wrong while executing your query") -> dict:
    """The error GitHub gives for the rollup of the pull request at `index` of a page (it leaves the field null)."""
    return {"type": "INTERNAL", "path": [*NODE, index, "commits", "nodes", 0, "commit", "statusCheckRollup"], "message": message}


def changed_answer(gh, change, only_call: int | None = None):
    """A `gh` that gives what `gh` gives, with the answer to a pull request query changed by `change(doc)` (a GraphQL
    document); `only_call` counts the queries from 1 and changes that one only. The `gh` it wraps is its `.base`."""
    queries = [0]

    def wrapped(args: list[str]) -> str:
        out = gh(args)
        if args[1] != "graphql":
            return out
        queries[0] += 1
        if only_call is not None and queries[0] != only_call:
            return out
        doc = json.loads(out)
        change(doc)
        return json.dumps(doc)

    wrapped.base = gh  # type: ignore[attr-defined]
    return wrapped


class Evaluate(unittest.TestCase):
    NEED = [Required("Kernel", "Kernel checks pass")]

    def done(self):
        kernel = run(200, "Kernel", 2, created=T0)
        return [kernel], [check(2000, "Kernel checks pass", kernel)]

    def evaluate(self, gh: FakeGh, **kw) -> gate.Verdict:
        args = dict(conclusion="success", grace=gate.GRACE, grace_over=False, now=T0_EPOCH + 5)
        args.update(kw)
        return gate.evaluate("o/r", "abc", OWN, self.NEED, gh=gh, **args)

    def test_a_run_that_finished_well_while_another_goes_on_costs_one_request(self) -> None:
        going = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = FakeGh(runs=[run(200, "Kernel", 2, created=T0), going])
        v = self.evaluate(gh)
        self.assertEqual(v.state, "pending")
        self.assertEqual(len(gh.calls), 1)

    def test_a_run_that_failed_is_judged_in_full_at_once_while_another_goes_on(self) -> None:
        kernel = run(200, "Kernel", 2, conclusion="failure", created=T0)
        going = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = FakeGh(runs=[kernel, going], checks=[check(2000, "Tests", kernel, conclusion="failure"), check(2010, "Plan", going, "in_progress")])
        v = self.evaluate(gh, conclusion="failure")
        self.assertEqual(v.state, "failure")
        self.assertEqual(len(gh.calls), 2)  # runs and check runs

    def test_a_judging_with_no_conclusion_always_reads_the_check_runs(self) -> None:
        going = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = FakeGh(runs=[going], checks=[check(2010, "Plan", going, "in_progress")])
        self.assertEqual(self.evaluate(gh, conclusion="").state, "pending")
        self.assertEqual(len(gh.calls), 2)

    def test_everything_done_reads_runs_checks_and_statuses(self) -> None:
        runs, checks = self.done()
        gh = FakeGh(runs=runs, checks=checks)
        self.assertEqual(self.evaluate(gh).state, "success")
        self.assertEqual(len(gh.calls), 3)

    def test_a_pending_or_failed_status_decides(self) -> None:
        runs, checks = self.done()
        self.assertEqual(self.evaluate(FakeGh(runs=runs, checks=checks, statuses=[Status("ci/x", "pending")])).state, "pending")
        self.assertEqual(self.evaluate(FakeGh(runs=runs, checks=checks, statuses=[Status("ci/x", "failure")])).state, "failure")
        self.assertEqual(self.evaluate(FakeGh(runs=runs, checks=checks, statuses=[Status(GATE_JOB, "pending")])).state, "success")

    def test_runs_that_are_already_read_are_not_read_again(self) -> None:
        runs, checks = self.done()
        gh = FakeGh(runs=runs, checks=checks)
        self.assertEqual(self.evaluate(gh, conclusion="", runs=runs).state, "success")
        self.assertNotIn("/actions/runs?", " ".join(gh.paths()))
    def test_the_gates_own_run_is_not_waited_for(self) -> None:
        runs, checks = self.done()
        mine = run(100, GATE_NAME, GATE_WORKFLOW, "in_progress", None, event="workflow_run")
        gh = FakeGh(runs=runs + [mine], checks=checks + [check(1000, "Judge the checks", mine, "in_progress")])
        self.assertEqual(self.evaluate(gh).state, "success")

    def test_a_second_page_of_check_runs_is_read_and_counted(self) -> None:
        kernel = run(200, "Kernel", 2, created=T0)
        many = [check(i, f"Job {i}", kernel) for i in range(1, 251)] + [check(2000, "Kernel checks pass", kernel)]
        before = gate.REQUESTS[0]
        v = self.evaluate(FakeGh(runs=[kernel], checks=many))
        self.assertEqual(v.state, "success")
        self.assertEqual(v.passed, 251)
        self.assertEqual(gate.REQUESTS[0] - before, 2)  # the two pages after the first of the check runs

    def test_the_request_budget_of_a_busy_pull_request(self) -> None:
        # Fifteen workflows finish well one after another, the last one done: 14 cheap judgings and one full.
        runs = [run(200 + i, f"W{i}", 10 + i, "in_progress", None, created=T0) for i in range(15)]
        spent = 0
        for finished in range(14):
            runs[finished] = run(200 + finished, f"W{finished}", 10 + finished, created=T0)
            gh = FakeGh(runs=runs)
            self.evaluate(gh)
            spent += len(gh.calls) + 1  # and one request to set the status
        self.assertEqual(spent, 28)

    def test_a_check_with_the_gates_name_fails(self) -> None:
        runs, checks = self.done()
        other = run(300, "Other", 9, created=T0)
        gh = FakeGh(runs=runs + [other], checks=checks + [check(3000, GATE_JOB, other)])
        self.assertEqual(self.evaluate(gh).state, "failure")

    def test_describe_is_cut_to_the_limit_when_posted(self) -> None:
        gh = FakeGh()
        gate.post_status("o/r", "abc", "failure", "x" * 500 + "\n::add-mask::y", "https://example.test/run/1", gh)
        post = gh.posts[0]
        self.assertEqual(post["state"], "failure")
        self.assertEqual(post["context"], GATE_JOB)
        self.assertLessEqual(len(post["description"]), 140)
        self.assertNotIn("\n", post["description"])

    def test_the_description_names_the_state(self) -> None:
        self.assertTrue(gate.describe(gate.Verdict(failed=["A (failure)"])).startswith("1 failed"))
        self.assertTrue(gate.describe(gate.Verdict(pending=["B"])).startswith("Waiting for 1"))
        self.assertIn("passed (3)", gate.describe(gate.Verdict(passed=3)))


class GateCase(unittest.TestCase):
    """main() end to end with a fake gh. A subclass says which command it is (ARGS)."""

    ARGS: list[str] = []

    def setUp(self) -> None:
        import tempfile

        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.required = Path(self.tmp.name) / "required.json"
        self.required.write_text(json.dumps([{"workflow": "Kernel", "job": "Kernel checks pass"}]), encoding="utf-8")

    def go(self, gh: FakeGh, *args: str, now: float = T0_EPOCH + 5) -> tuple[int, str]:
        import contextlib
        import io

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = gate.main([*self.ARGS, "--required", str(self.required), *args], gh=gh, sleep=lambda s: None, clock=lambda: now)
        return code, out.getvalue()

    def passing(self, **kw) -> FakeGh:
        kernel = run(200, "Kernel", 2, created=T0)
        return FakeGh(runs=[kernel], checks=[check(2000, "Kernel checks pass", kernel)], **kw)


class Main(GateCase):
    """The judging of one commit, started by a finished workflow: which pull requests are judged, which status is set."""

    ARGS = ["--repo", "o/r", "--sha", "abc", "--run-id", "100", "--base", "main"]

    def test_a_finished_workflow_judges_the_open_pull_requests_of_its_commit(self) -> None:
        gh = self.passing(pulls=[pr_row(7), pr_row(8)])
        code, text = self.go(gh, "--conclusion", "success", "--run-event", "pull_request")
        self.assertEqual(code, 0, text)
        self.assertEqual([p["state"] for p in gh.posts], ["pending", "success"])  # two pull requests, one status
        self.assertTrue(all(p["context"] == "All checks pass" and p["sha"] == "abc" for p in gh.posts))
        self.assertIn("#7, #8", text)

    def test_a_closed_pull_request_is_not_judged(self) -> None:
        for pull in (pr_row(state="closed"), pr_row(base="other"), pr_row(head="def")):
            gh = self.passing(pulls=[pull])
            code, text = self.go(gh, "--conclusion", "success")
            self.assertEqual(code, 0, text)
            self.assertEqual(gh.posts, [], pull)
            self.assertIn("nothing to judge", text)
        gh = self.passing(pulls=[pr_row(state="closed"), pr_row(base="other")])
        self.go(gh, "--conclusion", "success")
        self.assertEqual(gh.posts, [])

    def test_a_commit_with_no_pull_request_is_not_judged(self) -> None:
        gh = self.passing(pulls=[])
        self.go(gh, "--conclusion", "success")
        self.assertEqual(gh.posts, [])
        self.assertNotIn("/actions/runs?", " ".join(gh.paths()))  # and it did not even read the checks

    def test_a_failure_sets_failure_with_the_reason(self) -> None:
        kernel = run(200, "Kernel", 2, created=T0)
        gh = FakeGh(runs=[kernel], checks=[check(2000, "Kernel checks pass", kernel, conclusion="failure")], pulls=[pr_row()])
        code, text = self.go(gh, "--conclusion", "failure")
        self.assertEqual(code, 0, text)
        self.assertEqual(gh.posts[-1]["state"], "failure")
        self.assertIn("Kernel: Kernel checks pass (failure)", gh.posts[-1]["description"])

    def test_a_workflow_still_going_sets_pending(self) -> None:
        kernel = run(200, "Kernel", 2, created=T0)
        quality = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = FakeGh(runs=[kernel, quality], checks=[check(2000, "Kernel checks pass", kernel)], pulls=[pr_row()])
        self.go(gh, "--conclusion", "success")
        self.assertEqual(gh.posts[-1]["state"], "pending")

    def test_a_missing_required_workflow_is_pending_then_failure_after_the_grace_time(self) -> None:
        other = run(200, "Site", 4, created=T0)
        make = lambda: FakeGh(runs=[other], checks=[check(2000, "Build", other)], pulls=[pr_row()])
        gh = make()
        self.go(gh, "--conclusion", "success", now=T0_EPOCH + 60)
        self.assertEqual(gh.posts[-1]["state"], "pending")
        gh = make()
        self.go(gh, "--conclusion", "success", now=T0_EPOCH + gate.GRACE + 60)
        self.assertEqual(gh.posts[-1]["state"], "failure")

    def test_a_merge_queue_commit_is_not_judged_and_gets_no_status(self) -> None:
        # A failed queue run, or a quick one finishing while others go on, must not make the queue's commit a success.
        for conclusion in ("success", "failure"):
            gh = FakeGh(pulls=[pr_row()])
            code, text = self.go(gh, "--run-event", "merge_group", "--conclusion", conclusion)
            self.assertEqual(code, 0, text)
            self.assertEqual(gh.posts, [], conclusion)
            self.assertEqual(gh.calls, [], conclusion)  # it did not even look
            self.assertIn("not judged", text)

    def test_a_failed_read_is_retried(self) -> None:
        gh = self.passing(pulls=[pr_row()], fail_first=3)
        code, text = self.go(gh, "--conclusion", "success")
        self.assertEqual(code, 0, text)
        self.assertEqual(text.count("::warning::"), 3)
        self.assertEqual(gh.posts[-1]["state"], "success")

    def test_when_github_cannot_be_read_the_status_is_set_to_error_never_left_at_a_success(self) -> None:
        for conclusion in ("success", "failure"):
            gh = self.passing(pulls=[pr_row()], fail_reads=True)
            code, text = self.go(gh, "--conclusion", conclusion)
            self.assertEqual(code, 1, text)
            self.assertEqual([p["state"] for p in gh.posts], ["error"], conclusion)  # `error`, not `failure`: the sweep judges it again
            self.assertIn("re-run this", gh.posts[0]["description"])
            self.assertLessEqual(len(gh.posts[0]["description"]), 140)

    def test_the_reads_stay_inside_the_budget_and_leave_room_to_post(self) -> None:
        # A clock that moves with the waits: all retries together end before READ_BUDGET, the failure is set after.
        now = [T0_EPOCH]
        waited: list[float] = []

        def sleep(s: float) -> None:
            waited.append(s)
            now[0] += s

        import contextlib
        import io

        gh = self.passing(pulls=[pr_row()], fail_reads=True)
        with contextlib.redirect_stdout(io.StringIO()):
            code = gate.main([*self.ARGS, "--required", str(self.required), "--conclusion", "success"], gh=gh, sleep=sleep, clock=lambda: now[0])
        self.assertEqual(code, 1)
        self.assertLessEqual(sum(waited), gate.READ_BUDGET)
        self.assertLess(gate.READ_BUDGET + 3 * gate.GH_TIMEOUT + 90 + gate.GH_TIMEOUT, 15 * 60)  # the job's cap
        self.assertEqual(gh.posts[-1]["state"], "error")
        self.assertEqual(waited[:3], [5, 10, 20])

    def test_any_error_sets_the_error_status_not_only_a_failed_read(self) -> None:
        # An error that is not a GateError (here text GitHub sent that is not valid) must not leave an older success.
        base = self.passing(pulls=[pr_row()])

        def gh(args: list[str]) -> str:
            if any("/check-runs" in a or "/actions/runs?" in a for a in args):
                raise UnicodeDecodeError("utf-8", b"\xff", 0, 1, "invalid start byte")
            return base(args)

        code, text = self.go(gh, "--conclusion", "success")
        self.assertEqual(code, 1, text)
        self.assertEqual(base.posts[-1]["state"], "error")
        self.assertIn("re-run this", base.posts[-1]["description"])

    def test_a_finished_workflow_sets_pending_before_it_reads(self) -> None:
        # The judging after any workflow finishes sets pending first, so an older success never stands while it reads.
        gh = self.passing(pulls=[pr_row()])
        self.go(gh, "--conclusion", "success", "--run-event", "pull_request")
        self.assertEqual(gh.posts[0]["state"], "pending")

    def test_the_budget_is_checked_before_every_read_not_only_after_a_failure(self) -> None:
        # Slow answers that succeed must not carry the job past its budget.
        now = [T0_EPOCH]
        base = self.passing(pulls=[pr_row()])

        def gh(args: list[str]) -> str:
            now[0] += gate.READ_BUDGET / 2 + 1  # every answer is slow but arrives
            return base(args)

        import contextlib
        import io

        with contextlib.redirect_stdout(io.StringIO()):
            code = gate.main([*self.ARGS, "--required", str(self.required), "--conclusion", "success"], gh=gh, sleep=lambda s: None, clock=lambda: now[0])
        self.assertEqual(code, 1)
        self.assertEqual(base.posts[-1]["state"], "error")

    def test_when_the_failure_cannot_be_set_either_the_job_fails_loudly(self) -> None:
        gh = self.passing(pulls=[pr_row()], fail_first=1000)
        code, text = self.go(gh, "--conclusion", "success")
        self.assertEqual(code, 1)
        self.assertEqual(gh.posts, [])
        self.assertIn("could not be set either", text)

    def test_an_unreadable_or_empty_required_list_fails_the_job(self) -> None:
        for content in ("[]", "not json", '[{"workflow": "", "job": "x"}]'):
            self.required.write_text(content, encoding="utf-8")
            gh = self.passing(pulls=[pr_row()])
            code, text = self.go(gh, "--conclusion", "success")
            self.assertEqual(code, 1, content)
            self.assertIn("required list", text)
            self.assertEqual(gh.posts[-1]["state"], "error")

    def test_a_name_with_a_newline_cannot_start_a_command(self) -> None:
        kernel = run(200, "Kernel", 2, created=T0)
        gh = FakeGh(runs=[kernel], checks=[check(2000, "bad\n::add-mask::x", kernel, conclusion="failure")], pulls=[pr_row()])
        code, text = self.go(gh, "--conclusion", "failure")
        self.assertEqual(code, 0)
        for line in text.splitlines():
            self.assertFalse(line.startswith("::add-mask"), line)
        self.assertNotIn("\n", gh.posts[-1]["description"])

    def test_the_repositorys_own_required_list_is_valid(self) -> None:
        required = gate.load_required()
        self.assertGreaterEqual(len(required), 5)
        self.assertEqual(len(set(required)), len(required))

    def test_run_gh_sets_a_status_with_the_arguments_a_person_would(self) -> None:
        # Through the real subprocess call, with a stand-in program for `gh` that echoes its arguments.
        import os
        import stat
        import subprocess

        if os.name == "nt":
            self.skipTest("the stand-in is a shell script")
        bin_dir = Path(self.tmp.name) / "bin"
        bin_dir.mkdir()
        fake = bin_dir / "gh"
        fake.write_text('#!/bin/sh\nfor a in "$@"; do echo "$a"; done\n', encoding="utf-8")
        fake.chmod(fake.stat().st_mode | stat.S_IEXEC)
        old = os.environ["PATH"]
        os.environ["PATH"] = f"{bin_dir}{os.pathsep}{old}"
        try:
            out = gate.run_gh(["api", "repos/o/r/statuses/abc", "-f", "state=success"])
        finally:
            os.environ["PATH"] = old
        self.assertEqual(out.split(), ["api", "repos/o/r/statuses/abc", "-f", "state=success"])


class Sweep(GateCase):
    """--sweep: the open pull requests past the grace time and with no final status are judged as final."""

    ARGS = ["--sweep", "--repo", "o/r", "--run-id", "100", "--base", "main"]
    PAST = T0_EPOCH + gate.GRACE + 60  # the first run was at T0

    def site_only(self, **kw) -> FakeGh:
        """A commit on which a workflow ran, but not the required one."""
        other = run(200, "Site", 4, created=T0)
        return FakeGh(runs=[other], checks=[check(2000, "Build", other)], **kw)

    def test_a_head_within_the_grace_time_is_skipped(self) -> None:
        gh = self.site_only(pulls=[pr_row()])
        code, text = self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(code, 0, text)
        self.assertEqual(gh.posts, [])
        self.assertNotIn("/check-runs", " ".join(gh.paths()))  # it did not even read the checks
        self.assertIn("within the grace time", text)

    def test_a_head_past_the_grace_time_with_a_required_workflow_missing_is_judged_failure(self) -> None:
        gh = self.site_only(pulls=[pr_row()])
        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 0, text)  # the verdict is the status, not the exit code
        self.assertEqual([p["state"] for p in gh.posts], ["failure"])  # no pending first: it is the final judging
        self.assertEqual(gh.posts[0]["sha"], "abc")
        self.assertEqual(gh.posts[0]["context"], "All checks pass")
        self.assertIn("Kernel: Kernel checks pass", gh.posts[0]["description"])
        self.assertIn("#7", text)

    def test_the_grace_time_ends_exactly_at_the_grace(self) -> None:
        gh = self.site_only(pulls=[pr_row()])
        self.go(gh, now=T0_EPOCH + gate.GRACE - 1)
        self.assertEqual(gh.posts, [])
        gh = self.site_only(pulls=[pr_row()])
        self.go(gh, now=T0_EPOCH + gate.GRACE)
        self.assertEqual([p["state"] for p in gh.posts], ["failure"])

    def test_a_closed_pull_request_is_not_judged(self) -> None:
        gh = self.site_only(pulls=[pr_row(7, state="closed"), pr_row(8, base="other", head="def")])
        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 0, text)
        self.assertEqual(gh.posts, [])
        self.assertEqual(gh.paths(), ["repos/o/r/actions/runs/100", "graphql"])  # it read no commit

    def test_a_head_with_a_final_status_is_left_alone(self) -> None:
        for state in ("success", "failure"):
            gh = self.site_only(pulls=[pr_row()], statuses=[Status(GATE_JOB, state)])
            code, text = self.go(gh, now=self.PAST)
            self.assertEqual(code, 0, text)
            self.assertEqual(gh.posts, [], state)
            self.assertIn(f"already {state}", text)
            self.assertNotIn("/check-runs", " ".join(gh.paths()))

    def test_a_pending_head_whose_checks_are_all_done_becomes_a_success(self) -> None:
        # The event that should have judged it never came: the sweep heals it.
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "pending")])
        self.go(gh, now=self.PAST)
        self.assertEqual([p["state"] for p in gh.posts], ["success"])

    def test_a_pending_head_that_is_still_waiting_is_not_set_again(self) -> None:
        quality = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        base = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "pending")])
        base.runs.append(quality)
        base.checks.append(check(2010, "Plan", quality, "in_progress"))
        code, text = self.go(base, now=self.PAST)
        self.assertEqual(code, 0, text)
        self.assertEqual(base.posts, [])
        self.assertIn("its own finish judges it", text)

    def test_a_pending_head_with_a_run_going_reads_its_runs_and_nothing_else(self) -> None:
        # Its checks cost one request for each 100 and the head may stay pending for hours: the run that is going judges it
        # when it ends, so the sweep only looks at the list of runs (and does not read the checks or the statuses).
        for status in ("in_progress", "queued", "waiting"):
            quality = run(201, "Kernel quality", 3, status, None, created=T0)
            gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "pending")])
            gh.runs.append(quality)
            code, text = self.go(gh, now=self.PAST)
            self.assertEqual(code, 0, text)
            self.assertEqual(gh.posts, [], status)
            self.assertEqual(len(gh.paths()), 3, status)  # its own run, the query, the runs of the head
            self.assertNotIn("/check-runs", " ".join(gh.paths()))
            self.assertNotIn("/status?", " ".join(gh.paths()))
        # Only a pending head, and only a run that is going: no status or an error is judged, and a pending head whose
        # one other run is over (waiting for approval) is judged too.
        for posted in (None, "error"):
            gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, posted)] if posted else [])
            gh.runs.append(run(201, "Kernel quality", 3, "in_progress", None, created=T0))
            gh.checks.append(check(2010, "Plan", gh.runs[-1], "in_progress"))
            self.go(gh, now=self.PAST)
            self.assertEqual([p["state"] for p in gh.posts], ["pending"], posted)
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "pending")])
        gh.runs.append(run(201, "Kernel quality", 3, "completed", "action_required", created=T0))
        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(gh.posts, [])
        self.assertIn("still pending", text)
        self.assertIn("/check-runs", " ".join(gh.paths()))

    def test_a_pending_head_whose_run_has_ended_is_judged_at_the_next_sweep(self) -> None:
        quality = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "pending")])
        gh.runs.append(quality)
        self.go(gh, now=self.PAST)
        self.assertEqual(gh.posts, [])
        gh.runs[-1] = replace(quality, status="completed", conclusion="success")
        gh.checks.append(check(2010, "Plan", gh.runs[-1]))
        self.go(gh, now=self.PAST + 600)
        self.assertEqual([p["state"] for p in gh.posts], ["success"])

    def test_a_head_with_no_status_and_a_workflow_still_going_is_set_pending(self) -> None:
        quality = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = self.passing(pulls=[pr_row()])
        gh.runs.append(quality)
        gh.checks.append(check(2010, "Plan", quality, "in_progress"))
        self.go(gh, now=self.PAST)
        self.assertEqual([p["state"] for p in gh.posts], ["pending"])

    def test_a_pull_request_on_which_no_workflow_runs_counts_the_grace_from_its_last_update(self) -> None:
        # A conflicting pull request gets no workflow at all: there is no first run to count from.
        gh = FakeGh(pulls=[pr_row(updated=T0)])
        self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(gh.posts, [])
        gh = FakeGh(pulls=[pr_row(updated=T0)])
        self.go(gh, now=self.PAST)
        self.assertEqual([p["state"] for p in gh.posts], ["failure"])
        self.assertIn("did not run", gh.posts[0]["description"])

    def test_the_gates_own_runs_are_not_counted_or_waited_for(self) -> None:
        # Its failed `pull_request_target` runs from 3 Dec, its running scheduled sweep, and its own judging of the commit.
        runs, checks = self.passing().runs, self.passing().checks
        old = run(101, GATE_NAME, GATE_WORKFLOW, "completed", "startup_failure", created=T0, event="pull_request_target")
        scheduled = run(102, GATE_NAME, GATE_WORKFLOW, "in_progress", None, created=T0, event="schedule")
        judging = run(103, GATE_NAME, GATE_WORKFLOW, "in_progress", None, created=T0, event="workflow_run")
        gh = FakeGh(pulls=[pr_row()], runs=runs + [old, scheduled, judging], checks=checks + [check(1030, "Judge the checks", judging, "in_progress")], statuses=[Status(GATE_JOB, "pending")])
        self.go(gh, now=self.PAST)
        self.assertEqual([p["state"] for p in gh.posts], ["success"])

    def test_a_workflow_that_changes_while_a_head_is_judged_is_not_posted_over(self) -> None:
        # The run list is read twice (before the judging and before the post): a difference means an event is judging it.
        base = self.site_only(pulls=[pr_row()])
        reads = [0]

        def gh(args: list[str]) -> str:
            if any("/actions/runs?" in a for a in args):
                reads[0] += 1
                if reads[0] == 2:
                    base.runs = base.runs + [run(201, "Kernel", 2, "in_progress", None, created=T0)]
            return base(args)

        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 0, text)
        self.assertEqual(base.posts, [])
        self.assertIn("left to the next judging", text)

    def test_a_status_that_could_not_be_set_is_not_set_again_and_the_next_sweep_judges_the_head_fresh(self) -> None:
        # Kernel is missing: the verdict is failure, which is final and which no sweep would read again. The post gets a 502,
        # and while a retry would wait, Kernel appears and passes. The verdict is not tried again; the head has no final
        # status, so the next sweep judges it fresh.
        base = self.site_only(pulls=[pr_row()])
        attempts: list[list[str]] = []

        def gh(args: list[str]) -> str:
            if any("/statuses/" in a for a in args):
                attempts.append(args)
                if len(attempts) == 1:
                    kernel = run(200, "Kernel", 2, created=T0)
                    base.runs = base.runs + [kernel]
                    base.checks = base.checks + [check(2000, "Kernel checks pass", kernel)]
                    raise GateError("502 Bad Gateway")
            return base(args)

        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 1, text)  # red, and it names the head
        self.assertIn("::error::#7 abc", text)
        self.assertIn("not tried again", text)
        self.assertEqual(len(attempts), 1, "a retry would set a verdict older than the runs")
        self.assertEqual(base.posts, [])
        code, text = self.go(gh, now=self.PAST + 600)
        self.assertEqual(code, 0, text)
        self.assertEqual([(p["sha"], p["state"]) for p in base.posts], [("abc", "success")])  # the fresh verdict
        self.assertEqual(len(attempts), 2)

    def test_one_head_that_cannot_be_read_does_not_stop_the_others(self) -> None:
        base = self.passing(pulls=[pr_row(7, head="abc"), pr_row(8, head="def")], statuses=[Status(GATE_JOB, "pending")])

        def gh(args: list[str]) -> str:
            if any("/abc/" in a or "head_sha=abc" in a for a in args):
                raise GateError("API rate limit exceeded")
            return base(args)

        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 1, text)  # the run is red, so someone looks
        self.assertEqual([(p["sha"], p["state"]) for p in base.posts], [("def", "success")])  # and never a made-up verdict on abc
        self.assertIn("::error::#7 abc", text)

    def test_when_the_time_for_reading_is_spent_the_sweep_says_how_far_it_got(self) -> None:
        now = [self.PAST]
        base = self.site_only(pulls=[pr_row(7, head="abc"), pr_row(8, head="def")])

        def gh(args: list[str]) -> str:
            if args[1] == "graphql":
                now[0] += gate.READ_BUDGET + 1  # the list of pull requests comes, so slowly that nothing may be read after it
            return base(args)

        import contextlib
        import io

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = gate.main([*self.ARGS, "--required", str(self.required)], gh=gh, sleep=lambda s: None, clock=lambda: now[0])
        self.assertEqual(code, 1)
        self.assertIn("were not swept", out.getvalue())
        self.assertEqual(base.posts, [])

    def test_when_github_cannot_be_read_no_status_is_set(self) -> None:
        gh = self.site_only(pulls=[pr_row()], fail_reads=True)
        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 1, text)
        self.assertEqual(gh.posts, [])

    def test_a_sweep_over_settled_heads_costs_one_query_for_every_50_and_nothing_for_a_head(self) -> None:
        # 120 open pull requests, each with a final status and checks that agree: this run, and three pages of the query.
        for state, rollup in (("success", "success"), ("failure", "failure"), ("success", None), ("success", "pending")):
            gh = self.site_only(pulls=[pr_row(n, head=f"h{n}", rollup=rollup) for n in range(1, 121)], statuses=[Status(GATE_JOB, state)])
            code, text = self.go(gh, now=self.PAST)
            self.assertEqual(code, 0, text)
            self.assertEqual(gh.paths(), ["repos/o/r/actions/runs/100", "graphql", "graphql", "graphql"], (state, rollup))
            self.assertEqual(gh.posts, [])

    def test_the_grace_counts_from_the_first_run_not_from_the_last_update(self) -> None:
        # A comment or a label updates a pull request and starts no workflow: only its first run (or, with none, its last
        # update) starts the grace time. Here the update is the later of the two, and then the earlier.
        gh = self.site_only(pulls=[pr_row(updated=at(gate.GRACE))])  # the first run was at T0
        self.go(gh, now=self.PAST)  # 660 s after the run, 60 s after the update
        self.assertEqual([p["state"] for p in gh.posts], ["failure"])
        gh = self.site_only(pulls=[pr_row(updated=at(-3600))])  # an hour before the run
        self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(gh.posts, [], "the update before the first run must not end the grace time early")

    def test_a_run_that_changes_between_the_two_reads_is_not_posted_over(self) -> None:
        # Not only a new run: one that is already there and finishes, ends otherwise or is re-run (it keeps its id).
        changes = {
            "status": lambda r: replace(r, status="in_progress", conclusion=None),
            "conclusion": lambda r: replace(r, conclusion="failure"),
            "attempt": lambda r: replace(r, attempt=2),
        }
        for what, change in changes.items():
            base = self.site_only(pulls=[pr_row()])
            reads = [0]

            def gh(args: list[str]) -> str:
                if any("/actions/runs?" in a for a in args):
                    reads[0] += 1
                    if reads[0] == 2:
                        base.runs = [change(r) for r in base.runs]
                return base(args)

            code, text = self.go(gh, now=self.PAST)
            self.assertEqual(code, 0, text)
            self.assertEqual(base.posts, [], what)
            self.assertIn("left to the next judging", text, what)

    def test_a_head_whose_status_is_error_is_judged_again_after_the_grace_time(self) -> None:
        # `error` is what the gate sets when it could not read the checks: it says nothing about them, so it is not final.
        self.assertEqual(gate.FINAL, {"success", "failure"})
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "error")])
        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 0, text)
        self.assertEqual([p["state"] for p in gh.posts], ["success"])  # a good pull request does not stay red
        self.assertIn("it was error", text)
        gh = self.site_only(pulls=[pr_row()], statuses=[Status(GATE_JOB, "error")])
        self.go(gh, now=self.PAST)
        self.assertEqual([p["state"] for p in gh.posts], ["failure"])  # and a bad one is told so
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "error")])
        self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(gh.posts, [])  # within the grace time it waits like any other head

    def test_a_success_that_its_checks_contradict_is_set_to_failure(self) -> None:
        # A success that nothing re-reads (forged, or stale) while a required check failed.
        kernel = run(200, "Kernel", 2, conclusion="failure", created=T0)
        gh = FakeGh(pulls=[pr_row(rollup="failure")], runs=[kernel], checks=[check(2000, "Kernel checks pass", kernel, conclusion="failure")], statuses=[Status(GATE_JOB, "success")])
        code, text = self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(code, 0, text)
        self.assertEqual([(p["sha"], p["state"]) for p in gh.posts], [("abc", "failure")])
        self.assertIn("Kernel: Kernel checks pass (failure)", gh.posts[0]["description"])
        self.assertIn("it was success", text)
        gh = FakeGh(pulls=[pr_row(rollup="error")], runs=[kernel], checks=[check(2000, "Kernel checks pass", kernel, conclusion="failure")], statuses=[Status(GATE_JOB, "success")])
        self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual([p["state"] for p in gh.posts], ["failure"])

    def test_a_doubted_success_is_not_held_to_the_grace_time(self) -> None:
        # Nothing here fails but a required check that is missing, and the head is inside the grace time: a new head would
        # wait (pending), a success the rollup doubts is set to failure at once (it is judged as final, not waited for).
        gh = self.site_only(pulls=[pr_row(rollup="failure")], statuses=[Status(GATE_JOB, "success")])
        code, text = self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(code, 0, text)
        self.assertEqual([p["state"] for p in gh.posts], ["failure"])
        self.assertIn("Kernel: Kernel checks pass", gh.posts[0]["description"])
        gh = self.site_only(pulls=[pr_row(rollup=None)], statuses=[Status(GATE_JOB, "pending")])
        self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(gh.posts, [])  # and a head that is only waiting for its first judging is skipped, as ever

    def test_a_success_that_its_checks_do_not_contradict_is_not_read_again(self) -> None:
        for rollup in ("success", "pending", "expected", None):
            gh = self.passing(pulls=[pr_row(rollup=rollup)], statuses=[Status(GATE_JOB, "success")])
            self.go(gh, now=self.PAST)
            self.assertEqual(gh.posts, [], rollup)
            self.assertEqual(gh.paths(), ["repos/o/r/actions/runs/100", "graphql"], rollup)

    def test_a_success_the_rollup_doubts_but_the_rules_pass_stands_and_one_that_is_busy_is_left_to_its_event(self) -> None:
        # The rules forgive some of what the rollup shows (a cancelled run replaced by a newer one): no failure is made up.
        gh = self.passing(pulls=[pr_row(rollup="failure")], statuses=[Status(GATE_JOB, "success")])
        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(code, 0, text)
        self.assertEqual(gh.posts, [])
        self.assertIn("still success", text)
        # A workflow that has started again makes the verdict pending: that is for the event that ends it, not a regression to pending.
        quality = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = self.passing(pulls=[pr_row(rollup="failure")], statuses=[Status(GATE_JOB, "success")])
        gh.runs.append(quality)
        gh.checks.append(check(2010, "Plan", quality, "in_progress"))
        code, text = self.go(gh, now=self.PAST)
        self.assertEqual(gh.posts, [])
        self.assertIn("success stands", text)

    def test_a_failure_set_over_a_success_is_not_posted_over_a_run_that_changes(self) -> None:
        kernel = run(200, "Kernel", 2, conclusion="failure", created=T0)
        base = FakeGh(pulls=[pr_row(rollup="failure")], runs=[kernel], checks=[check(2000, "Kernel checks pass", kernel, conclusion="failure")], statuses=[Status(GATE_JOB, "success")])
        reads = [0]

        def gh(args: list[str]) -> str:
            if any("/actions/runs?" in a for a in args):
                reads[0] += 1
                if reads[0] == 2:
                    base.runs = [replace(kernel, attempt=2, status="in_progress", conclusion=None)]
            return base(args)

        self.go(gh, now=T0_EPOCH + 60)
        self.assertEqual(base.posts, [])

    def test_a_sweep_over_the_recorded_answer(self) -> None:
        # The recorded pages: 463, 465 and 723 have no status (one with failing checks, one with none, one passing), 1497 failure,
        # 1540 pending, 1549 and 1553 success with passing checks. At 01:00 on 5 Dec every one is past the grace time.
        gh = FakeGh(graphql=RECORDED_PULLS)
        code, text = self.go(gh, now=gate.parse_time("2026-12-05T01:00:00Z"))
        self.assertEqual(code, 0, text)
        self.assertEqual(
            [(p["sha"][:7], p["state"]) for p in gh.posts],
            [("44a00ed", "failure"), ("a55ea76", "failure"), ("52ffe57", "failure"), ("2b44ab2", "failure")],  # nothing ran, so the required workflows did not
        )
        for settled in ("760005873fc6", "e07acec119fc", "a46f459a0d85"):  # 1497, 1549, 1553: no commit was read
            self.assertFalse([path for path in gh.paths() if settled in path], settled)
        self.assertEqual(sum(1 for path in gh.paths() if path == "graphql"), 2)

    def test_a_pull_request_the_answer_is_wrong_about_is_named_and_the_others_are_judged(self) -> None:
        # An error for one pull request's rollup (GitHub leaves it null, which would read as "nothing ran"), a last commit that
        # is not the head, a field that is missing: each is that pull request's problem; the sweep is red and judges the rest.
        def change(doc: dict) -> None:
            nodes = doc["data"]["repository"]["pullRequests"]["nodes"]
            doc["errors"] = [node_error(0)]
            nodes[0]["commits"]["nodes"][0]["commit"]["statusCheckRollup"] = None
            nodes[2]["commits"]["nodes"][0]["commit"]["oid"] = "zzzzzzz"
            del nodes[3]["updatedAt"]

        rows = [pr_row(7, head="abc"), pr_row(8, head="def"), pr_row(9, head="ghi"), pr_row(10, head="jkl")]
        base = self.site_only(pulls=rows)
        code, text = self.go(changed_answer(base, change), now=self.PAST)
        self.assertEqual(code, 1, text)
        for named in ("::error::#7 abc", "::error::#9 ghi", "::error::#10 jkl"):
            self.assertIn(named, text)
        self.assertEqual([(p["sha"], p["state"]) for p in base.posts], [("def", "failure")])
        self.assertNotIn("::error::#8", text)

    def test_an_answer_that_is_wrong_as_a_whole_still_ends_the_sweep(self) -> None:
        base = self.site_only(pulls=[pr_row()])
        code, text = self.go(changed_answer(base, lambda doc: doc.update(errors=[{"message": "Something went wrong"}])), now=self.PAST)
        self.assertEqual(code, 1, text)
        self.assertEqual(base.posts, [])

    def test_the_summary_lists_what_was_done(self) -> None:
        gh = self.site_only(pulls=[pr_row()])
        path = Path(self.tmp.name) / "summary.md"
        self.go(gh, "--summary", str(path), now=self.PAST)
        text = path.read_text(encoding="utf-8")
        self.assertIn("## Sweep of the open pull requests", text)
        self.assertIn("#7 abc: set failure", text)

    def test_a_sweep_needs_no_commit_and_a_judging_needs_one(self) -> None:
        import contextlib
        import io

        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            gate.main(["--repo", "o/r", "--run-id", "100", "--base", "main"], gh=FakeGh())
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            gate.main(["--sweep", "--audit", "--repo", "o/r", "--run-id", "100", "--base", "main"], gh=FakeGh())


class Pulls(unittest.TestCase):
    """fetch_pulls: every open pull request in one GraphQL query for each 50, read from the answer GitHub gave."""

    def test_a_recorded_answer_is_read(self) -> None:
        gh = FakeGh(graphql=RECORDED_PULLS)
        pulls, problems = gate.fetch_pulls("spareware-co-op/spareware", "main", gh)
        self.assertEqual(problems, [])
        self.assertEqual(
            [(p.number, p.posted, p.rollup) for p in pulls],
            [(463, None, "failure"), (465, None, None), (723, None, "success"), (1497, "failure", "failure"), (1540, "pending", "pending"), (1549, "success", "success"), (1553, "success", "success")],
        )
        self.assertEqual((pulls[2].head, pulls[2].updated_at), ("52ffe57035138c9ce4181b5dd8b9330b9ad6d329", "2026-11-09T18:45:45Z"))
        self.assertEqual(pulls[6].head, "a46f459a0d85a628630d9aa486d1f101f0bddeac")

    def test_the_query_is_sent_with_its_values_apart_and_the_cursor_of_a_page_asks_for_the_next(self) -> None:
        gh = FakeGh(graphql=RECORDED_PULLS)
        gate.fetch_pulls("spareware-co-op/spareware", "main", gh)
        self.assertEqual(len(gh.calls), 2)  # two pages, two requests
        cursor = RECORDED_PULLS[0]["data"]["repository"]["pullRequests"]["pageInfo"]["endCursor"]
        for call, after in zip(gh.calls, (None, cursor)):
            self.assertEqual(call[:2], ["api", "graphql"])
            self.assertNotIn("-F", call)  # `-F` reads a value that starts with @ as a file
            pairs = dict(kv.split("=", 1) for flag, kv in zip(call, call[1:]) if flag == "-f")
            self.assertEqual(pairs.get("after"), after)
            self.assertEqual((pairs["owner"], pairs["name"], pairs["base"]), ("spareware-co-op", "spareware", "main"))
            self.assertEqual(pairs["query"], gate.GQL_PULLS)
        for part in ('statusCheckRollup { state }', 'context(name: "All checks pass")', "states: OPEN", "baseRefName: $base", "first: 50", "commits(last: 1)"):
            self.assertIn(part, gate.GQL_PULLS)
        for value in ("spareware-co-op", "spareware", "main"):  # a value in the text of the query could change the query
            self.assertNotIn(f'"{value}"', gate.GQL_PULLS)

    def test_the_pages_of_a_long_list_are_all_read(self) -> None:
        gh = FakeGh(pulls=[pr_row(n, head=f"h{n}", rollup="success") for n in range(1, 8)], page_size=3)
        self.assertEqual([p.number for p in gate.fetch_pulls("o/r", "main", gh)[0]], [1, 2, 3, 4, 5, 6, 7])
        self.assertEqual(len(gh.calls), 3)

    def test_what_the_query_did_not_ask_for_is_dropped(self) -> None:
        rows = [pr_row(1, head="h1"), pr_row(2, state="closed", head="h2"), pr_row(3, base="other", head="h3")]
        pulls, problems = gate.fetch_pulls("o/r", "main", FakeGh(pulls=rows))
        self.assertEqual(([p.number for p in pulls], problems), ([1], []))

    def test_an_answer_that_is_wrong_as_a_whole_is_an_error_not_a_pass(self) -> None:
        good = json.loads(FakeGh(pulls=[pr_row(1, head="h1", rollup="success")])(["api", "graphql"]))
        cases = {
            "errors": {**good, "errors": [{"message": "Something went wrong"}]},
            "an error of no pull request": {**good, "errors": [{"message": "x", "path": ["repository", "pullRequests", "pageInfo"]}]},
            "an error of the list": {**good, "errors": [{"message": "x", "path": [*NODE, "first"]}]},
            "an error of another list": {**good, "errors": [{"message": "x", "path": ["repository", "issues", "nodes", 0, "title"]}]},
            "one error of one pull request and one of none": {**good, "errors": [node_error(0), {"message": "rate limit"}]},
            "no data": {"errors": None},
            "no page": {"data": {"repository": None}},
            "not a document": [],
        }
        for what, doc in cases.items():
            with self.assertRaises(GateError, msg=what):
                gate.fetch_pulls("o/r", "main", lambda args, doc=doc: json.dumps(doc))
        with self.assertRaises(GateError):
            gate.fetch_pulls("o/r", "main", lambda args: "not json")

    def test_a_pull_request_the_answer_is_wrong_about_is_left_out_and_named_and_the_others_are_kept(self) -> None:
        def change(doc: dict) -> None:
            nodes = doc["data"]["repository"]["pullRequests"]["nodes"]
            doc["errors"] = [node_error(0, "boom\n::error::made up")]
            nodes[0]["commits"]["nodes"][0]["commit"]["statusCheckRollup"] = None
            nodes[1]["commits"]["nodes"][0]["commit"]["oid"] = "h9"
            nodes[1]["headRefOid"] = "h" + chr(10) + "::error::made up"
            del nodes[2]["updatedAt"]
            nodes[3]["commits"]["nodes"] = []

        gh = FakeGh(pulls=[pr_row(n, head=f"h{n}", rollup="success") for n in (1, 2, 3, 4, 5)])
        pulls, problems = gate.fetch_pulls("o/r", "main", changed_answer(gh, change))
        self.assertEqual([p.number for p in pulls], [5])
        self.assertEqual(len(problems), 4, problems)
        self.assertEqual(problems[0], "#1 h1: GitHub could not read it: boom ::error::made up")
        self.assertEqual(problems[1], "#2 h ::err: the last commit is not the head (h9 and h ::err)")  # one line, whatever the answer holds
        self.assertTrue(problems[2].startswith("#3 h3: its answer lacks a field: KeyError('updatedAt')"), problems[2])
        self.assertTrue(problems[3].startswith("#4 h4: its answer lacks a field: IndexError"), problems[3])
        self.assertFalse([p for p in problems if "\n" in p])

    def test_the_place_of_an_error_is_its_place_in_its_own_page(self) -> None:
        gh = FakeGh(pulls=[pr_row(n, head=f"h{n}", rollup="success") for n in (1, 2, 3, 4)], page_size=2)
        pulls, problems = gate.fetch_pulls("o/r", "main", changed_answer(gh, lambda doc: doc.update(errors=[node_error(1)]), only_call=2))
        self.assertEqual([p.number for p in pulls], [1, 2, 3])
        self.assertEqual([p.split(":")[0] for p in problems], ["#4 h4"])
        pulls, problems = gate.fetch_pulls("o/r", "main", changed_answer(gh, lambda doc: doc.update(errors=[node_error(1)])))  # in each page
        self.assertEqual([p.number for p in pulls], [1, 3])
        self.assertEqual([p.split(":")[0] for p in problems], ["#2 h2", "#4 h4"])

    def test_a_list_that_never_ends_is_an_error(self) -> None:
        endless = json.dumps({"data": {"repository": {"pullRequests": {"pageInfo": {"hasNextPage": True, "endCursor": "c"}, "nodes": []}}}})
        old = gate.MAX_PULL_PAGES
        gate.MAX_PULL_PAGES = 3
        try:
            with self.assertRaises(GateError):
                gate.fetch_pulls("o/r", "main", lambda args: endless)
        finally:
            gate.MAX_PULL_PAGES = old


class Audit(GateCase):
    """--audit: fails when the late judging has not run for an open pull request that is past the grace time."""

    ARGS = ["--audit", "--repo", "o/r", "--run-id", "100", "--base", "main"]
    DUE = T0_EPOCH + gate.GRACE + gate.AUDIT_SLACK + 60

    def site_only(self, **kw) -> FakeGh:
        other = run(200, "Site", 4, created=T0)
        return FakeGh(runs=[other], checks=[check(2000, "Build", other)], **kw)

    def test_a_head_past_the_grace_time_with_no_status_fails(self) -> None:
        gh = self.site_only(pulls=[pr_row()])
        code, text = self.go(gh, now=self.DUE)
        self.assertEqual(code, 1, text)
        self.assertIn("::error::#7 abc", text)
        self.assertIn("the late judging has not run", text)
        self.assertEqual(gh.posts, [])  # an audit only reads

    def test_a_head_with_no_status_fails_whatever_the_checks_say(self) -> None:
        # Every check passed, yet no judging ever set the status: the pull request would wait for it for ever.
        code, text = self.go(self.passing(pulls=[pr_row()]), now=self.DUE)
        self.assertEqual(code, 1, text)
        self.assertIn("no status", text)

    def test_a_head_whose_status_is_error_for_good_fails(self) -> None:
        # The gate could not read the checks, and no sweep has judged it again since: a pull request red for no reason.
        code, text = self.go(self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "error")]), now=self.DUE)
        self.assertEqual(code, 1, text)
        self.assertIn("a judging now says success", text)

    def test_a_head_that_is_young_is_not_due(self) -> None:
        for now in (T0_EPOCH + 60, T0_EPOCH + gate.GRACE + 60, T0_EPOCH + gate.GRACE + gate.AUDIT_SLACK - 1):
            code, text = self.go(self.site_only(pulls=[pr_row()]), now=now)
            self.assertEqual(code, 0, text)

    def test_a_final_status_is_a_judging_that_ran(self) -> None:
        for state in ("success", "failure"):
            code, text = self.go(self.site_only(pulls=[pr_row()], statuses=[Status(GATE_JOB, state)]), now=self.DUE)
            self.assertEqual(code, 0, text)

    def test_a_pending_status_is_fine_while_a_workflow_is_really_going(self) -> None:
        going = run(201, "Kernel quality", 3, "in_progress", None, created=T0)
        gh = self.site_only(pulls=[pr_row()], statuses=[Status(GATE_JOB, "pending")])
        gh.runs.append(going)
        gh.checks.append(check(2010, "Plan", going, "in_progress"))
        code, text = self.go(gh, now=self.DUE)
        self.assertEqual(code, 0, text)

    def test_a_pending_status_that_a_judging_now_would_settle_fails(self) -> None:
        gh = self.site_only(pulls=[pr_row()], statuses=[Status(GATE_JOB, "pending")])  # the required workflow never ran: it is a failure now
        code, text = self.go(gh, now=self.DUE)
        self.assertEqual(code, 1, text)
        self.assertIn("a judging now says failure", text)

    def test_a_closed_pull_request_and_no_pull_request_are_fine(self) -> None:
        for pulls in ([], [pr_row(state="closed")], [pr_row(base="other")]):
            code, text = self.go(self.site_only(pulls=pulls), now=self.DUE)
            self.assertEqual(code, 0, text)

    def test_one_head_that_cannot_be_read_is_a_problem_and_the_others_are_still_checked(self) -> None:
        base = self.site_only(pulls=[pr_row(7, head="abc"), pr_row(8, head="def")])

        def gh(args: list[str]) -> str:
            if any("/abc/" in a or "head_sha=abc" in a for a in args):  # the audit's only read of a head is its list of runs
                raise GateError("API rate limit exceeded")
            return base(args)

        code, text = self.go(gh, now=self.DUE)
        self.assertEqual(code, 1, text)
        self.assertIn("::error::#7 abc: could not be checked", text)  # not "no status": it could not be read
        self.assertNotIn("no status `All checks pass` 0 minutes", text)
        self.assertIn("#8 def", text)  # still looked at
        self.assertIn("::error::#8 def", text)  # and it has no status either

    def test_a_failure_that_a_judging_now_says_is_a_success_fails_the_audit(self) -> None:
        # A check was re-run and passed, but the judging that follows it never came: the failure is final, no sweep reads it.
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "failure")])
        code, text = self.go(gh, now=self.DUE)
        self.assertEqual(code, 1, text)
        self.assertIn("::error::#7 abc: failure, but a judging now says success", text)
        self.assertEqual(gh.posts, [])  # an audit only reads

    def test_a_failure_that_a_judging_now_agrees_with_or_cannot_settle_is_fine(self) -> None:
        for what, gh in {
            "still failing": self.site_only(pulls=[pr_row()], statuses=[Status(GATE_JOB, "failure")]),  # the required workflow never ran
        }.items():
            code, text = self.go(gh, now=self.DUE)
            self.assertEqual(code, 0, f"{what}: {text}")
            self.assertIn("#7 abc: failure", text)
        # A re-run that is going: the judging says pending, and its own finish judges it.
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "failure")])
        gh.runs.append(run(201, "Kernel quality", 3, "in_progress", None, created=T0))
        gh.checks.append(check(2010, "Plan", gh.runs[-1], "in_progress"))
        code, text = self.go(gh, now=self.DUE)
        self.assertEqual(code, 0, text)
        # A failure that is still young is not read again (the event that set it may be judging the next change).
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "failure")])
        code, text = self.go(gh, now=T0_EPOCH + gate.GRACE + gate.AUDIT_SLACK - 1)
        self.assertEqual(code, 0, text)
        self.assertNotIn("/check-runs", " ".join(gh.paths()))

    def test_a_success_is_not_read_again_by_the_audit(self) -> None:
        gh = self.passing(pulls=[pr_row()], statuses=[Status(GATE_JOB, "success")])
        code, text = self.go(gh, now=self.DUE)
        self.assertEqual(code, 0, text)
        self.assertEqual(gh.paths(), ["repos/o/r/actions/runs/100", "graphql"])

    def test_a_pull_request_the_answer_is_wrong_about_is_named_and_the_others_are_audited(self) -> None:
        def change(doc: dict) -> None:
            nodes = doc["data"]["repository"]["pullRequests"]["nodes"]
            doc["errors"] = [node_error(0)]
            nodes[0]["commits"]["nodes"][0]["commit"]["statusCheckRollup"] = None
            nodes[2]["commits"]["nodes"][0]["commit"]["oid"] = "zzzzzzz"

        base = self.site_only(pulls=[pr_row(7, head="abc", rollup="success"), pr_row(8, head="def"), pr_row(9, head="ghi")], statuses=[])
        code, text = self.go(changed_answer(base, change), now=self.DUE)
        self.assertEqual(code, 1, text)
        self.assertIn("::error::#7 abc: GitHub could not read it", text)
        self.assertIn("::error::#9 ghi: the last commit is not the head", text)
        self.assertIn("::error::#8 def: no status", text)  # and the one that is fine was audited
        self.assertEqual(base.posts, [])

    def test_an_answer_that_is_wrong_as_a_whole_fails_the_audit(self) -> None:
        base = self.site_only(pulls=[pr_row()])
        code, text = self.go(changed_answer(base, lambda doc: doc.update(errors=[{"message": "Something went wrong"}])), now=self.DUE)
        self.assertEqual(code, 1, text)


class Reading(unittest.TestCase):
    def fake(self, answers: dict[str, str]):
        calls: list[list[str]] = []

        def gh(args: list[str]) -> str:
            calls.append(args)
            for key, out in answers.items():
                if key in args[2]:
                    return out
            raise GateError("no such call " + args[2])

        gh.calls = calls  # type: ignore[attr-defined]
        return gh

    def test_runs_are_read_with_their_event_and_creation_time(self) -> None:
        row = {"id": 5, "name": "Kernel", "workflow_id": 2, "status": "completed", "conclusion": "success", "check_suite_id": 50, "created_at": T0, "run_attempt": 2, "event": "pull_request"}
        gh = self.fake({"actions/runs?head_sha=abc": json.dumps(row) + "\n"})
        self.assertEqual(gate.fetch_runs("o/r", "abc", gh), [Run(5, "Kernel", 2, "completed", "success", 50, T0, 2, "pull_request")])
        self.assertIn("--paginate", gh.calls[0])

    def test_check_runs_are_read_with_every_attempt(self) -> None:
        gh = self.fake({"check-runs": json.dumps({"id": 7, "name": "Tests", "status": "completed", "conclusion": "success", "suite": 50}) + "\n"})
        self.assertEqual([c.id for c in gate.fetch_checks("o/r", "abc", gh)], [7])
        self.assertIn("filter=all", gh.calls[0][2])  # the newer-attempt rule is ours, not GitHub's
        self.assertNotIn("filter=latest", gh.calls[0][2])

    def test_an_answer_that_lacks_a_field_is_an_error_not_a_pass(self) -> None:
        with self.assertRaises(GateError):
            gate.fetch_runs("o/r", "abc", self.fake({"actions/runs": json.dumps({"id": 5}) + "\n"}))
        with self.assertRaises(GateError):
            gate.fetch_statuses("o/r", "abc", self.fake({"/status": json.dumps({"context": "x"}) + "\n"}))
        with self.assertRaises(GateError):
            gate.fetch_checks("o/r", "abc", self.fake({"check-runs": "not json\n"}))

    def test_read_own(self) -> None:
        self.assertEqual(gate.read_own("o/r", "9", lambda args: "[9,123]\n"), Own(9, 123))
        for bad in ("null\n", "[1]\n", "[1,null]\n", "nonsense\n"):
            with self.assertRaises(GateError, msg=bad):
                gate.read_own("o/r", "9", lambda args, bad=bad: bad)

    def test_a_failed_gh_call_is_an_error(self) -> None:
        with self.assertRaises(GateError):
            gate.run_gh(["definitely-not-a-gh-command-xyz"])

    def test_retrying_waits_longer_each_time_and_gives_up(self) -> None:
        waits: list[float] = []
        calls: list[int] = []

        def read() -> int:
            calls.append(1)
            if len(calls) < 4:
                raise GateError("down")
            return 7

        self.assertEqual(gate.retrying(read, waits.append, lambda line: None), 7)
        self.assertEqual(waits, [5, 10, 20])
        calls.clear()
        waits.clear()

        def never() -> int:
            calls.append(1)
            raise GateError("down")

        with self.assertRaises(GateError):
            gate.retrying(never, waits.append, lambda line: None)
        self.assertEqual(len(calls), gate.MAX_READ_ERRORS)
        self.assertLessEqual(sum(waits), 5 * 60)  # nowhere near the job's cap

    def test_retrying_stops_at_the_deadline(self) -> None:
        now = [0.0]
        calls: list[int] = []

        def sleep(s: float) -> None:
            now[0] += s

        def never() -> int:
            calls.append(1)
            raise GateError("down")

        with self.assertRaises(GateError):
            gate.retrying(never, sleep, lambda line: None, deadline=12, clock=lambda: now[0])
        self.assertEqual(len(calls), 2)  # after the first failure it waits 5 s; the 10 s wait after the second would pass 12 s
        self.assertEqual(now[0], 5)


class Summary(unittest.TestCase):
    def test_lists_failed_and_pending(self) -> None:
        v = gate.Verdict(failed=["Kernel: Tests (failure)"], pending=["Site: build"], ignored=[], passed=3)
        text = gate.summary(v, 5)
        self.assertIn("failure", text)
        self.assertIn("Kernel: Tests (failure)", text)
        self.assertIn("Site: build", text)
        self.assertIn("Requests to GitHub: 5", text)
        self.assertIn("Nothing was judged", gate.summary(None))


WORKFLOWS = Path(__file__).resolve().parents[3] / ".github" / "workflows"


def trigger_names(lines: list[str]) -> dict[str, list[str]]:
    """The events a workflow runs on, each with the lines of its configuration, whichever way `on:` is written:
    `on: pull_request`, `on: [push, pull_request]`, a list of names, or a map (`pull_request:` with nothing, `{}` or a
    block under it)."""
    for i, line in enumerate(lines):
        m = re.match(r"^on:\s*(.*)$", line)
        if not m:
            continue
        rest = m.group(1).strip()
        if rest:
            names = [n.strip().strip("\"'") for n in rest.strip("[]").split(",") if n.strip()]
            return {n: [] for n in names}
        events: dict[str, list[str]] = {}
        current = None
        for follow in lines[i + 1:]:
            if follow.strip() and not follow.startswith(" "):
                break
            if not follow.strip():
                continue
            item = re.match(r"^  - (\S+)\s*$", follow)
            key = re.match(r"^  ([A-Za-z_]+):\s*(.*)$", follow)
            if item:
                events[item.group(1)] = []
                current = None
            elif key:
                current = key.group(1)
                events[current] = []
            elif current is not None:
                events[current].append(follow)
        return events
    return {}


def runs_on_every_pull_request(events: dict[str, list[str]]) -> bool:
    """A `pull_request` trigger with no filter that could keep a pull request into main away."""
    if "pull_request" not in events:
        return False
    text = "\n".join(events["pull_request"])
    types = re.search(r"types:\s*\[(.*?)\]", text)
    branches = re.search(r"branches:\s*\[(.*?)\]", text)
    return "paths" not in text and (types is None or "opened" in types.group(1)) and (branches is None or "main" in branches.group(1))


class Workflow(unittest.TestCase):
    """The workflow files and the script must agree, and a pull request must not be able to change its own gate."""

    def text(self, name: str = "always-gate.yml") -> str:
        return (WORKFLOWS / name).read_text(encoding="utf-8")

    def code(self, name: str = "always-gate.yml") -> str:
        """The workflow without its comments and blank lines."""
        lines = [line.split(" #")[0].rstrip() for line in self.text(name).splitlines() if not line.strip().startswith("#")]
        return "\n".join(line for line in lines if line.strip())

    def test_the_trigger_forms_are_all_read(self) -> None:
        forms = {
            "on: pull_request\n": True,
            "on: [pull_request]\n": True,
            "on: [push, pull_request]\n": True,
            "on:\n  pull_request: {}\n": True,
            "on:\n  pull_request:\n": True,
            "on:\n  push:\n    branches: [main]\n  pull_request:\n": True,
            "on:\n  - push\n  - pull_request\n": True,
            "on:\n  pull_request:\n    paths:\n      - x\n": False,
            "on:\n  pull_request:\n    types: [closed]\n": False,
            "on:\n  pull_request:\n    branches: [release]\n": False,
            "on:\n  push:\n": False,
            "on: push\n": False,
        }
        for text, expected in forms.items():
            events = trigger_names(text.splitlines())
            self.assertEqual(runs_on_every_pull_request(events), expected, text)

    def test_the_gate_runs_on_exactly_the_events_that_judge_a_commit(self) -> None:
        # Dropping `completed` would leave the status pending; `pull_request_target` is blocked on public repositories
        # since 2 Dec 2026 and every run of it ended startup_failure (issue #1548): it must not come back.
        code = self.code()
        events = trigger_names(code.splitlines())
        self.assertEqual(sorted(events), ["schedule", "workflow_run"])
        self.assertNotIn("pull_request", code.replace("pull-requests", ""))
        self.assertIn("types: [completed]", "\n".join(events["workflow_run"]))
        self.assertEqual(re.findall(r'- cron: "([^"]+)"', "\n".join(events["schedule"])), [SWEEP_CRON, AUDIT_CRON])

    def test_the_sweep_comes_often_enough_for_the_grace_time_and_the_audit_slack(self) -> None:
        minutes = sorted(int(m) for m in SWEEP_CRON.split()[0].split(","))
        self.assertEqual(SWEEP_CRON.split()[1:], ["*", "*", "*", "*"])  # every hour
        gaps = [b - a for a, b in zip(minutes, minutes[1:])] + [60 - minutes[-1] + minutes[0]]
        self.assertLessEqual(max(gaps), 10)  # a head is judged within 10 minutes of the end of its grace time
        self.assertGreaterEqual(gate.AUDIT_SLACK, 3 * max(gaps) * 60)  # and the audit allows for a sweep or two that start late
        self.assertEqual(AUDIT_CRON.split()[2:], ["*", "*", "*"])  # once a day

    def test_the_workflow_run_patterns_match_every_workflow_but_the_gates_own(self) -> None:
        patterns = json.loads(re.search(r"workflows:\s*(\[.*\])", self.code()).group(1))
        self.assertEqual(len(patterns), 4)
        names = {}
        for path in sorted(WORKFLOWS.glob("*.yml")):
            m = re.search(r"(?m)^name:\s*(.*)$", path.read_text(encoding="utf-8"))
            names[path.name] = m.group(1).strip().strip("\"'")
        self.assertEqual(names["always-gate.yml"], GATE_NAME)
        for filename, name in names.items():
            matched = any(fnmatch.fnmatchcase(name, pattern) for pattern in patterns)
            if filename == "always-gate.yml":
                self.assertFalse(matched, "the gate must not start itself")
            else:
                self.assertTrue(matched, f"finishing {filename} ({name}) would not judge the commit: no pattern matches its name")
        self.assertTrue(any(fnmatch.fnmatchcase(n, p) for n in ("Tests of the gate",) for p in patterns))

    def test_the_jobs_and_their_conditions(self) -> None:
        code = self.code()
        self.assertEqual(re.findall(r"(?m)^  (\w+):$", code[code.index("jobs:"):]), ["judge", "sweep", "audit"])
        # Each job runs on its own event, and the two scheduled ones on their own cron (the `if`s name the cron of `on:`).
        self.assertIn(f"if: github.event_name == 'workflow_run' && github.event.workflow_run.name != '{GATE_NAME}'", code)
        self.assertIn(f"if: github.event_name == 'schedule' && github.event.schedule == '{SWEEP_CRON}'", code)
        self.assertIn(f"if: github.event_name == 'schedule' && github.event.schedule == '{AUDIT_CRON}'", code)
        self.assertEqual(code.count("    if: "), 3)
        for name in re.findall(r"(?m)^    name: (.*)$", code):
            self.assertNotEqual(name, GATE_JOB, "a job must not have the status's name")
        sweep = code[code.index("  sweep:"):code.index("  audit:")]
        audit = code[code.index("  audit:"):]
        self.assertIn("gate.py --sweep ", sweep)
        self.assertIn("gate.py --audit ", audit)
        self.assertEqual(code.count("--sweep"), 1)
        self.assertEqual(code.count("--audit"), 1)
        for gone in ("--late", "--pr ", "needs:"):
            self.assertNotIn(gone, code)

    WRITES = {"contents": "read", "actions": "read", "checks": "read", "pull-requests": "read", "statuses": "write"}
    READS = {**WRITES, "statuses": "read"}

    def effective_permissions(self) -> dict[str, dict[str, str]]:
        """The token each job of the gate's workflow gets: its own `permissions` block when it has one (GitHub then gives it
        nothing the block does not name), else the workflow's."""
        lines = self.code().splitlines()

        def read(block: list[str]) -> dict[str, str]:
            return dict(re.match(r"\s*([\w-]+):\s*(\w+)$", line).groups() for line in block)

        workflow = read(self.block(lines, "permissions:", 0))
        jobs = self.block(lines, "jobs:", 0)
        ids = [i for i, line in enumerate(jobs) if re.match(r"^  \w+:$", line)]
        result = {}
        for n, i in enumerate(ids):
            body = jobs[i + 1: ids[n + 1] if n + 1 < len(ids) else len(jobs)]
            own = self.block(body, "permissions:", 4)
            result[jobs[i].strip().rstrip(":")] = read(own) if own else workflow
        return result

    def test_the_permissions_block_is_exactly_this(self) -> None:
        # No permissions block means the repository's default token; anything more than a status write is too much, and a
        # job that only reads (the audit) has a block of its own that does not even write one.
        code = self.code()
        expected = "permissions:\n  contents: read\n  actions: read\n  checks: read\n  pull-requests: read\n  statuses: write\n"
        self.assertIn(expected, code + "\n")
        self.assertEqual(code.count("permissions:"), 2)  # the workflow's, and the audit's
        self.assertEqual(code.count(": write"), 1)
        self.assertEqual(self.effective_permissions(), {"judge": self.WRITES, "sweep": self.WRITES, "audit": self.READS})
        self.assertNotIn("write-all", code)
        self.assertNotIn("secrets.", code)
        tests = self.code("always-gate-tests.yml")
        self.assertIn("permissions:\n  contents: read\n", tests + "\n")
        self.assertNotIn(": write", tests)

    def test_no_job_runs_long_and_the_numbers_agree_with_the_script(self) -> None:
        for name in ("always-gate.yml", "always-gate-tests.yml"):
            minutes = [int(m) for m in re.findall(r"timeout-minutes: (\d+)", self.code(name))]
            self.assertTrue(minutes, name)
            self.assertLessEqual(max(minutes), 15, name)  # nothing near a job's 360-minute cap
        self.assertNotIn("sleep", self.code())  # nothing waits out the grace time: the sweep judges after it

    def test_the_concurrency_groups(self) -> None:
        code = self.code()
        self.assertIn("group: all-checks-${{ github.event.workflow_run.head_sha }}\n      cancel-in-progress: false", code)
        # One sweep at a time, and never cancelled half way: a cancelled sweep would leave heads unjudged for 10 minutes.
        self.assertIn("group: all-checks-sweep\n      cancel-in-progress: false", code)
        self.assertEqual(code.count("cancel-in-progress: false"), 2)
        self.assertNotIn("cancel-in-progress: true", code)
        self.assertIn("cancel-in-progress: true", self.code("always-gate-tests.yml"))

    def checkouts(self, code: str) -> list[str]:
        parts = code.split("actions/checkout")[1:]
        return [p[: p.index("- name:")] for p in parts]

    def test_the_checkouts_take_main_only(self) -> None:
        slices = self.checkouts(self.code())
        self.assertEqual(len(slices), 3)  # judge, sweep, audit
        for checkout in slices:
            self.assertIn("persist-credentials: false", checkout)  # the slice is the checkout step, not empty
            self.assertIn("sparse-checkout: tools/always-gate", checkout)
            self.assertNotIn("ref:", checkout)
            self.assertNotIn("pull_request.head", checkout)
        self.assertIn("persist-credentials: false", self.checkouts(self.code("always-gate-tests.yml"))[0])

    def run_steps(self, name: str) -> list[str]:
        return self.run_steps_in(self.text(name))

    @staticmethod
    def run_steps_in(text: str) -> list[str]:
        """The text of every `run:` step of a workflow."""
        lines = text.splitlines()
        steps = []
        for i, line in enumerate(lines):
            m = re.match(r"^(\s*)(- )?run:\s*(.*)$", line)
            if not m:
                continue
            indent = len(m.group(1)) + (2 if m.group(2) else 0)
            body = [m.group(3)]
            for follow in lines[i + 1:]:
                if follow.strip() and len(follow) - len(follow.lstrip()) <= indent:
                    break
                body.append(follow)
            steps.append("\n".join(body))
        return steps

    def test_no_text_of_the_pull_request_is_put_in_a_shell_command(self) -> None:
        # An expression in a run: step is pasted into the script before the shell sees it: a pull request's title,
        # branch name or body could then run commands. Values go in `env:` and are read as variables.
        for name in ("always-gate.yml", "always-gate-tests.yml"):
            steps = self.run_steps(name)
            self.assertTrue(steps, f"no run step found in {name}: the reader is broken")
            for step in steps:
                self.assertNotIn("${{", step, name)
                self.assertNotIn("github.event", step, name)
                self.assertNotIn("github.head_ref", step, name)
        sample = "jobs:\n  x:\n    steps:\n      - run: echo ${{ github.event.pull_request.title }}\n"
        self.assertIn("${{", self.run_steps_in(sample)[0])
        code = self.code()
        self.assertEqual(len(re.findall(r"(?m)^          (?:SHA|CONCLUSION|RUN_EVENT): ", code)), 3)  # the finished run's values reach the script as env data
        self.assertNotIn("github.event.pull_request", code)  # a pull request's own event no longer starts the gate
        self.assertEqual(len(self.run_steps("always-gate.yml")), 3)

    def test_the_gate_workflow_does_not_name_the_required_file(self) -> None:
        self.assertNotIn("--required", self.code())

    def test_the_tests_run_in_their_own_workflow_on_the_pull_request_code(self) -> None:
        code = self.code("always-gate-tests.yml")
        events = trigger_names(code.splitlines())
        self.assertEqual(sorted(events), ["pull_request"])
        self.assertNotIn("pull_request_target", code)
        self.assertNotIn("secrets.", code)
        self.assertIn("tools/always-gate/tests/test_gate.py", code)
        self.assertNotIn("test_gate.py", self.code())
        self.assertFalse(code.startswith("name: G"), "its name must not begin with G, or finishing it would not judge the commit")
        # A change to the gate or to any workflow file starts it (it reads the workflow files).
        self.assertIn('paths:\n      - "tools/always-gate/**"\n      - ".github/workflows/*.yml"', code)

    # ---- the required list against the workflow files

    def workflow_facts(self) -> dict[str, dict]:
        """For each workflow file: its name, whether it runs on every pull request, and its jobs' names and `if`s."""
        facts = {}
        for path in sorted(WORKFLOWS.glob("*.yml")):
            lines = [line.split(" #")[0].rstrip() for line in path.read_text(encoding="utf-8").splitlines() if not line.strip().startswith("#")]
            name = next(m.group(1).strip().strip("\"'") for m in (re.match(r"^name:\s*(.*)$", line) for line in lines) if m)
            jobs = {}
            job_lines = self.block(lines, "jobs:", 0)
            ids = [i for i, line in enumerate(job_lines) if re.match(r"^  [A-Za-z0-9_-]+:\s*$", line)]
            for n, i in enumerate(ids):
                body = job_lines[i + 1: ids[n + 1] if n + 1 < len(ids) else len(job_lines)]
                job_name = next((m.group(1).strip().strip("\"'") for m in (re.match(r"^    name:\s*(.*)$", line) for line in body) if m), None)
                job_if = next((m.group(1).strip() for m in (re.match(r"^    if:\s*(.*)$", line) for line in body) if m), None)
                jobs[job_name or job_lines[i].strip().rstrip(":")] = job_if
            facts[path.name] = {"name": name, "unfiltered": runs_on_every_pull_request(trigger_names(lines)), "jobs": jobs}
        return facts

    @staticmethod
    def block(lines: list[str], header: str, indent: int) -> list[str]:
        """The lines under `header` (at `indent`) that are indented deeper than it."""
        for i, line in enumerate(lines):
            if line == " " * indent + header:
                out = []
                for follow in lines[i + 1:]:
                    if follow.strip() and len(follow) - len(follow.lstrip()) <= indent:
                        break
                    out.append(follow)
                return out
        return []

    # A workflow that runs on every pull request but needs no entry in required.json, and why. Empty today.
    NOT_REQUIRED: dict[str, str] = {}

    def test_every_required_job_exists_in_a_workflow_that_runs_on_every_pull_request(self) -> None:
        facts = {f["name"]: f for f in self.workflow_facts().values()}
        for need in gate.load_required():
            self.assertIn(need.workflow, facts, f"no workflow is named {need.workflow!r}")
            workflow = facts[need.workflow]
            self.assertTrue(workflow["unfiltered"], f"{need.workflow} does not run on every pull request")
            self.assertIn(need.job, workflow["jobs"], f"{need.workflow} has no job named {need.job!r}")
            condition = workflow["jobs"][need.job]
            self.assertIn(condition, (None, "${{ always() }}", "github.event_name == 'pull_request'"), f"{need.workflow}: {need.job} may be skipped on a pull request: {condition}")

    def test_every_workflow_that_runs_on_every_pull_request_is_required_or_excused(self) -> None:
        named = {need.workflow for need in gate.load_required()}
        for filename, workflow in self.workflow_facts().items():
            if workflow["unfiltered"]:
                self.assertTrue(
                    workflow["name"] in named or workflow["name"] in self.NOT_REQUIRED,
                    f"{filename} ({workflow['name']}) runs on every pull request: add its job to tools/always-gate/required.json",
                )
        facts = {f["name"]: f for f in self.workflow_facts().values()}
        self.assertTrue(facts["Sign-off"]["unfiltered"])
        self.assertTrue(facts["Kernel"]["unfiltered"])
        self.assertFalse(facts["Construct server"]["unfiltered"])  # a paths filter
        self.assertFalse(facts["Cache prune"]["unfiltered"])  # only when a pull request closes


if __name__ == "__main__":
    unittest.main()
