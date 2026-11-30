"""Tests of the always-run gate. Run: python3 tools/always-gate/tests/test_gate.py   (Python 3.11 or newer; no network)

Every case is a list of what GitHub shows for one commit, judged by gate.py's own functions, with a fake
clock and a fake `gh`, so a wait of hours takes no time. The gate's own workflow is workflow 1 in every
case; its own run and check run must never count.
"""
from __future__ import annotations

import json
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import gate  # noqa: E402
from gate import Check, GateError, Own, Run, Snapshot, Status  # noqa: E402

GATE_WORKFLOW = 1  # the gate's own workflow id
GATE_JOB = "All checks pass"
OWN = Own(run_id=100, workflow_id=GATE_WORKFLOW, suite_id=1000, job=GATE_JOB)  # run(100, ...) has suite 1000


def run(id: int, name: str, workflow: int, status: str = "completed", conclusion: str | None = "success", created: str | None = None, attempt: int = 1) -> Run:
    """A workflow run. Unless `created` says otherwise it was created in the order of its id."""
    return Run(id, name, workflow, status, conclusion, suite_id=id * 10, created_at=created if created is not None else f"{id:08d}", attempt=attempt)


def check(id: int, name: str, run: Run | None, status: str = "completed", conclusion: str | None = "success") -> Check:
    return Check(id, name, status, conclusion if status == "completed" else None, run.suite_id if run else None)


def own() -> tuple[Run, Check]:
    r = run(100, "All checks", GATE_WORKFLOW, "in_progress", None)
    return r, check(1000, GATE_JOB, r, "in_progress")


class Clock:
    def __init__(self) -> None:
        self.t = 0.0

    def now(self) -> float:
        return self.t

    def sleep(self, seconds: float) -> None:
        self.t += seconds


def wait_over(snapshots: list[Snapshot | GateError], settle: float = 90, poll: float = 30, max_wait: float = 3600, stamps: list[float] | None = None):
    """Play the snapshots one per look (the last repeats); returns (code, log lines, looks, seconds).
    The commit statuses are read apart, as the gate reads them, from the snapshot of the latest look.
    `stamps`, if given, receives the clock time of every read of the checks."""
    clock = Clock()
    looks = []
    lines: list[str] = []

    def fetch() -> Snapshot:
        item = snapshots[min(len(looks), len(snapshots) - 1)]
        looks.append(item)
        if stamps is not None:
            stamps.append(clock.now())
        if isinstance(item, GateError):
            raise item
        return Snapshot(item.runs, item.checks, [])  # statuses are not part of a look

    def fetch_statuses() -> list[Status]:
        return list(snapshots[min(len(looks), len(snapshots)) - 1].statuses)

    code, _ = gate.wait(fetch, fetch_statuses, OWN, settle, poll, max_wait, clock.now, clock.sleep, lines.append)
    return code, lines, len(looks), clock.t


