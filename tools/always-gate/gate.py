"""The always-run gate: passes when every other check that ran on this commit has passed.

Usage (the workflow runs it; the values come from the event as environment variables, never from a command
line built out of text):
  python3 -I tools/always-gate/gate.py --repo <owner/name> --sha <commit> --run-id <this run's id>
          --job <this job's name> [--settle 90] [--poll 30] [--max-wait 20400] [--summary <file>]
          [--required <file>]
Exit 0: every other check on the commit finished and none failed, every required check (below) ran and
        passed, and no new check has appeared for `--settle` seconds.
Exit 1: a check failed, a required check is missing, no other check ran at all, or the checks did not finish
        within `--max-wait` seconds, or GitHub could not be read (a failure to read is a failure, never a pass).

What it reads (GitHub's own interfaces through the command line `gh`, which the runner has): the commit's
workflow runs, its check runs and its commit statuses. A check run is the latest attempt of each job
(`filter=latest`), so a job that was re-run is judged by its re-run; the runs of other workflow runs of the
same job (a cancelled duplicate) are all listed. It judges whatever ran on this commit, so a workflow that a
path filter or a label kept away is simply not waited for, and a workflow added later is covered with no
edit here. What a pull request can make vanish is guarded by the required list below.

The required list (required.json beside this file, read from the copy the workflow checks out, which is the
base branch's): the workflows that run on EVERY pull request into the base branch, with the job of each that
always has a verdict. A pull request can make other workflows skip or vanish (an `if` that is false, a path
filter, a removed trigger), and a conflicting pull request gets no workflow but this one, so each must have a
check run on the commit, and its newest run must have ended success (skipped does not count). A test reads the
workflow files and fails when a workflow that runs on every pull request is in neither the list nor the
test's short list of reasons, so a new always-running workflow cannot be forgotten. Zero checks at all is a
failure too.

What it waits for, and what it does not:
- Any workflow run, check run or status of the commit that has not finished. A workflow run with no jobs yet
  counts too (its jobs are not registered, but the run is). A run that is waiting for approval and has no
  jobs (action_required) is waited for, up to `--max-wait`, not failed at once.
- A workflow GitHub has not started yet cannot be seen, so the gate also waits until nothing new has
  appeared for `--settle` seconds (every workflow of one event is started within moments of each other).
  A workflow GitHub starts more than that late is missed unless it is a required one.
- Its own job (named by --job, in every run of its workflow on the commit) and its own workflow run are never
  counted: a gate waiting for itself would never end. Any other job of its workflow is counted like any other.
  A check with the gate's own name from ANY OTHER workflow (or from no workflow) fails the gate: it may be
  taken for the gate's own result.

What counts as a failure is what the landing script that merges a green pull request counts (keep the two alike):
- A check run that ended failure, cancelled, timed_out, action_required or startup_failure; a commit status
  that is error or failure. Skipped, neutral and success pass.
- Two exceptions, each only when a NEWER run of the same job (same workflow, same job name) replaces it:
  a cancelled run is not a failure when a newer run of that job passed or was skipped (a push and a pull
  request edit at once start two runs, and the older is cancelled; a run that a label starts may skip every
  job); a failure of the workflow "Test guard" is not a failure when a newer run of that job passed (the
  guard reads the pull request body, so the run after the body was edited can pass on the same commit): a
  newer skipped or neutral run does not replace a guard failure. While a newer run of that job is still
  going, or a newer run of the same workflow is still going that has not registered that job yet (a matrix
  leg is named only after an upstream job), the job counts as running, not failed. The landing script lets
  ANY run of the job decide; this gate requires the replacing run to be newer, so an old pass cannot hide a
  newer cancel or a newer guard failure. "Newer" is the workflow run's creation time, then its attempt, then
  the check's id: a re-run of an old run gets higher ids but is not newer.
- A workflow run that finished badly with no jobs at all (a workflow file GitHub could not start) is a
  failure; a cancelled run with no jobs is not one when a newer run of the same workflow exists, this
  gate's own current run included (an earlier gate run cancelled before it had a job).

Names that come from a pull request (workflow, job and status names) are printed on one line, with control
characters turned into spaces, `%` escaped in annotations and backticks taken out of the summary's code spans,
so a name cannot start a workflow command or break the summary.

Requests: the workflow's token may make 1000 requests an hour for the whole repository, shared by every pull
request waiting at once. A look is two calls (the workflow runs and the check runs; the commit statuses are
read only when everything else is done, to decide). Looks are 30 s apart for two minutes, then 2 minutes, from
10 minutes 5 minutes, from an hour 10 minutes: about 36 requests in the first hour and 12 an hour after. A check
that finishes is seen at most that late. The count is printed at the end ("Requests to GitHub").

It does not know the repository's rules and changes no setting; making the gate required is the owner's
setting. A check that is re-run after the gate finished does not start the gate again: re-run the gate after
it. In GitHub's merge queue the workflow skips the job (the pull request was judged when it was pushed), as
the test guard's workflow does.

Depends on: Python 3.11 or newer (the standard library only) and `gh` with a token that may read actions,
checks and statuses (the job's own token). Tests: tools/always-gate/tests/test_gate.py.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, TypeVar

T = TypeVar("T")

# Conclusions that are failures (the landing script's set, in the lower case GitHub's REST interface uses).
BAD = {"failure", "cancelled", "timed_out", "action_required", "startup_failure", "error"}
# Commit statuses that are failures. "pending" and "expected" are not finished.
BAD_STATES = {"error", "failure"}
# Workflows whose failed job is replaced by a newer pass of the same job (see the header).
REPLACED_BY_NEWER_PASS = {"Test guard"}
# Failed reads of GitHub in a row before the gate gives up. After a failed read the wait doubles (to at most
# MAX_BACKOFF seconds), so ten failures cover about half an hour, which rides out a spent rate limit.
# Every read goes through the same retry, including the first one (this run's own ids).
MAX_READ_ERRORS = 10
MAX_BACKOFF = 300
REQUIRED_FILE = Path(__file__).resolve().with_name("required.json")

CONTROL = re.compile(r"[\x00-\x1f\x7f\x85  ]")


def one_line(text: object) -> str:
    """A name from outside, on one line: every control character (a newline above all) becomes a space."""
    return CONTROL.sub(" ", str(text))


def annotation(kind: str, message: str) -> str:
    """A workflow command line (::error:: and the like) whose message cannot end the line or start another command."""
    return f"::{kind}::{one_line(message).replace('%', '%25')}"


def code_span(text: object) -> str:
    return "`" + one_line(text).replace("`", "'") + "`"


class GateError(Exception):
    """GitHub could not be read, or answered in a shape this script does not know."""


@dataclass(frozen=True)
class Run:
    id: int
    name: str
    workflow_id: int
    status: str
    conclusion: str | None
    suite_id: int
    created_at: str = ""  # when the run was created (ISO 8601, UTC: text order is time order); a re-run keeps it
    attempt: int = 1


@dataclass(frozen=True)
class Check:
    id: int
    name: str
    status: str
    conclusion: str | None
    suite_id: int | None


@dataclass(frozen=True)
class Status:
    context: str
    state: str


@dataclass(frozen=True)
class Own:
    """The gate itself: the workflow run it is in, that run's workflow and check suite, and its job's name."""
    run_id: int
    workflow_id: int
    suite_id: int
    job: str


@dataclass(frozen=True)
class Required:
    """A job that must have run, and ended success, on every pull request."""
    workflow: str
    job: str


@dataclass
class Snapshot:
    runs: list[Run] = field(default_factory=list)
    checks: list[Check] = field(default_factory=list)
    statuses: list[Status] = field(default_factory=list)


@dataclass
class Verdict:
    failed: list[str] = field(default_factory=list)
    pending: list[str] = field(default_factory=list)
    ignored: list[str] = field(default_factory=list)
    passed: int = 0

    def __bool__(self) -> bool:
        return not self.failed and not self.pending


def load_required(path: Path | str = REQUIRED_FILE) -> list[Required]:
    """The required list. A missing, unreadable or empty list is an error: a gate with nothing required
    would pass a pull request on which every other workflow vanished."""
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        required = [Required(item["workflow"], item["job"]) for item in data]
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise GateError(f"the required list could not be read: {one_line(error)}") from error
    if not required or any(not isinstance(r.workflow, str) or not isinstance(r.job, str) or not r.workflow or not r.job for r in required):
        raise GateError("the required list is empty or has an entry without a workflow or a job")
    return required


# ---------------------------------------------------------------- reading GitHub

JQ_RUNS = ".workflow_runs[] | {id, name, workflow_id, status, conclusion, check_suite_id, created_at, run_attempt} | @json"
JQ_CHECKS = ".check_runs[] | {id, name, status, conclusion, suite: .check_suite.id} | @json"
JQ_STATUSES = ".statuses[] | {context, state} | @json"

# Requests made to GitHub by this process (a call that pages counts one request for each page of 100 rows).
REQUESTS = [0]


def run_gh(args: list[str]) -> str:
    """Run `gh` and return its output; a failed call is a GateError."""
    REQUESTS[0] += 1
    try:
        done = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8", timeout=180, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise GateError(f"gh could not run: {one_line(error)}") from error
    if done.returncode != 0:
        raise GateError(f"gh {' '.join(args[:2])} failed: {one_line(done.stderr.strip()[-300:])}")
    return done.stdout


def _rows(gh: Callable[[list[str]], str], path: str, jq: str) -> list[dict]:
    out = gh(["api", "--paginate", path, "--jq", jq])
    rows = []
    for line in out.splitlines():
        if line.strip():
            try:
                rows.append(json.loads(line))
            except json.JSONDecodeError as error:
                raise GateError(f"unreadable answer for {path}: {one_line(line[:80])!r}") from error
    REQUESTS[0] += max(0, (len(rows) - 1) // 100)  # the pages after the first
    return rows


def fetch_snapshot(repo: str, sha: str, gh: Callable[[list[str]], str] = run_gh) -> Snapshot:
    """Every workflow run and check run (the latest attempt of each job) of one commit: two calls.
    The commit statuses are left out (fetch_statuses): they are read only when a pass is near."""
    try:
        runs = [
            Run(r["id"], r["name"], r["workflow_id"], r["status"], r["conclusion"], r["check_suite_id"], r["created_at"], r["run_attempt"])
            for r in _rows(gh, f"repos/{repo}/actions/runs?head_sha={sha}&per_page=100", JQ_RUNS)
        ]
        checks = [
            Check(c["id"], c["name"], c["status"], c["conclusion"], c["suite"])
            for c in _rows(gh, f"repos/{repo}/commits/{sha}/check-runs?filter=latest&per_page=100", JQ_CHECKS)
        ]
    except (KeyError, TypeError) as error:
        raise GateError(f"an answer from GitHub lacks a field: {one_line(repr(error))}") from error
    return Snapshot(runs, checks, [])


def fetch_statuses(repo: str, sha: str, gh: Callable[[list[str]], str] = run_gh) -> list[Status]:
    """The commit's statuses (the latest of each context). The combined state is not used: it says
    "pending" for a commit with no status at all."""
    try:
        return [Status(s["context"], s["state"]) for s in _rows(gh, f"repos/{repo}/commits/{sha}/status?per_page=100", JQ_STATUSES)]
    except (KeyError, TypeError) as error:
        raise GateError(f"an answer from GitHub lacks a field: {one_line(repr(error))}") from error


def read_own(repo: str, run_id: str, job: str, gh: Callable[[list[str]], str] = run_gh) -> Own:
    out = gh(["api", f"repos/{repo}/actions/runs/{run_id}", "--jq", "[.id, .workflow_id, .check_suite_id] | @json"]).strip()
    try:
        rid, workflow, suite = json.loads(out)
        return Own(int(rid), int(workflow), int(suite), job)
    except (ValueError, TypeError) as error:
        raise GateError(f"this run could not be read: {one_line(out[:80])!r}") from error


def backoff(errors: int, poll: float) -> float:
    """The wait after the `errors`-th failed read in a row."""
    return min(poll * 2 ** (errors - 1), MAX_BACKOFF)


def retrying(
    read: Callable[[], T],
    poll: float,
    sleep: Callable[[float], None] = time.sleep,
    log: Callable[[str], None] = print,
) -> T:
    """Call `read`, retrying a failed read as the waiting loop does; GateError after MAX_READ_ERRORS in a row."""
    errors = 0
    while True:
        try:
            return read()
        except GateError as error:
            errors += 1
            log(annotation("warning", str(error)))
            if errors >= MAX_READ_ERRORS:
                raise GateError(f"GitHub could not be read {errors} times in a row") from error
            sleep(backoff(errors, poll))


# ---------------------------------------------------------------- the verdict

def _is_own(c: Check, own: Own, workflow_of_suite: dict[int, int]) -> bool:
    return c.name == own.job and (c.suite_id == own.suite_id or workflow_of_suite.get(c.suite_id) == own.workflow_id)


def _split(snap: Snapshot, own: Own) -> tuple[list[Run], list[Check]]:
    """The runs and check runs that are not the gate itself."""
    workflow_of_suite = {r.suite_id: r.workflow_id for r in snap.runs}
    runs = [r for r in snap.runs if r.id != own.run_id]
    checks = [c for c in snap.checks if not _is_own(c, own, workflow_of_suite)]
    return runs, checks


def _age(run: Run) -> tuple[str, int, int]:
    """Orders runs by when they were made: creation time, then attempt, then id (never the id first: a
    re-run of an old run has the highest ids)."""
    return (run.created_at, run.attempt, run.id)


def _when(c: Check, run_of: dict[int, Run]) -> tuple[str, int, int]:
    r = run_of.get(c.suite_id)  # type: ignore[arg-type]
    return (r.created_at, r.attempt, c.id) if r else ("", 0, c.id)


def judge(snap: Snapshot, own: Own) -> Verdict:
    """The verdict on one snapshot. A pure function: no clock, no network."""
    runs, checks = _split(snap, own)
    run_of = {r.suite_id: r for r in snap.runs}  # the gate's own run too: its other jobs have a workflow's name
    suites_with_checks = {c.suite_id for c in snap.checks}
    verdict = Verdict()

    def workflow(c: Check) -> str | None:
        return run_of[c.suite_id].name if c.suite_id in run_of else None

    def when(c: Check) -> tuple[str, int, int]:
        return _when(c, run_of)

    def same_job(a: Check, b: Check) -> bool:
        return workflow(a) == workflow(b) and a.name == b.name

    def label(c: Check) -> str:
        return one_line(f"{workflow(c)}: {c.name}" if workflow(c) else c.name)

    for c in checks:
        if c.name == own.job:
            # Not this gate (it was split off), yet it has the gate's name: it may be taken for the gate's result.
            verdict.failed.append(f"{label(c)} (a check of another workflow has the gate's own name)")
        elif c.status != "completed":
            verdict.pending.append(label(c))
        elif c.conclusion in BAD:
            guard_failure = workflow(c) in REPLACED_BY_NEWER_PASS and c.conclusion == "failure"
            if c.conclusion != "cancelled" and not guard_failure:
                verdict.failed.append(f"{label(c)} ({c.conclusion})")
                continue
            later = [o for o in checks if same_job(o, c) and when(o) > when(c)]
            # A cancel is replaced by a newer run that passed or was skipped; a guard failure only by a pass.
            replaces = (lambda o: o.conclusion == "success") if guard_failure else (lambda o: o.conclusion not in BAD)
            mine = run_of.get(c.suite_id)
            if any(o.status == "completed" and replaces(o) for o in later):
                verdict.ignored.append(f"{label(c)} ({c.conclusion}, replaced by a newer run)")
            elif any(o.status != "completed" for o in later):
                verdict.pending.append(f"{label(c)} (a newer run of it is going)")
            elif mine and any(r.workflow_id == mine.workflow_id and _age(r) > _age(mine) and r.status != "completed" for r in runs):
                verdict.pending.append(f"{label(c)} (a newer run of its workflow is going)")
            else:
                verdict.failed.append(f"{label(c)} ({c.conclusion})")
        else:
            verdict.passed += 1

    for r in runs:
        name = one_line(r.name)
        if r.status != "completed":
            verdict.pending.append(f"{name} (workflow run, {r.status})")
        elif r.suite_id not in suites_with_checks and r.conclusion == "action_required":
            verdict.pending.append(f"{name} (workflow run waiting for approval)")
        elif r.suite_id not in suites_with_checks and r.conclusion in BAD:
            # The newer run may be the gate's own current run, which `runs` leaves out: look at every run.
            if r.conclusion == "cancelled" and any(o.workflow_id == r.workflow_id and _age(o) > _age(r) for o in snap.runs):
                verdict.ignored.append(f"{name} (cancelled before any job, replaced by a newer run)")
            else:
                verdict.failed.append(f"{name} (workflow run with no jobs, {r.conclusion})")

    for s in snap.statuses:
        if s.state == "success":
            verdict.passed += 1
        elif s.state in BAD_STATES:
            verdict.failed.append(f"{one_line(s.context)} (status {s.state})")
        else:
            verdict.pending.append(f"{one_line(s.context)} (status {s.state})")
    return verdict


def check_required(snap: Snapshot, own: Own, required: list[Required]) -> list[str]:
    """The required jobs that did not run on this commit, or whose newest run did not end success."""
    _, checks = _split(snap, own)
    run_of = {r.suite_id: r for r in snap.runs}
    problems = []
    for need in required:
        ours = [c for c in checks if c.suite_id in run_of and run_of[c.suite_id].name == need.workflow and c.name == need.job]
        what = one_line(f"{need.workflow}: {need.job}")
        if not ours:
            problems.append(f"{what} (required on every pull request, but it did not run on this commit)")
            continue
        newest = max(ours, key=lambda c: _when(c, run_of))
        if newest.status == "completed" and newest.conclusion != "success" and newest.conclusion not in BAD:
            problems.append(f"{what} (required on every pull request, but its newest run ended {newest.conclusion}, not success)")
    return problems


def members(snap: Snapshot, own: Own) -> frozenset:
    """Which runs and check runs have registered: used to see whether anything new has appeared since the last
    look (commit statuses are not read at every look, so they are not part of it)."""
    runs, checks = _split(snap, own)
    return frozenset([("run", r.id) for r in runs] + [("check", c.id) for c in checks])


# ---------------------------------------------------------------- waiting

def poll_after(elapsed: float, poll: float) -> float:
    """The wait between two looks: `poll` for the first 2 minutes, then 4 times that to 10 minutes, 10 times to
    an hour, 20 times after (with the default 30 s: 30 s, 2 min, 5 min, 10 min). That is 18 looks in the first
    hour and 6 an hour after: with two requests a look, about 36 and 12 requests an hour."""
    return poll if elapsed < 120 else poll * 4 if elapsed < 600 else poll * 10 if elapsed < 3600 else poll * 20


def wait(
    fetch: Callable[[], Snapshot],
    fetch_statuses: Callable[[], list[Status]],
    own: Own,
    settle: float,
    poll: float,
    max_wait: float,
    clock: Callable[[], float] = time.monotonic,
    sleep: Callable[[float], None] = time.sleep,
    log: Callable[[str], None] = print,
    required: list[Required] | tuple = (),
) -> tuple[int, Verdict | None]:
    """Poll until the verdict is final. Returns (exit code, last verdict)."""
    start = clock()
    last_new = start
    seen: frozenset = frozenset()
    errors = 0
    verdict: Verdict | None = None
    told = ""
    while True:
        try:
            snap = fetch()
            here = members(snap, own)
            if not here <= seen:
                last_new = clock()
                seen = seen | here
            verdict = judge(snap, own)
            if not verdict.failed and not verdict.pending and clock() - last_new >= settle:
                # About to pass: what must have run, then the statuses (read only now), have the last word.
                verdict.failed += check_required(snap, own, list(required))
                if not verdict.failed:
                    snap.statuses = fetch_statuses()
                    verdict = judge(snap, own)
                    if not verdict.failed and not verdict.pending and not verdict.passed:
                        verdict.failed.append("No other check ran on this commit, so there is nothing to pass")
            errors = 0
        except GateError as error:
            errors += 1
            log(annotation("warning", str(error)))
            if errors >= MAX_READ_ERRORS:
                log(annotation("error", f"GitHub could not be read {errors} times in a row, so the checks cannot be judged."))
                return 1, verdict
            sleep(backoff(errors, poll))
            continue
        if verdict.failed:
            for name in verdict.failed:
                log(annotation("error", name))
            log(f"Failed: {len(verdict.failed)}; still running: {len(verdict.pending)}; passed: {verdict.passed}.")
            return 1, verdict
        quiet = clock() - last_new
        if not verdict.pending and quiet >= settle:
            log(f"Every other check that ran has passed ({verdict.passed}); nothing new for {int(quiet)} s.")
            return 0, verdict
        if clock() - start >= max_wait:
            log(annotation("error", f"Not finished after {int(max_wait)} s: " + ("; ".join(sorted(verdict.pending)) or "still settling")))
            return 1, verdict
        now_told = "; ".join(sorted(verdict.pending)) if verdict.pending else f"settling ({max(0, int(settle - quiet))} s)"
        if now_told != told:
            log(f"Waiting for {len(verdict.pending)} running ({verdict.passed} passed): {now_told}")
            told = now_told
        sleep(poll_after(clock() - start, poll))


def summary(verdict: Verdict | None, code: int, requests: int | None = None) -> str:
    lines = ["## All other checks", ""]
    if verdict is None:
        return "\n".join(lines + ["The checks could not be read.", ""])
    lines.append(f"Result: {'passed' if code == 0 else 'failed'}. {verdict.passed} passed, {len(verdict.failed)} failed, {len(verdict.pending)} not finished.")
    for title, items in (("Failed", verdict.failed), ("Not finished", verdict.pending), ("Set aside (replaced by a newer run)", verdict.ignored)):
        if items:
            lines += ["", f"{title}:", ""] + [f"- {code_span(i)}" for i in sorted(items)]
    if requests is not None:
        lines += ["", f"Requests to GitHub: {requests}."]
    return "\n".join(lines) + "\n"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--repo", required=True)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--run-id", required=True)
    parser.add_argument("--job", required=True, help="the name of this job (the check that must not wait for itself)")
    parser.add_argument("--settle", type=float, default=90)
    parser.add_argument("--poll", type=float, default=30)
    parser.add_argument("--max-wait", type=float, default=20400)
    parser.add_argument("--summary")
    parser.add_argument("--required", default=str(REQUIRED_FILE), help="the list of workflows that run on every pull request")
    args = parser.parse_args(argv)
    began = time.monotonic()
    try:
        required = load_required(args.required)
        own = retrying(lambda: read_own(args.repo, args.run_id, args.job), args.poll)
    except GateError as error:
        print(annotation("error", str(error)))
        return 1
    code, verdict = wait(
        lambda: fetch_snapshot(args.repo, args.sha),
        lambda: fetch_statuses(args.repo, args.sha),
        own,
        args.settle,
        args.poll,
        args.max_wait,
        required=required,
    )
    seconds = max(1.0, time.monotonic() - began)
    print(f"Requests to GitHub: {REQUESTS[0]} in {int(seconds)} s ({REQUESTS[0] * 3600 / seconds:.0f} an hour).")
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as out:
            out.write(summary(verdict, code, REQUESTS[0]))
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
