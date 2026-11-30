"""The always-run gate: passes when every other check that ran on this commit has passed.

Usage (the workflow runs it; the values come from the event, never from a command line built out of text):
  python3 -I tools/always-gate/gate.py --repo <owner/name> --sha <commit> --run-id <this run's id>
          --job <this job's name> [--settle 90] [--poll 30] [--max-wait 20400] [--summary <file>]
Exit 0: every other check on the commit finished and none failed, and no new check has appeared for
        `--settle` seconds.
Exit 1: a check failed, or the checks did not finish within `--max-wait` seconds, or GitHub could not be
        read (a failure to read is a failure, never a pass).

What it reads (GitHub's own interfaces through the command line `gh`, which the runner has): the commit's
workflow runs, its check runs and its commit statuses. A check run is the latest attempt of each job
(`filter=latest`), so a job that was re-run is judged by its re-run; the runs of other workflow runs of the
same job (a cancelled duplicate) are all listed. Nothing is listed in a file: it takes whatever ran on this
commit, so a workflow that a path filter or a label kept away is simply not there and is not waited for,
and a workflow added later is covered with no edit here.

What it waits for, and what it does not:
- Any workflow run, check run or status of the commit that has not finished. A workflow run with no jobs yet
  counts too (its jobs are not registered, but the run is).
- A workflow GitHub has not started yet cannot be seen, so the gate also waits until nothing new has
  appeared for `--settle` seconds (every workflow of one event is started within moments of each other).
  A workflow GitHub starts more than that late is missed: a person reads the pull request's checks again.
- Its own job (named by --job, in every run of its workflow on the commit) and its own workflow run are never
  counted: a gate waiting for itself would never end. The other jobs of its workflow (the gate's own tests)
  are counted like any other.

What counts as a failure is what the landing script that merges a green pull request counts (keep the two alike):
- A check run that ended failure, cancelled, timed_out, action_required or startup_failure; a commit status
  that is error or failure. Skipped, neutral and success pass.
- Two exceptions, each only when a NEWER run of the same job (same workflow, same job name) replaces it:
  a cancelled run is not a failure when a newer run of that job passed (a push and a pull request edit at
  once start two runs, and the older is cancelled); a failure of the workflow "Test guard" is not a failure
  when a newer run of that job passed (the guard reads the pull request body, so the run after the body
  was edited can pass on the same commit). While the newer run is still going, the job counts as running.
  The landing script lets ANY run of the job decide; this gate requires the replacing run to be newer, so
  an old pass cannot hide a newer cancel or a newer guard failure.
- A workflow run that finished badly with no jobs at all (a workflow file GitHub could not start, a run
  waiting for approval) is a failure; a cancelled run with no jobs is not one when a newer run of the same
  workflow exists.

It does not know the repository's required checks and changes no setting; making the gate required is the
owner's setting. A check that is re-run after the gate finished does not start the gate again: re-run the
gate after it. In GitHub's merge queue the workflow skips the job (the pull request was judged when it was
pushed), as the test guard's workflow does.

Depends on: Python 3.11 or newer (the standard library only) and `gh` with a token that may read actions,
checks and statuses (the job's own token). Tests: tools/always-gate/tests/test_gate.py.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
import time
from dataclasses import dataclass, field
from typing import Callable

# Conclusions that are failures (the landing script's set, in the lower case GitHub's REST interface uses).
BAD = {"failure", "cancelled", "timed_out", "action_required", "startup_failure", "error"}
# Commit statuses that are failures. "pending" and "expected" are not finished.
BAD_STATES = {"error", "failure"}
# Workflows whose failed job is replaced by a newer pass of the same job (see the header).
REPLACED_BY_NEWER_PASS = {"Test guard"}
# Failed reads of GitHub in a row before the gate gives up. After a failed read the wait doubles (to at most
# MAX_BACKOFF seconds), so ten failures cover about half an hour, which rides out a spent rate limit.
MAX_READ_ERRORS = 10
MAX_BACKOFF = 300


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


# ---------------------------------------------------------------- reading GitHub

JQ_RUNS = ".workflow_runs[] | {id, name, workflow_id, status, conclusion, check_suite_id} | @json"
JQ_CHECKS = ".check_runs[] | {id, name, status, conclusion, suite: .check_suite.id} | @json"
JQ_STATUSES = ".statuses[] | {context, state} | @json"


def run_gh(args: list[str]) -> str:
    """Run `gh` and return its output; a failed call is a GateError."""
    try:
        done = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8", timeout=180, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise GateError(f"gh could not run: {error}") from error
    if done.returncode != 0:
        raise GateError(f"gh {' '.join(args[:2])} failed: {done.stderr.strip()[-300:]}")
    return done.stdout


def _rows(gh: Callable[[list[str]], str], path: str, jq: str) -> list[dict]:
    out = gh(["api", "--paginate", path, "--jq", jq])
    rows = []
    for line in out.splitlines():
        if line.strip():
            try:
                rows.append(json.loads(line))
            except json.JSONDecodeError as error:
                raise GateError(f"unreadable answer for {path}: {line[:80]!r}") from error
    return rows


def fetch_snapshot(repo: str, sha: str, gh: Callable[[list[str]], str] = run_gh) -> Snapshot:
    """Every workflow run, check run (the latest attempt of each job) and commit status of one commit."""
    try:
        runs = [
            Run(r["id"], r["name"], r["workflow_id"], r["status"], r["conclusion"], r["check_suite_id"])
            for r in _rows(gh, f"repos/{repo}/actions/runs?head_sha={sha}&per_page=100", JQ_RUNS)
        ]
        checks = [
            Check(c["id"], c["name"], c["status"], c["conclusion"], c["suite"])
            for c in _rows(gh, f"repos/{repo}/commits/{sha}/check-runs?filter=latest&per_page=100", JQ_CHECKS)
        ]
        statuses = [Status(s["context"], s["state"]) for s in _rows(gh, f"repos/{repo}/commits/{sha}/status?per_page=100", JQ_STATUSES)]
    except (KeyError, TypeError) as error:
        raise GateError(f"an answer from GitHub lacks a field: {error!r}") from error
    return Snapshot(runs, checks, statuses)


def read_own(repo: str, run_id: str, job: str, gh: Callable[[list[str]], str] = run_gh) -> Own:
    out = gh(["api", f"repos/{repo}/actions/runs/{run_id}", "--jq", '[.id, .workflow_id, .check_suite_id] | @json']).strip()
    try:
        rid, workflow, suite = json.loads(out)
        return Own(int(rid), int(workflow), int(suite), job)
    except (ValueError, TypeError) as error:
        raise GateError(f"this run could not be read: {out[:80]!r}") from error


# ---------------------------------------------------------------- the verdict

def _split(snap: Snapshot, own: Own) -> tuple[list[Run], list[Check]]:
    """The runs and check runs that are not the gate itself."""
    workflow_of_suite = {r.suite_id: r.workflow_id for r in snap.runs}
    runs = [r for r in snap.runs if r.id != own.run_id]
    checks = [
        c
        for c in snap.checks
        if not (c.name == own.job and (c.suite_id == own.suite_id or workflow_of_suite.get(c.suite_id) == own.workflow_id))
    ]
    return runs, checks


def judge(snap: Snapshot, own: Own) -> Verdict:
    """The verdict on one snapshot. A pure function: no clock, no network."""
    runs, checks = _split(snap, own)
    workflow_of = {r.suite_id: r.name for r in snap.runs}  # the gate's own run too: its other jobs have a workflow's name
    suites_with_checks = {c.suite_id for c in snap.checks}
    verdict = Verdict()

    def job(c: Check) -> tuple[str | None, str]:
        return (workflow_of.get(c.suite_id), c.name)

    def label(c: Check) -> str:
        workflow, name = job(c)
        return f"{workflow}: {name}" if workflow else name

    def newer(c: Check, wanted: Callable[[Check], bool]) -> bool:
        return any(o.id > c.id and job(o) == job(c) and wanted(o) for o in checks)

    for c in checks:
        if c.status != "completed":
            verdict.pending.append(label(c))
        elif c.conclusion in BAD:
            replaceable = c.conclusion == "cancelled" or (job(c)[0] in REPLACED_BY_NEWER_PASS and c.conclusion == "failure")
            if replaceable and newer(c, lambda o: o.status == "completed" and o.conclusion == "success"):
                verdict.ignored.append(f"{label(c)} ({c.conclusion}, replaced by a newer pass)")
            elif replaceable and newer(c, lambda o: o.status != "completed"):
                verdict.pending.append(f"{label(c)} (a newer run is going)")
            else:
                verdict.failed.append(f"{label(c)} ({c.conclusion})")
        else:
            verdict.passed += 1

    for r in runs:
        if r.status != "completed":
            verdict.pending.append(f"{r.name} (workflow run, {r.status})")
        elif r.suite_id not in suites_with_checks and r.conclusion in BAD:
            if r.conclusion == "cancelled" and any(o.workflow_id == r.workflow_id and o.id > r.id for o in runs):
                verdict.ignored.append(f"{r.name} (cancelled before any job, replaced by a newer run)")
            else:
                verdict.failed.append(f"{r.name} (workflow run with no jobs, {r.conclusion})")

    for s in snap.statuses:
        if s.state == "success":
            verdict.passed += 1
        elif s.state in BAD_STATES:
            verdict.failed.append(f"{s.context} (status {s.state})")
        else:
            verdict.pending.append(f"{s.context} (status {s.state})")
    return verdict


def members(snap: Snapshot, own: Own) -> frozenset:
    """Who has registered: used to see whether anything new has appeared since the last look."""
    runs, checks = _split(snap, own)
    return frozenset([("run", r.id) for r in runs] + [("check", c.id) for c in checks] + [("status", s.context) for s in snap.statuses])


# ---------------------------------------------------------------- waiting

def poll_after(elapsed: float, poll: float) -> float:
    """The wait between two looks: `poll` at first, twice that after 5 minutes, four times after 20. The
    workflow's token may make 1000 requests an hour for the whole repository, shared by every pull request
    waiting at once, so a long wait looks less often (a check that finishes is seen a little later)."""
    return poll if elapsed < 300 else poll * 2 if elapsed < 1200 else poll * 4


def wait(
    fetch: Callable[[], Snapshot],
    own: Own,
    settle: float,
    poll: float,
    max_wait: float,
    clock: Callable[[], float] = time.monotonic,
    sleep: Callable[[float], None] = time.sleep,
    log: Callable[[str], None] = print,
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
            errors = 0
        except GateError as error:
            errors += 1
            log(f"::warning::{error}")
            if errors >= MAX_READ_ERRORS:
                log(f"::error::GitHub could not be read {errors} times in a row, so the checks cannot be judged.")
                return 1, verdict
            sleep(min(poll * 2 ** (errors - 1), MAX_BACKOFF))
            continue
        here = members(snap, own)
        if not here <= seen:
            last_new = clock()
            seen = seen | here
        verdict = judge(snap, own)
        if verdict.failed:
            for name in verdict.failed:
                log(f"::error::{name}")
            log(f"Failed: {len(verdict.failed)}; still running: {len(verdict.pending)}; passed: {verdict.passed}.")
            return 1, verdict
        quiet = clock() - last_new
        if not verdict.pending and quiet >= settle:
            if not here:
                log("::notice::No other check ran on this commit.")
            log(f"Every other check that ran has passed ({verdict.passed}); nothing new for {int(quiet)} s.")
            return 0, verdict
        if clock() - start >= max_wait:
            log(f"::error::Not finished after {int(max_wait)} s: " + ("; ".join(sorted(verdict.pending)) or "still settling"))
            return 1, verdict
        now_told = "; ".join(sorted(verdict.pending)) if verdict.pending else f"settling ({int(settle - quiet)} s)"
        if now_told != told:
            log(f"Waiting for {len(verdict.pending)} running ({verdict.passed} passed): {now_told}")
            told = now_told
        sleep(poll_after(clock() - start, poll))


def summary(verdict: Verdict | None, code: int) -> str:
    lines = ["## All other checks", ""]
    if verdict is None:
        return "\n".join(lines + ["The checks could not be read.", ""])
    lines.append(f"Result: {'passed' if code == 0 else 'failed'}. {verdict.passed} passed, {len(verdict.failed)} failed, {len(verdict.pending)} not finished.")
    for title, items in (("Failed", verdict.failed), ("Not finished", verdict.pending), ("Set aside (replaced by a newer run)", verdict.ignored)):
        if items:
            lines += ["", f"{title}:", ""] + [f"- {i}" for i in sorted(items)]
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
    args = parser.parse_args(argv)
    try:
        own = read_own(args.repo, args.run_id, args.job)
    except GateError as error:
        print(f"::error::{error}")
        return 1
    code, verdict = wait(lambda: fetch_snapshot(args.repo, args.sha), own, args.settle, args.poll, args.max_wait)
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as out:
            out.write(summary(verdict, code))
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
