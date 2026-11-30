"""Tests of the always-run gate. Run: python3 tools/always-gate/tests/test_gate.py   (Python 3.11 or newer; no network)

Every case is a list of what GitHub shows for one commit, judged by gate.py's own functions, with a fake
clock and a fake `gh`, so a wait of hours takes no time. The gate's own workflow is workflow 1 in every
case; its own run and check run must never count.
"""
from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import gate  # noqa: E402
from gate import Check, GateError, Own, Run, Snapshot, Status  # noqa: E402

GATE_WORKFLOW = 1  # the gate's own workflow id
GATE_JOB = "All checks pass"
OWN = Own(run_id=100, workflow_id=GATE_WORKFLOW, suite_id=1000, job=GATE_JOB)  # run(100, ...) has suite 1000


def run(id: int, name: str, workflow: int, status: str = "completed", conclusion: str | None = "success") -> Run:
    return Run(id, name, workflow, status, conclusion, suite_id=id * 10)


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


def wait_over(snapshots: list[Snapshot | GateError], settle: float = 90, poll: float = 30, max_wait: float = 3600):
    """Play the snapshots one per look (the last repeats); returns (code, log lines, looks, seconds)."""
    clock = Clock()
    looks = []
    lines: list[str] = []

    def fetch() -> Snapshot:
        item = snapshots[min(len(looks), len(snapshots) - 1)]
        looks.append(item)
        if isinstance(item, GateError):
            raise item
        return item

    code, _ = gate.wait(fetch, OWN, settle, poll, max_wait, clock.now, clock.sleep, lines.append)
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

    def test_the_gates_own_tests_are_judged_like_any_other_check(self) -> None:
        # The gate's workflow also holds the job that tests the gate: it is not the gate, so it counts.
        mine = run(100, "All checks", GATE_WORKFLOW, "in_progress", None)
        failing = self.judge(check(1001, "The gate's own tests", mine, conclusion="failure"))
        self.assertEqual(failing.failed, ["All checks: The gate's own tests (failure)"])
        running = self.judge(check(1001, "The gate's own tests", mine, "in_progress"))
        self.assertTrue(running.pending)
        self.assertTrue(self.judge(check(1001, "The gate's own tests", mine)))

    def test_an_older_run_of_the_gate_workflow_is_set_aside_when_this_runs_tests_pass(self) -> None:
        older = run(90, "All checks", GATE_WORKFLOW, "completed", "cancelled")
        mine = run(100, "All checks", GATE_WORKFLOW, "in_progress", None)
        v = gate.judge(
            Snapshot(
                [older, mine],
                [check(900, GATE_JOB, older, conclusion="cancelled"), check(901, "The gate's own tests", older, conclusion="cancelled"),
                 check(1000, GATE_JOB, mine, "in_progress"), check(1001, "The gate's own tests", mine)],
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
        for conclusion in ("startup_failure", "failure", "action_required", "timed_out"):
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
        code, lines, looks, seconds = wait_over([going] * 40 + [done])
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
        code, lines, looks, _ = wait_over(first + going + done)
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

    def test_nothing_else_ran(self) -> None:
        code, lines, _, _ = wait_over([snap()])
        self.assertEqual(code, 0)
        self.assertTrue(any("No other check ran" in l for l in lines))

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
        self.assertEqual([gate.poll_after(t, 30) for t in (0, 299, 300, 1199, 1200, 20000)], [30, 30, 60, 60, 120, 120])

    def test_errors_do_not_add_up_across_good_looks(self) -> None:
        kernel = run(200, "Kernel", 2, "in_progress", None)
        going = snap(kernel, check(2000, "Tests", kernel, "in_progress"))
        seq = ([GateError("x")] * (gate.MAX_READ_ERRORS - 1) + [going]) * 3
        done = run(200, "Kernel", 2)
        code, _, _, _ = wait_over(seq + [snap(done, check(2000, "Tests", done))], max_wait=10 * 3600)
        self.assertEqual(code, 0)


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

    def test_reads_runs_checks_and_statuses(self) -> None:
        gh = self.fake_gh(
            {
                "actions/runs?head_sha=abc": json.dumps({"id": 5, "name": "Kernel", "workflow_id": 2, "status": "completed", "conclusion": "success", "check_suite_id": 50}) + "\n",
                "check-runs": json.dumps({"id": 7, "name": "Tests", "status": "completed", "conclusion": "success", "suite": 50}) + "\n"
                + json.dumps({"id": 8, "name": "Other", "status": "queued", "conclusion": None, "suite": None}) + "\n",
                "/status": json.dumps({"context": "ci/x", "state": "success"}) + "\n",
            }
        )
        s = gate.fetch_snapshot("o/r", "abc", gh)
        self.assertEqual(s.runs, [Run(5, "Kernel", 2, "completed", "success", 50)])
        self.assertEqual([c.id for c in s.checks], [7, 8])
        self.assertEqual(s.statuses, [Status("ci/x", "success")])
        for call in gh.calls:  # every page
            self.assertIn("--paginate", call)
        # A job that was re-run is judged by its latest attempt, not by the attempt it replaced.
        self.assertTrue(any("filter=latest" in c[2] for c in gh.calls))

    def test_an_answer_that_lacks_a_field_is_an_error_not_a_pass(self) -> None:
        gh = self.fake_gh({"actions/runs": json.dumps({"id": 5}) + "\n", "check-runs": "", "/status": ""})
        with self.assertRaises(GateError):
            gate.fetch_snapshot("o/r", "abc", gh)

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


class Workflow(unittest.TestCase):
    """The workflow file and the script must agree on the gate's own job name, or the gate waits for itself."""

    def test_the_job_name_is_the_one_the_script_is_told(self) -> None:
        text = (Path(__file__).resolve().parents[3] / ".github" / "workflows" / "always-gate.yml").read_text(encoding="utf-8")
        self.assertIn(f"    name: {GATE_JOB}\n", text)
        self.assertIn(f'--job "{GATE_JOB}"', text)

    def test_it_runs_on_pull_requests_into_main_and_skips_the_merge_queue(self) -> None:
        text = (Path(__file__).resolve().parents[3] / ".github" / "workflows" / "always-gate.yml").read_text(encoding="utf-8")
        self.assertIn("branches: [main]", text)
        self.assertIn("merge_group:", text)
        self.assertIn("if: github.event_name == 'pull_request'", text)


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