def snap(*parts) -> Snapshot:
    """A snapshot with the gate's own run and check run, plus the given runs, checks and statuses."""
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

    def test_own_check_and_older_own_runs_never_count(self) -> None:
        older = run(90, "All checks", GATE_WORKFLOW, "completed", "cancelled")
        v = self.judge(older, check(900, GATE_JOB, older, conclusion="cancelled"))
        self.assertTrue(v)
        self.assertEqual((v.passed, v.failed, v.pending), (0, [], []))

    def test_an_older_run_of_the_gate_workflow_is_set_aside_when_this_runs_other_job_passes(self) -> None:
        older = run(90, "All checks", GATE_WORKFLOW, "completed", "cancelled")
        mine = run(100, "All checks", GATE_WORKFLOW, "in_progress", None)
        v = gate.judge(
            Snapshot(
                [older, mine],
                [check(900, GATE_JOB, older, conclusion="cancelled"), check(901, "Another job", older, conclusion="cancelled"),
                 check(1000, GATE_JOB, mine, "in_progress"), check(1001, "Another job", mine)],
                [],
            ),
            OWN,
        )
        self.assertTrue(v, v)
        self.assertEqual(len(v.ignored), 1)

    def test_the_gates_own_check_is_never_counted_even_if_the_run_list_lags(self) -> None:
        # The run list has not caught up (no run for the gate's suite): the suite id still says it is the gate.
        v = gate.judge(Snapshot([], [check(1000, GATE_JOB, Run(100, "x", 1, "in_progress", None, 1000), "in_progress")], []), OWN)
        self.assertTrue(v)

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

    def test_an_earlier_gate_run_cancelled_before_it_had_a_job_is_replaced_by_the_current_run(self) -> None:
        # Concurrency cancelled the earlier run of the gate's workflow at once: it has no job. The current gate run
        # is newer than it, though `runs` leaves the current run out.
        earlier = run(90, "All checks", GATE_WORKFLOW, "completed", "cancelled")
        mine = run(100, "All checks", GATE_WORKFLOW, "in_progress", None)
        v = gate.judge(Snapshot([earlier, mine], [check(1000, GATE_JOB, mine, "in_progress")], []), OWN)
        self.assertTrue(v, (v.failed, v.pending))
        self.assertEqual(len(v.ignored), 1)

    def test_a_cancelled_run_with_no_job_and_no_newer_run_still_fails(self) -> None:
        older = run(900, "All checks", GATE_WORKFLOW, "completed", "cancelled", created="00000001")
        mine = run(100, "All checks", GATE_WORKFLOW, "in_progress", None, created="00000002")
        # `mine` is newer than `older` by creation time, so this is replaced...
        self.assertTrue(gate.judge(Snapshot([older, mine], [check(1000, GATE_JOB, mine, "in_progress")], []), OWN))
        # ...but a cancelled run NEWER than the current run, with nothing newer after it, is a failure.
        newer = run(901, "All checks", GATE_WORKFLOW, "completed", "cancelled", created="00000003")
        v = gate.judge(Snapshot([mine, newer], [check(1000, GATE_JOB, mine, "in_progress")], []), OWN)
        self.assertEqual(len(v.failed), 1)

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

    def test_the_gates_own_name_in_its_own_workflow_is_not_a_clash(self) -> None:
        older = run(90, "All checks", GATE_WORKFLOW, "completed", "success")
        self.assertTrue(self.judge(older, check(900, GATE_JOB, older)))

    def test_names_from_a_pull_request_cannot_start_a_command_or_break_a_line(self) -> None:
        evil = "x\n::add-mask::secret\r\n::set-output name=a::b 100% %0A `code` <b>"
        kernel = run(200, evil, 2)
        v = self.judge(kernel, check(2000, evil, kernel, conclusion="failure"), Status(evil, "failure"))
        lines = []
        for item in v.failed:
            lines.append(gate.annotation("error", item))
        text = gate.summary(v, 1)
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

    def test_a_log_line_with_a_name_in_it_is_one_line(self) -> None:
        evil = "x\n::stop-commands::abc"
        kernel = run(200, "Kernel", 2, "in_progress", None)
        lines: list[str] = []
        clock = Clock()
        code, _ = gate.wait(
            lambda: snap(kernel, check(2000, evil, kernel, "in_progress")),
            lambda: [],
            OWN, 90, 30, 60, clock.now, clock.sleep, lines.append,
        )
        self.assertEqual(code, 1)
        for line in lines:
            self.assertEqual(len(line.splitlines()), 1, line)
            self.assertFalse(line.startswith("::stop-commands"), line)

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


class Waiting(unittest.TestCase):
    def test_passes_after_the_quiet_time_when_all_passed(self) -> None:
        kernel = run(200, "Kernel", 2)
        code, lines, looks, seconds = wait_over([snap(kernel, check(2000, "Tests", kernel))])
        self.assertEqual(code, 0, lines)
        self.assertGreaterEqual(seconds, 90)  # it does not pass the first time it looks

    def test_does_not_pass_while_a_check_is_running(self) -> None:
        kernel_going = run(200, "Kernel", 2, "in_progress", None)
        kernel_done = run(200, "Kernel", 2)
        going = snap(kernel_going, check(2000, "Tests", kernel_going, "in_progress"))
        done = snap(kernel_done, check(2000, "Tests", kernel_done))
        code, lines, looks, seconds = wait_over([going] * 40 + [done], max_wait=10 * 3600)
        self.assertEqual(code, 0, lines)
        self.assertGreater(looks, 40, "it passed before the check finished")

    def test_never_passes_while_running_to_the_end_of_its_time(self) -> None:
        kernel = run(200, "Kernel", 2, "in_progress", None)
        code, lines, _, seconds = wait_over([snap(kernel, check(2000, "Tests", kernel, "in_progress"))], max_wait=600)
        self.assertEqual(code, 1)
        self.assertTrue(any("Not finished after 600" in l and "Kernel: Tests" in l for l in lines), lines)
        self.assertLess(seconds, 700)

    def test_fails_at_once_on_a_failure_even_with_others_running(self) -> None:
        kernel = run(200, "Kernel", 2, "in_progress", None)
        s = snap(kernel, check(2000, "Tests", kernel, "in_progress"), check(2001, "Lint", kernel, conclusion="failure"))
        code, lines, looks, seconds = wait_over([s])
        self.assertEqual(code, 1)
        self.assertEqual(looks, 1)
        self.assertEqual(seconds, 0)
        self.assertTrue(any("Lint" in l for l in lines))

    def test_a_workflow_that_registers_late_is_waited_for(self) -> None:
        # Only the gate at first; a workflow appears (running) after 40 s and finishes later.
        late_going = run(200, "Kernel", 2, "in_progress", None)
        late_done = run(200, "Kernel", 2)
        first = [snap()] * 2
        going = [snap(late_going, check(2000, "Tests", late_going, "in_progress"))] * 30
        done = [snap(late_done, check(2000, "Tests", late_done))]
        code, lines, looks, _ = wait_over(first + going + done, max_wait=10 * 3600)
        self.assertEqual(code, 0, lines)
        self.assertGreater(looks, 32, "it passed before the late workflow finished")

    def test_a_late_failure_inside_the_quiet_time_still_fails(self) -> None:
        late = run(200, "Kernel", 2)
        code, lines, looks, _ = wait_over([snap(), snap(), snap(late, check(2000, "Tests", late, conclusion="failure"))])
        self.assertEqual(code, 1, lines)

    def test_a_workflow_that_never_ran_is_not_waited_for(self) -> None:
        # Nothing lists the workflows that should run: with only these on the commit, it passes in the quiet time.
        sign_off = run(200, "Sign-off", 5)
        code, lines, looks, seconds = wait_over([snap(sign_off, check(2000, "Every commit is signed off", sign_off))])
        self.assertEqual(code, 0, lines)
        self.assertLessEqual(seconds, 130)

    def test_nothing_else_ran_is_a_failure(self) -> None:
        # A pull request that makes every other workflow vanish (or a conflicting one, which gets only the gate).
        code, lines, _, _ = wait_over([snap()])
        self.assertEqual(code, 1, lines)
        self.assertTrue(any("nothing to pass" in line for line in lines), lines)

    def test_a_new_check_inside_the_quiet_time_restarts_it(self) -> None:
        a = run(200, "Kernel", 2)
        b = run(201, "Site", 3)
        s1 = snap(a, check(2000, "Tests", a))
        s2 = snap(a, check(2000, "Tests", a), b, check(2010, "Build", b))
        code, lines, looks, seconds = wait_over([s1, s1, s2], settle=90, poll=30)
        self.assertEqual(code, 0, lines)
        # The new run showed at the third look (t=60), so it may pass no sooner than t=150.
        self.assertGreaterEqual(seconds, 150)

    def test_reading_errors_are_retried_then_fail(self) -> None:
        kernel = run(200, "Kernel", 2)
        good = snap(kernel, check(2000, "Tests", kernel))
        code, _, _, _ = wait_over([GateError("x")] * 3 + [good])
        self.assertEqual(code, 0)
        code, lines, looks, seconds = wait_over([GateError("x")])
        self.assertEqual(code, 1)
        self.assertEqual(looks, gate.MAX_READ_ERRORS)
        self.assertGreater(seconds, 25 * 60, "a spent rate limit must be ridden out, not met with ten quick tries")
        self.assertLess(seconds, 40 * 60)

    def test_a_long_wait_looks_less_often(self) -> None:
        self.assertEqual([gate.poll_after(t, 30) for t in (0, 119, 120, 599, 600, 3599, 3600, 20000)], [30, 30, 120, 120, 300, 300, 600, 600])

    def test_errors_do_not_add_up_across_good_looks(self) -> None:
        kernel = run(200, "Kernel", 2, "in_progress", None)
        going = snap(kernel, check(2000, "Tests", kernel, "in_progress"))
        seq = ([GateError("x")] * (gate.MAX_READ_ERRORS - 1) + [going]) * 3
        done = run(200, "Kernel", 2)
        code, _, _, _ = wait_over(seq + [snap(done, check(2000, "Tests", done))], max_wait=10 * 3600)
        self.assertEqual(code, 0)


    def test_the_request_budget_of_a_long_wait(self) -> None:
        # Six hours with a check still running, through the real reading code and a counting fake `gh`: every
        # look is two calls, the statuses are never read, and the hours after the first cost about 30 requests.
        clock = Clock()
        stamps: list[float] = []
        paths: list[str] = []

        def fake_gh(args: list[str]) -> str:
            paths.append(args[2])
            stamps.append(clock.now())
            if "actions/runs" in args[2]:
                return json.dumps({"id": 200, "name": "Kernel", "workflow_id": 2, "status": "in_progress", "conclusion": None, "check_suite_id": 2000, "created_at": "x", "run_attempt": 1}) + "\n"
            if "check-runs" in args[2]:
                return json.dumps({"id": 2000, "name": "Tests", "status": "in_progress", "conclusion": None, "suite": 2000}) + "\n"
            raise AssertionError("the statuses were read while a check was running: " + args[2])

        code, _ = gate.wait(
            lambda: gate.fetch_snapshot("o/r", "abc", fake_gh), lambda: gate.fetch_statuses("o/r", "abc", fake_gh), OWN, 90, 30, 6 * 3600, clock.now, clock.sleep, lambda line: None
        )
        self.assertEqual(code, 1)  # it gave up at the end of its time: it never passed
        self.assertEqual(len(paths) % 2, 0)
        per_hour = [sum(1 for t in stamps if h * 3600 <= t < (h + 1) * 3600) for h in range(6)]
        self.assertLessEqual(per_hour[0], 40, per_hour)  # 18 looks of 2 requests
        for hour in per_hour[1:]:
            self.assertLessEqual(hour, 13, per_hour)  # 6 looks of 2 requests
        self.assertLessEqual(sum(per_hour), 100, per_hour)

    def test_a_quick_pass_costs_few_requests(self) -> None:
        kernel = run(200, "Kernel", 2)
        done = snap(kernel, check(2000, "Tests", kernel))
        code, _, looks, _ = wait_over([done])
        self.assertEqual(code, 0)
        self.assertLessEqual(looks, 4)  # 4 looks of 2 calls and one read of the statuses: 9 requests

    def test_the_statuses_are_read_only_when_a_pass_is_near(self) -> None:
        kernel = run(200, "Kernel", 2, "in_progress", None)
        done = run(200, "Kernel", 2)
        read: list[int] = []
        clock = Clock()
        looks: list[int] = []
        shots = [snap(kernel, check(2000, "Tests", kernel, "in_progress"))] * 5 + [snap(done, check(2000, "Tests", done))]

        def fetch() -> Snapshot:
            looks.append(1)
            shot = shots[min(len(looks) - 1, len(shots) - 1)]
            return Snapshot(shot.runs, shot.checks, [])

        def fetch_statuses() -> list[Status]:
            read.append(len(looks))
            return []

        code, _ = gate.wait(fetch, fetch_statuses, OWN, 90, 30, 3600, clock.now, clock.sleep, lambda line: None)
        self.assertEqual(code, 0)
        self.assertTrue(read and min(read) > 5, "the statuses were read before the checks had finished")

    def test_a_pending_status_holds_the_pass_and_a_failed_one_fails_it(self) -> None:
        kernel = run(200, "Kernel", 2)
        base = [check(2000, "Tests", kernel)]
        pending = snap(kernel, *base, Status("ci/ext", "pending"))
        done = snap(kernel, *base, Status("ci/ext", "success"))
        code, lines, looks, _ = wait_over([pending] * 8 + [done])
        self.assertEqual(code, 0, lines)
        self.assertGreater(looks, 8, "it passed while a status was pending")
        code, lines, _, _ = wait_over([snap(kernel, *base, Status("ci/ext", "failure"))])
        self.assertEqual(code, 1)
        self.assertTrue(any("ci/ext" in l for l in lines))

    def test_the_wait_over_a_cancel_whose_replacement_is_skipped_passes(self) -> None:
        # The label case end to end: the older run's job is cancelled, the newer run's job is skipped.
        a = run(200, "Variants", 6, conclusion="cancelled")
        b = run(201, "Variants", 6, conclusion="skipped")
        code, lines, _, _ = wait_over([snap(a, b, check(2000, "Native", a, conclusion="cancelled"), check(2001, "Native", b, conclusion="skipped"))])
        self.assertEqual(code, 0, lines)


    def test_a_required_job_that_never_ran_fails_the_gate(self) -> None:
        # Everything that ran passed, but the pull request made the sign-off workflow vanish.
        kernel = run(200, "Kernel", 2)
        need = [gate.Required("Sign-off", "Every commit is signed off")]
        done = snap(kernel, check(2000, "Tests", kernel))
        clock = Clock()
        lines: list[str] = []
        code, _ = gate.wait(lambda: Snapshot(done.runs, done.checks, []), lambda: [], OWN, 90, 30, 3600, clock.now, clock.sleep, lines.append, required=need)
        self.assertEqual(code, 1, lines)
        self.assertTrue(any("required on every pull request" in line for line in lines), lines)
        # With it present and passing, the same snapshot passes.
        signoff = run(201, "Sign-off", 5)
        both = snap(kernel, check(2000, "Tests", kernel), signoff, check(2010, "Every commit is signed off", signoff))
        clock = Clock()
        code, _ = gate.wait(lambda: Snapshot(both.runs, both.checks, []), lambda: [], OWN, 90, 30, 3600, clock.now, clock.sleep, lines.append, required=need)
        self.assertEqual(code, 0)

    def test_a_required_job_that_registers_late_is_waited_for(self) -> None:
        kernel = run(200, "Kernel", 2)
        signoff = run(201, "Sign-off", 5)
        need = [gate.Required("Sign-off", "Every commit is signed off")]
        first = snap(kernel, check(2000, "Tests", kernel))
        later = snap(kernel, check(2000, "Tests", kernel), signoff, check(2010, "Every commit is signed off", signoff))
        shots = [first, first, later]
        looks: list[int] = []
        clock = Clock()

        def fetch() -> Snapshot:
            looks.append(1)
            shot = shots[min(len(looks) - 1, len(shots) - 1)]
            return Snapshot(shot.runs, shot.checks, [])

        code, _ = gate.wait(fetch, lambda: [], OWN, 90, 30, 3600, clock.now, clock.sleep, lambda line: None, required=need)
        self.assertEqual(code, 0)
        self.assertGreaterEqual(clock.t, 150)  # the new run reset the quiet time

    def test_a_run_waiting_for_approval_ends_as_not_finished_at_the_end_of_the_time(self) -> None:
        code, lines, _, _ = wait_over([snap(run(200, "Kernel", 2, conclusion="action_required"))], max_wait=600)
        self.assertEqual(code, 1)
        self.assertTrue(any("Not finished after 600" in line and "waiting for approval" in line for line in lines), lines)

    def test_a_run_waiting_for_approval_that_is_then_approved_passes(self) -> None:
        waiting = run(200, "Kernel", 2, conclusion="action_required")
        done = run(200, "Kernel", 2)
        code, lines, looks, _ = wait_over([snap(waiting)] * 5 + [snap(done, check(2000, "Tests", done))])
        self.assertEqual(code, 0, lines)
        self.assertGreater(looks, 5)


class Retrying(unittest.TestCase):
    def test_a_failed_read_is_retried_with_a_longer_wait_each_time(self) -> None:
        clock = Clock()
        calls = []

        def read() -> int:
            calls.append(clock.now())
            if len(calls) < 4:
                raise GateError("down")
            return 7

        self.assertEqual(gate.retrying(read, 30, clock.sleep, lambda line: None), 7)
        self.assertEqual(calls, [0, 30, 90, 210])

    def test_it_gives_up_after_the_same_number_of_failures_as_the_waiting_loop(self) -> None:
        clock = Clock()
        calls = []

        def read() -> int:
            calls.append(1)
            raise GateError("down")

        with self.assertRaises(GateError):
            gate.retrying(read, 30, clock.sleep, lambda line: None)
        self.assertEqual(len(calls), gate.MAX_READ_ERRORS)


class Reading(unittest.TestCase):
    def fake_gh(self, answers: dict[str, str]):
        calls: list[list[str]] = []

        def gh(args: list[str]) -> str:
            calls.append(args)
            for key, out in answers.items():
                if key in args[2]:
                    return out
            raise GateError("no such call " + args[2])

        gh.calls = calls  # type: ignore[attr-defined]
        return gh

    def test_reads_runs_and_checks_in_two_calls_and_statuses_apart(self) -> None:
        gh = self.fake_gh(
            {
                "actions/runs?head_sha=abc": json.dumps({"id": 5, "name": "Kernel", "workflow_id": 2, "status": "completed", "conclusion": "success", "check_suite_id": 50, "created_at": "2026-12-01T10:00:00Z", "run_attempt": 2}) + "\n",
                "check-runs": json.dumps({"id": 7, "name": "Tests", "status": "completed", "conclusion": "success", "suite": 50}) + "\n"
                + json.dumps({"id": 8, "name": "Other", "status": "queued", "conclusion": None, "suite": None}) + "\n",
                "/status": json.dumps({"context": "ci/x", "state": "success"}) + "\n",
            }
        )
        s = gate.fetch_snapshot("o/r", "abc", gh)
        self.assertEqual(s.runs, [Run(5, "Kernel", 2, "completed", "success", 50, "2026-12-01T10:00:00Z", 2)])
        self.assertEqual([c.id for c in s.checks], [7, 8])
        self.assertEqual(s.statuses, [])
        self.assertEqual(len(gh.calls), 2)
        self.assertEqual(gate.fetch_statuses("o/r", "abc", gh), [Status("ci/x", "success")])
        for call in gh.calls:  # every page
            self.assertIn("--paginate", call)
        # A job that was re-run is judged by its latest attempt, not by the attempt it replaced.
        self.assertTrue(any("filter=latest" in c[2] for c in gh.calls))

    def test_a_second_page_past_100_rows_is_read_and_counted(self) -> None:
        # `gh api --paginate` joins the pages; 250 check runs are three pages. All 250 must come back, and the
        # two pages after the first are counted as requests.
        rows = "".join(json.dumps({"id": i, "name": f"Job {i}", "status": "completed", "conclusion": "success", "suite": 50}) + "\n" for i in range(250))
        gh = self.fake_gh({"actions/runs": "", "check-runs": rows})
        before = gate.REQUESTS[0]
        s = gate.fetch_snapshot("o/r", "abc", gh)
        self.assertEqual(len(s.checks), 250)
        self.assertEqual(s.checks[-1].id, 249)
        self.assertEqual(gate.REQUESTS[0] - before, 2)
        self.assertIn("per_page=100", gh.calls[1][2])

    def test_an_answer_that_lacks_a_field_is_an_error_not_a_pass(self) -> None:
        gh = self.fake_gh({"actions/runs": json.dumps({"id": 5}) + "\n", "check-runs": "", "/status": ""})
        with self.assertRaises(GateError):
            gate.fetch_snapshot("o/r", "abc", gh)
        gh = self.fake_gh({"/status": json.dumps({"context": "x"}) + "\n"})
        with self.assertRaises(GateError):
            gate.fetch_statuses("o/r", "abc", gh)

    def test_an_answer_that_is_not_json_is_an_error(self) -> None:
        gh = self.fake_gh({"actions/runs": "not json\n", "check-runs": "", "/status": ""})
        with self.assertRaises(GateError):
            gate.fetch_snapshot("o/r", "abc", gh)

    def test_read_own(self) -> None:
        self.assertEqual(gate.read_own("o/r", "9", "All checks pass", lambda args: "[9,123,456]\n"), Own(9, 123, 456, "All checks pass"))
        for bad in ("null\n", "[1,2]\n", "[1,null,3]\n", "nonsense\n"):
            with self.assertRaises(GateError, msg=bad):
                gate.read_own("o/r", "9", "All checks pass", lambda args, bad=bad: bad)

    def test_a_failed_gh_call_is_an_error(self) -> None:
        with self.assertRaises(GateError):
            gate.run_gh(["definitely-not-a-gh-command-xyz"])


WORKFLOWS = Path(__file__).resolve().parents[3] / ".github" / "workflows"


class Workflow(unittest.TestCase):
    """The workflow files and the script must agree, and a pull request must not be able to change its own gate."""

    def text(self, name: str = "always-gate.yml") -> str:
        return (WORKFLOWS / name).read_text(encoding="utf-8")

    def code(self, name: str = "always-gate.yml") -> str:
        """The workflow without its comments and blank lines."""
        lines = [line.split(" #")[0].rstrip() for line in self.text(name).splitlines() if not line.strip().startswith("#")]
        return "\n".join(line for line in lines if line.strip())

    def test_the_job_name_is_the_one_the_script_is_told(self) -> None:
        text = self.text()
        self.assertIn(f"    name: {GATE_JOB}\n", text)
        self.assertIn(f'--job "{GATE_JOB}"', text)

    def test_it_runs_on_pull_requests_into_main_and_skips_the_merge_queue(self) -> None:
        code = self.code()
        self.assertIn("branches: [main]", code)
        self.assertIn("merge_group:", code)
        self.assertIn("if: github.event_name == 'pull_request_target'", code)

    def test_it_runs_from_the_base_branch_only(self) -> None:
        # `pull_request_target` runs the workflow file, and checks out by default, from the base branch. The
        # trigger must be that one (a plain `pull_request` would run the pull request's own copy of this file),
        # and the checkout must not name a ref, so it can never fetch the pull request's code.
        code = self.code()
        self.assertIn("on:\n  pull_request_target:", code)
        self.assertNotIn("\n  pull_request:", code)
        self.assertNotIn("workflow_run", code)
        checkout = code[code.index("actions/checkout"):code.index("- name:")]
        self.assertIn("persist-credentials: false", checkout)  # the slice must be the checkout step, not empty
        self.assertIn("sparse-checkout: tools/always-gate", checkout)
        self.assertNotIn("ref:", checkout)
        self.assertNotIn("pull_request.head", checkout)
        # The only thing taken from the pull request's head is its commit's name, put in an environment variable.
        taken = [line.strip() for line in code.splitlines() if "pull_request.head" in line]
        self.assertEqual(taken, ["HEAD_SHA: ${{ github.event.pull_request.head.sha }}"])

    def test_the_token_is_read_only_and_no_secret_is_used(self) -> None:
        code = self.code()
        self.assertNotIn(": write", code)
        self.assertNotIn("secrets.", code)
        self.assertNotIn("write-all", code)
        self.assertNotIn("persist-credentials: true", code)

    def test_the_tests_run_in_their_own_workflow_on_the_pull_request_code(self) -> None:
        code = self.code("always-gate-tests.yml")
        self.assertIn("\n  pull_request:\n", "\n" + code)
        self.assertNotIn("pull_request_target", code)
        self.assertNotIn(": write", code)
        self.assertNotIn("secrets.", code)
        self.assertIn("tools/always-gate/tests/test_gate.py", code)
        # ...and the gate's own workflow does not run them (it runs no code of the pull request).
        self.assertNotIn("test_gate.py", self.code())


    # ---- what a revert of the workflow files must break

    GATE_PERMISSIONS = "permissions:\n  contents: read\n  actions: read\n  checks: read\n  statuses: read\n"

    def test_the_permissions_block_is_exactly_the_read_only_one(self) -> None:
        # Without a permissions block the token gets the repository's default, which may be a write token.
        self.assertIn(self.GATE_PERMISSIONS, self.code() + "\n")
        self.assertIn("permissions:\n  contents: read\n", self.code("always-gate-tests.yml") + "\n")
        for name in ("always-gate.yml", "always-gate-tests.yml"):
            self.assertEqual(self.code(name).count("permissions:"), 1, name)  # top level only, none loosened in a job

    def test_the_numbers_the_gate_depends_on(self) -> None:
        code = self.code()
        self.assertIn("--settle 90", code)
        self.assertIn("--poll 30", code)
        self.assertIn("--max-wait 20400", code)
        self.assertIn("timeout-minutes: 355", code)
        # The gate's own end (340 minutes) comes before the job's limit (355), so it says why it stopped.
        self.assertLess(20400 / 60, 355)
        self.assertIn("group: all-checks-${{ github.event.pull_request.number || github.ref }}", code)
        self.assertIn("cancel-in-progress: true", code)
        tests = self.code("always-gate-tests.yml")
        self.assertIn("timeout-minutes: 15", tests)
        self.assertIn("cancel-in-progress: true", tests)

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
        # An expression in a run: step is pasted into the script before the shell sees it: a pull request's
        # title, branch name or body could then run commands. Values go in `env:` and are read as variables.
        for name in ("always-gate.yml", "always-gate-tests.yml"):
            steps = self.run_steps(name)
            self.assertTrue(steps, f"no run step found in {name}: the reader is broken")
            for step in steps:
                self.assertNotIn("${{", step, name)
                self.assertNotIn("github.event", step, name)
                self.assertNotIn("github.head_ref", step, name)
        # The reader finds a known bad step.
        sample = "jobs:\n  x:\n    steps:\n      - run: echo ${{ github.event.pull_request.title }}\n"
        self.assertIn("${{", self.run_steps_in(sample)[0])

    def test_the_gate_workflow_does_not_name_the_required_file(self) -> None:
        # The required list is the one in the checkout (the base branch's); no option may point it elsewhere.
        self.assertNotIn("--required", self.code())

    # ---- the required list against the workflow files

    def workflow_facts(self) -> dict[str, dict]:
        """For each workflow file: its name, whether it runs on every pull request, and its jobs' names and `if`s."""
        facts = {}
        for path in sorted(WORKFLOWS.glob("*.yml")):
            lines = [line.split(" #")[0].rstrip() for line in path.read_text(encoding="utf-8").splitlines() if not line.strip().startswith("#")]
            name = next(m.group(1).strip().strip("\"'") for m in (re.match(r"^name:\s*(.*)$", line) for line in lines) if m)
            on = self.block(lines, "on:", 0)
            pr = self.block(on, "pull_request:", 2) if any(line == "  pull_request:" for line in on) else None
            unfiltered = False
            if pr is not None:
                text = "\n".join(pr)
                types = re.search(r"types:\s*\[(.*?)\]", text)
                branches = re.search(r"branches:\s*\[(.*?)\]", text)
                unfiltered = (
                    "paths" not in text
                    and (types is None or "opened" in types.group(1))
                    and (branches is None or "main" in branches.group(1))
                )
            jobs = {}
            job_lines = self.block(lines, "jobs:", 0)
            ids = [i for i, line in enumerate(job_lines) if re.match(r"^  [A-Za-z0-9_-]+:\s*$", line)]
            for n, i in enumerate(ids):
                body = job_lines[i + 1: ids[n + 1] if n + 1 < len(ids) else len(job_lines)]
                job_name = next((m.group(1).strip().strip("\"'") for m in (re.match(r"^    name:\s*(.*)$", line) for line in body) if m), None)
                job_if = next((m.group(1).strip() for m in (re.match(r"^    if:\s*(.*)$", line) for line in body) if m), None)
                jobs[job_name or job_lines[i].strip().rstrip(":")] = job_if
            facts[path.name] = {"name": name, "unfiltered": unfiltered, "jobs": jobs}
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
        # A new workflow that runs on every pull request must be added to required.json (or excused here, with a reason),
        # or a pull request could make it vanish and the gate would not notice.
        named = {need.workflow for need in gate.load_required()}
        for filename, workflow in self.workflow_facts().items():
            if workflow["unfiltered"]:
                self.assertTrue(
                    workflow["name"] in named or workflow["name"] in self.NOT_REQUIRED,
                    f"{filename} ({workflow['name']}) runs on every pull request: add its job to tools/always-gate/required.json",
                )
        # The reader does see the always-running ones, and not the filtered ones.
        facts = {f["name"]: f for f in self.workflow_facts().values()}
        self.assertTrue(facts["Sign-off"]["unfiltered"])
        self.assertTrue(facts["Kernel"]["unfiltered"])
        self.assertFalse(facts["Construct server"]["unfiltered"])  # a paths filter
        self.assertFalse(facts["Cache prune"]["unfiltered"])  # only when a pull request closes


class MainEndToEnd(unittest.TestCase):
    """main() with a fake `gh` program first on the path: the real subprocess calls, arguments and output."""

    def setUp(self) -> None:
        import os
        import tempfile

        if os.name == "nt":
            self.skipTest("the fake gh is a shell script")
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        bin_dir = Path(self.tmp.name) / "bin"
        bin_dir.mkdir()
        fake = bin_dir / "gh"
        fake.write_text(f'#!/bin/sh\nexec "{sys.executable}" "{Path(__file__).resolve().parent / "fake_gh.py"}" "$@"\n', encoding="utf-8")
        fake.chmod(0o755)
        self.old_path = os.environ.get("PATH", "")
        os.environ["PATH"] = f"{bin_dir}{os.pathsep}{self.old_path}"
        self.addCleanup(lambda: os.environ.__setitem__("PATH", self.old_path))
        self.scenario = Path(self.tmp.name) / "scenario.json"
        self.required = Path(self.tmp.name) / "required.json"
        self.required.write_text(json.dumps([{"workflow": "Kernel", "job": "Tests"}]), encoding="utf-8")
        os.environ["FAKE_GH_SCENARIO"] = str(self.scenario)
        os.environ["FAKE_GH_STATE"] = str(Path(self.tmp.name) / "state")
        self.addCleanup(lambda: [os.environ.pop(k, None) for k in ("FAKE_GH_SCENARIO", "FAKE_GH_STATE")])

    def go(self, scenario: dict, *extra: str) -> tuple[int, str]:
        import contextlib
        import io

        self.scenario.write_text(json.dumps(scenario), encoding="utf-8")
        out = io.StringIO()
        summary_file = Path(self.tmp.name) / "summary.md"
        with contextlib.redirect_stdout(out):
            code = gate.main(["--repo", "o/r", "--sha", "abc", "--run-id", "100", "--job", GATE_JOB, "--settle", "0", "--poll", "0.001", "--summary", str(summary_file), *(extra or ("--required", str(self.required)))])
        return code, out.getvalue() + (summary_file.read_text(encoding="utf-8") if summary_file.exists() else "")

    def scenario_of(self, checks: list[dict], **more) -> dict:
        return {
            "own": [100, 1, 1000],
            "runs": [{"id": 200, "name": "Kernel", "workflow_id": 2, "status": "completed", "conclusion": "success", "check_suite_id": 2000, "created_at": "2026-12-01T10:00:00Z", "run_attempt": 1}],
            "checks": checks,
            "statuses": [],
            **more,
        }

    @staticmethod
    def job(id: int, name: str, status: str = "completed", conclusion: str | None = "success") -> dict:
        return {"id": id, "name": name, "status": status, "conclusion": conclusion, "suite": 2000}

    def test_all_passed(self) -> None:
        code, text = self.go(self.scenario_of([self.job(1, "Tests"), self.job(2, "Lint")]))
        self.assertEqual(code, 0, text)
        self.assertIn("Every other check that ran has passed (2)", text)
        self.assertIn("Requests to GitHub:", text)
        self.assertIn("Result: passed", text)

    def test_a_failed_check_fails(self) -> None:
        code, text = self.go(self.scenario_of([self.job(1, "Tests"), self.job(2, "Lint", conclusion="failure")]))
        self.assertEqual(code, 1, text)
        self.assertIn("Kernel: Lint (failure)", text)

    def test_a_failed_status_fails(self) -> None:
        code, text = self.go(self.scenario_of([self.job(1, "Tests")], statuses=[{"context": "ci/ext", "state": "error"}]))
        self.assertEqual(code, 1, text)
        self.assertIn("ci/ext", text)

    def test_more_than_a_page_of_checks(self) -> None:
        code, text = self.go(self.scenario_of([self.job(0, "Tests")] + [self.job(i, f"Job {i}") for i in range(1, 251)]))
        self.assertEqual(code, 0, text)
        self.assertIn("(251)", text)

    def test_a_failed_first_read_of_its_own_run_is_retried(self) -> None:
        code, text = self.go(self.scenario_of([self.job(1, "Tests")], fail_first=2))
        self.assertEqual(code, 0, text)
        self.assertEqual(text.count("::warning::"), 2)

    def test_its_own_run_that_cannot_be_read_fails(self) -> None:
        code, text = self.go(self.scenario_of([self.job(1, "Tests")], fail_first=1000))
        self.assertEqual(code, 1, text)
        self.assertIn("could not be read", text)

    def test_a_required_job_that_is_missing_fails(self) -> None:
        code, text = self.go(self.scenario_of([self.job(1, "Lint")]))
        self.assertEqual(code, 1, text)
        self.assertIn("Kernel: Tests (required on every pull request", text)

    def test_nothing_else_ran_fails(self) -> None:
        code, text = self.go(self.scenario_of([]))
        self.assertEqual(code, 1, text)

    def test_an_unreadable_or_empty_required_list_fails(self) -> None:
        self.required.write_text("[]", encoding="utf-8")
        code, text = self.go(self.scenario_of([self.job(1, "Tests")]))
        self.assertEqual(code, 1, text)
        self.assertIn("required list", text)
        self.required.write_text("not json", encoding="utf-8")
        code, text = self.go(self.scenario_of([self.job(1, "Tests")]))
        self.assertEqual(code, 1, text)

    def test_a_workflow_name_with_a_newline_cannot_start_a_command(self) -> None:
        scenario = self.scenario_of([self.job(1, "Tests"), self.job(2, "bad\n::add-mask::x", conclusion="failure")])
        code, text = self.go(scenario)
        self.assertEqual(code, 1)
        for line in text.splitlines():
            self.assertFalse(line.startswith("::add-mask"), line)

    def test_the_repositorys_own_required_list_is_valid(self) -> None:
        required = gate.load_required()
        self.assertGreaterEqual(len(required), 5)
        self.assertEqual(len(set(required)), len(required))


class Summary(unittest.TestCase):
    def test_lists_failed_and_pending(self) -> None:
        v = gate.Verdict(failed=["Kernel: Tests (failure)"], pending=["Site: build"], ignored=[], passed=3)
        text = gate.summary(v, 1)
        self.assertIn("failed", text)
        self.assertIn("Kernel: Tests (failure)", text)
        self.assertIn("Site: build", text)
        self.assertIn("could not be read", gate.summary(None, 1))


if __name__ == "__main__":
    unittest.main()
