"""The always-run gate: a commit status "All checks pass" on a pull request's head commit that says whether every
other check that ran on it has passed. Event driven: it judges once per event and never waits.

Usage (the workflow runs it; the values come from the event as environment variables, never from a command
line built out of text):
  python3 -I tools/always-gate/gate.py --repo <owner/name> --sha <head commit> --run-id <this run's id>
          --base <base branch> [--pr <number>] [--conclusion <the finished run's conclusion>]
          [--run-event <the finished run's event>] [--late] [--grace 600] [--required <file>] [--summary <file>]
It judges the commit once and sets the commit status `All checks pass` to success, failure or pending.
Exit 0 when it judged (whatever the verdict: the verdict is the status), 1 when GitHub could not be read.

When it runs (see always-gate.yml): when a pull request into the base branch is opened, pushed to, reopened,
edited, labelled or made ready, and when ANY workflow finishes (it finds the open pull requests into the base
branch whose head is the finished run's commit). Every judging but the late one sets the status pending first,
then judges, so an older success never stands while it reads. A pull
request that is closed is not judged. Two pull requests on one head commit share the one status. Nothing polls:
a workflow that takes an hour is simply judged again when it finishes, and a run waiting for approval costs
nothing while it waits.

The verdict:
- pending while any other workflow run on the commit has not finished (a run with no jobs yet, or one waiting for
  approval, counts), or any check run or status has not finished, or a required check below has not been
  created yet and the commit is still young;
- failure when a check failed, a required check did not run (after the grace time) or did not end success, no
  other check ran at all, or another check has the gate's own name;
- success otherwise.

What it reads (GitHub's own interfaces through the command line `gh`, which the runner has): the commit's
workflow runs, ALL its check runs (every attempt: it applies the newer-run rules itself, below) and its commit
statuses. A cheap look first: when a run that finished successfully triggered the judging and another run is still
going, the verdict is pending from the list of runs alone (one request); in every other case the check runs are
read too, so a failure is reported as soon as a workflow that failed finishes. The commit statuses are read only
when everything else is done.

The required list (required.json beside this file, read from the copy the workflow checks out, which is main's):
the workflows that run on EVERY pull request into main, with the job of each that always has a verdict. A pull
request can make other workflows skip or vanish (an `if` that is false, a path filter, a removed trigger), and a
conflicting pull request gets no workflow but the gate, so each must have a check run on the commit, and its newest
run must have ended success (skipped does not count). One that has not been created yet is pending, not failed,
for `--grace` seconds from the first workflow run on the commit; after that it is a failure. The judging that
a pull request event starts again after the grace time (job `late`) makes that verdict arrive without another
event. A test reads the workflow files and fails when a workflow that runs on every pull request is in neither the
list nor the test's short list of reasons. Zero checks at all is a failure too (after the grace time).

Rules for a failure (the same as the landing script that merges a green pull request, with the differences
named):
- A check run that ended failure, cancelled, timed_out, action_required or startup_failure; a commit status that is
  error or failure. Skipped, neutral and success pass.
- Of the attempts of one job in one workflow run only the newest counts (a re-run replaces the attempt it re-ran).
- Two exceptions, each only when a NEWER run of the same job (same workflow, same job name) replaces it: a
  cancelled run is not a failure when a newer run of that job passed or was skipped; a failure of the workflow
  "Test guard" is not a failure when a newer run of that job passed (a newer skipped or neutral run does not
  replace a guard failure). While a newer run of that job is still going, or a newer run of the same workflow is
  still going that has not registered that job yet (a matrix leg is named only after an upstream job), the job
  counts as running. The landing script lets ANY run of the job decide; this gate requires the replacing run to
  be newer. "Newer" is the workflow run's creation time, then its attempt, then the check's id.
- A workflow run that finished badly with no jobs (a workflow file GitHub could not start) is a failure, except
  `action_required` (waiting for approval), which is pending; a cancelled run with no jobs is not one when a newer
  run of the same workflow exists.
- A check run with the gate's own name from any workflow fails the gate: it may be taken for the gate's status.
- The gate's own workflow runs (the runs of its own workflow file started by the events that run from main) and
  this status are never counted. A run of the same file started by a pull request's own event is counted.

Names that come from a pull request (workflow, job and status names) are printed on one line, with control
characters turned into spaces, `%` escaped in annotations and backticks taken out of the summary's code spans,
so a name cannot start a workflow command or break the summary.

Requests: the workflow's token may make 1000 requests an hour for the whole repository. A judging is 1 request
(a run finished well while others go on) to about 5, plus 1 to set the status and 1 to find the pull request;
the count is printed ("Requests to GitHub").

It changes no repository setting: making the status required is the owner's. A check re-run after its workflow
finished judges again when that re-run finishes (an event). It sets no status on GitHub's merge queue commits and
does not judge them: the queue keeps its own named required checks (a pull request's status is not theirs).

When GitHub cannot be read, the status is set to failure ("could not read the checks, re-run this"), never left at an
older success: all reads of one judging share a budget of READ_BUDGET seconds (retries back off from 5 s), well inside
the job's 15 minutes, which leaves room to set that failure.

Depends on: Python 3.11 or newer (the standard library only) and `gh` with a token that may read actions, checks
and pull requests and write commit statuses (the job's own token). Tests: tools/always-gate/tests/test_gate.py.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
import traceback
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Callable, TypeVar

T = TypeVar("T")

# The name of the commit status this gate sets (the name a ruleset would require).
CONTEXT = "All checks pass"
# Conclusions that are failures (the landing script's set, in the lower case GitHub's REST interface uses).
BAD = {"failure", "cancelled", "timed_out", "action_required", "startup_failure", "error"}
# Commit statuses that are failures. "pending" and "expected" are not finished.
BAD_STATES = {"error", "failure"}
# Workflows whose failed job is replaced by a newer pass of the same job (see the header).
REPLACED_BY_NEWER_PASS = {"Test guard"}
# Events that run a workflow file from the base branch, whatever the pull request holds: only runs started by these
# are the gate's own and not counted.
SAFE_EVENTS = {"pull_request_target", "workflow_run"}
# Failed reads of GitHub in a row before the gate gives up. After a failed read the wait doubles (5 s, 10 s, ... to at
# most MAX_BACKOFF seconds). All the reads of one judging share READ_BUDGET seconds (and one gh call may take 60 s),
# so the whole run, with its last post, stays inside the job's 15 minutes whatever GitHub does.
MAX_READ_ERRORS = 6
MAX_BACKOFF = 120
READ_BUDGET = 480.0
GH_TIMEOUT = 60
GRACE = 600.0  # seconds from the first workflow run on a commit during which a required check may still appear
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
    event: str = "pull_request"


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
    """The gate itself: the workflow run it is in and that run's workflow file."""
    run_id: int
    workflow_id: int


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

    @property
    def state(self) -> str:
        return "failure" if self.failed else "pending" if self.pending else "success"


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


# ---------------------------------------------------------------- reading and writing GitHub

JQ_RUNS = ".workflow_runs[] | {id, name, workflow_id, status, conclusion, check_suite_id, created_at, run_attempt, event} | @json"
JQ_CHECKS = ".check_runs[] | {id, name, status, conclusion, suite: .check_suite.id} | @json"
JQ_STATUSES = ".statuses[] | {context, state} | @json"
JQ_PULLS = ".[] | {number, state, base: .base.ref, head: .head.sha} | @json"
JQ_PULL = "{number, state, base: .base.ref, head: .head.sha} | @json"

# Requests made to GitHub by this process (a call that pages counts one request for each page of 100 rows).
REQUESTS = [0]

Gh = Callable[[list[str]], str]


def run_gh(args: list[str]) -> str:
    """Run `gh` and return its output; a failed call is a GateError."""
    REQUESTS[0] += 1
    try:
        done = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=GH_TIMEOUT, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise GateError(f"gh could not run: {one_line(error)}") from error
    if done.returncode != 0:
        raise GateError(f"gh {' '.join(args[:2])} failed: {one_line(done.stderr.strip()[-300:])}")
    return done.stdout


def _rows(gh: Gh, path: str, jq: str) -> list[dict]:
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


def fetch_runs(repo: str, sha: str, gh: Gh = run_gh) -> list[Run]:
    """Every workflow run of one commit (one request for each 100)."""
    try:
        return [
            Run(r["id"], r["name"], r["workflow_id"], r["status"], r["conclusion"], r["check_suite_id"], r["created_at"], r["run_attempt"], r["event"])
            for r in _rows(gh, f"repos/{repo}/actions/runs?head_sha={sha}&per_page=100", JQ_RUNS)
        ]
    except (KeyError, TypeError) as error:
        raise GateError(f"an answer from GitHub lacks a field: {one_line(repr(error))}") from error


def fetch_checks(repo: str, sha: str, gh: Gh = run_gh) -> list[Check]:
    """Every check run of one commit, ALL attempts (`filter=all`): the newer-run rules are applied here, not by GitHub."""
    try:
        return [Check(c["id"], c["name"], c["status"], c["conclusion"], c["suite"]) for c in _rows(gh, f"repos/{repo}/commits/{sha}/check-runs?filter=all&per_page=100", JQ_CHECKS)]
    except (KeyError, TypeError) as error:
        raise GateError(f"an answer from GitHub lacks a field: {one_line(repr(error))}") from error


def fetch_statuses(repo: str, sha: str, gh: Gh = run_gh) -> list[Status]:
    """The commit's statuses (the latest of each context). The combined state is not used: it says
    "pending" for a commit with no status at all."""
    try:
        return [Status(s["context"], s["state"]) for s in _rows(gh, f"repos/{repo}/commits/{sha}/status?per_page=100", JQ_STATUSES)]
    except (KeyError, TypeError) as error:
        raise GateError(f"an answer from GitHub lacks a field: {one_line(repr(error))}") from error


def read_own(repo: str, run_id: str, gh: Gh = run_gh) -> Own:
    out = gh(["api", f"repos/{repo}/actions/runs/{run_id}", "--jq", "[.id, .workflow_id] | @json"]).strip()
    try:
        rid, workflow = json.loads(out)
        return Own(int(rid), int(workflow))
    except (ValueError, TypeError) as error:
        raise GateError(f"this run could not be read: {one_line(out[:80])!r}") from error


def open_pulls(repo: str, sha: str, base: str, pr: str | None, gh: Gh = run_gh) -> list[int]:
    """The numbers of the open pull requests into `base` whose head is `sha`. With a pull request number (an event
    of that pull request) it is that one, if it is open, into `base` and still at `sha` (an older event of a pull
    request that has moved on is not judged); without one, every such pull request of the commit."""
    try:
        if pr:
            rows = [json.loads(gh(["api", f"repos/{repo}/pulls/{int(pr)}", "--jq", JQ_PULL]).strip())]
        else:
            rows = _rows(gh, f"repos/{repo}/commits/{sha}/pulls?per_page=100", JQ_PULLS)
        return [int(r["number"]) for r in rows if r["state"] == "open" and r["base"] == base and r["head"] == sha]
    except (KeyError, TypeError, ValueError) as error:
        raise GateError(f"a pull request could not be read: {one_line(repr(error))}") from error


def post_status(repo: str, sha: str, state: str, description: str, url: str, gh: Gh = run_gh) -> None:
    """Set the commit status `All checks pass` (the description is cut to GitHub's 140 characters)."""
    text = one_line(description)
    if len(text) > 140:
        text = text[:137] + "..."
    gh(["api", f"repos/{repo}/statuses/{sha}", "-f", f"state={state}", "-f", f"context={CONTEXT}", "-f", f"description={text}", "-f", f"target_url={url}"])


def backoff(errors: int, poll: float = 5) -> float:
    """The wait after the `errors`-th failed read in a row."""
    return min(poll * 2 ** (errors - 1), MAX_BACKOFF)


def retrying(
    read: Callable[[], T],
    sleep: Callable[[float], None] = time.sleep,
    log: Callable[[str], None] = print,
    deadline: float | None = None,
    clock: Callable[[], float] = time.time,
) -> T:
    """Call `read`, retrying a failed read with a longer wait each time; GateError after MAX_READ_ERRORS in a row,
    or when the next wait would pass `deadline` (a time on `clock`)."""
    errors = 0
    while True:
        try:
            return read()
        except GateError as error:
            errors += 1
            log(annotation("warning", str(error)))
            wait = backoff(errors)
            if errors >= MAX_READ_ERRORS or (deadline is not None and clock() + wait > deadline):
                raise GateError(f"GitHub could not be read ({errors} tries): {one_line(error)}") from error
            sleep(wait)


# ---------------------------------------------------------------- the verdict

def _is_own_run(r: Run, own: Own) -> bool:
    return r.id == own.run_id or (r.workflow_id == own.workflow_id and r.event in SAFE_EVENTS)


def _newest_attempts(checks: list[Check]) -> list[Check]:
    """Of the check runs of one job in one workflow run only the newest (a re-run's attempts share the suite and
    the name and the newest has the highest id)."""
    best: dict[tuple[int | None, str], Check] = {}
    for c in checks:
        key = (c.suite_id, c.name)
        if key not in best or c.id > best[key].id:
            best[key] = c
    return sorted(best.values(), key=lambda c: c.id)


def _split(snap: Snapshot, own: Own) -> tuple[list[Run], list[Check]]:
    """The runs and check runs that are not the gate itself, one attempt of each job."""
    own_suites = {r.suite_id for r in snap.runs if _is_own_run(r, own)}
    runs = [r for r in snap.runs if not _is_own_run(r, own)]
    checks = [c for c in _newest_attempts(snap.checks) if c.suite_id not in own_suites]
    return runs, checks


def _age(run: Run) -> tuple[str, int, int]:
    """Orders runs by when they were made: creation time, then attempt, then id (never the id first: a
    re-run of an old run has the highest ids)."""
    return (run.created_at, run.attempt, run.id)


def _when(c: Check, run_of: dict[int, Run]) -> tuple[str, int, int]:
    r = run_of.get(c.suite_id)  # type: ignore[arg-type]
    return (r.created_at, r.attempt, c.id) if r else ("", 0, c.id)


def judge(snap: Snapshot, own: Own) -> Verdict:
    """The verdict on a snapshot of runs, check runs and statuses. A pure function: no clock, no network."""
    runs, checks = _split(snap, own)
    run_of = {r.suite_id: r for r in snap.runs}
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
        if c.name == CONTEXT:
            verdict.failed.append(f"{label(c)} (a check has the gate's own name)")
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
            if r.conclusion == "cancelled" and any(o.workflow_id == r.workflow_id and _age(o) > _age(r) for o in snap.runs):
                verdict.ignored.append(f"{name} (cancelled before any job, replaced by a newer run)")
            else:
                verdict.failed.append(f"{name} (workflow run with no jobs, {r.conclusion})")

    for s in snap.statuses:
        if s.context == CONTEXT:
            continue  # the gate's own status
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


def parse_time(text: str) -> float | None:
    try:
        return datetime.fromisoformat(text.replace("Z", "+00:00")).timestamp()
    except ValueError:
        return None


def first_run_time(snap: Snapshot, own: Own) -> float | None:
    """When the first workflow run (not the gate's own) of this commit was created: the start of the grace time."""
    times = [t for t in (parse_time(r.created_at) for r in snap.runs if not _is_own_run(r, own)) if t is not None]
    return min(times) if times else None


def decide(snap: Snapshot, own: Own, required: list[Required], now: float, grace: float = GRACE, grace_over: bool = False) -> Verdict:
    """judge() plus the rules that need the clock: what is required and not seen yet is pending until the grace time
    from the commit's first run is over, then a failure; so is a commit on which nothing else ran."""
    verdict = judge(snap, own)
    if verdict.failed or verdict.pending:
        return verdict
    problems = check_required(snap, own, required)
    if not verdict.passed and not problems:
        problems = ["No other check ran on this commit, so there is nothing to pass"]
    if problems:
        started = first_run_time(snap, own)
        over = grace_over or (started is not None and now - started >= grace)
        if over:
            verdict.failed += problems
        else:
            verdict.pending += [f"{p} (waiting for it to be created)" for p in problems]
    return verdict


def evaluate(
    repo: str,
    sha: str,
    own: Own,
    required: list[Required],
    *,
    conclusion: str,
    full_look: bool,
    grace: float,
    grace_over: bool,
    now: float,
    gh: Gh = run_gh,
) -> Verdict:
    """Judge a commit once. The check runs are read unless a run that finished successfully triggered this and
    another run is still going (then the verdict is pending from the runs alone); the statuses are read only when
    the rest says success."""
    snap = Snapshot(runs=fetch_runs(repo, sha, gh))
    going = [f"{one_line(r.name)} (workflow run, {r.status})" for r in snap.runs if not _is_own_run(r, own) and r.status != "completed"]
    if going and conclusion == "success" and not full_look:
        return Verdict(pending=going)
    snap.checks = fetch_checks(repo, sha, gh)
    verdict = decide(snap, own, required, now, grace, grace_over)
    if verdict.failed or verdict.pending:
        return verdict
    snap.statuses = fetch_statuses(repo, sha, gh)
    return decide(snap, own, required, now, grace, grace_over)


def describe(verdict: Verdict) -> str:
    """The status description (cut to 140 characters by post_status)."""
    if verdict.failed:
        return f"{len(verdict.failed)} failed: " + "; ".join(verdict.failed)
    if verdict.pending:
        return f"Waiting for {len(verdict.pending)}: " + "; ".join(sorted(verdict.pending))
    return f"Every other check that ran has passed ({verdict.passed})"


def summary(verdict: Verdict | None, requests: int | None = None) -> str:
    lines = ["## All other checks", ""]
    if verdict is None:
        return "\n".join(lines + ["Nothing was judged.", ""])
    lines.append(f"Status: {verdict.state}. {verdict.passed} passed, {len(verdict.failed)} failed, {len(verdict.pending)} not finished.")
    for title, items in (("Failed", verdict.failed), ("Not finished", verdict.pending), ("Set aside (replaced by a newer run)", verdict.ignored)):
        if items:
            lines += ["", f"{title}:", ""] + [f"- {code_span(i)}" for i in sorted(items)]
    if requests is not None:
        lines += ["", f"Requests to GitHub: {requests}."]
    return "\n".join(lines) + "\n"


def main(argv: list[str], gh: Gh = run_gh, sleep: Callable[[float], None] = time.sleep, clock: Callable[[], float] = time.time) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--repo", required=True)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--run-id", required=True)
    parser.add_argument("--base", required=True, help="the branch the pull requests go into")
    parser.add_argument("--pr", default="", help="the pull request of the event (a pull request event)")
    parser.add_argument("--conclusion", default="", help="the conclusion of the workflow run that finished (a workflow_run event)")
    parser.add_argument("--run-event", default="", help="the event of the workflow run that finished")
    parser.add_argument("--late", action="store_true", help="the grace time is over: judge as final")
    parser.add_argument("--grace", type=float, default=GRACE)
    parser.add_argument("--required", default=str(REQUIRED_FILE), help="the list of workflows that run on every pull request")
    parser.add_argument("--summary")
    args = parser.parse_args(argv)
    url = f"https://github.com/{args.repo}/actions/runs/{args.run_id}"
    before = REQUESTS[0]
    if args.run_event == "merge_group":
        # The merge queue's commit is not a pull request's head: no status there, the queue keeps its own required checks.
        print("A merge queue commit: not judged, no status set.")
        return 0
    deadline = clock() + READ_BUDGET

    def read(fn: Callable[[], T]) -> T:
        if clock() > deadline:
            raise GateError("the time for reading GitHub is spent")
        return retrying(fn, sleep, print, deadline, clock)

    try:
        required = load_required(args.required)
        own = read(lambda: read_own(args.repo, args.run_id, gh))
        pulls = read(lambda: open_pulls(args.repo, args.sha, args.base, args.pr or None, gh))
        if not pulls:
            print(f"No open pull request into {one_line(args.base)} has this commit as its head: nothing to judge.")
            return 0
        if not args.late:  # every judging, not only a pull request's own event (main, 1 Dec review)
            read(lambda: post_status(args.repo, args.sha, "pending", "Waiting for the other checks", url, gh))
        verdict = read(
            lambda: evaluate(args.repo, args.sha, own, required, conclusion=args.conclusion, full_look=bool(args.pr), grace=args.grace, grace_over=args.late, now=clock(), gh=gh)
        )
        read(lambda: post_status(args.repo, args.sha, verdict.state, describe(verdict), url, gh))
    except Exception as error:  # any error, not only a failed read (main, 1 Dec review)
        print(annotation("error", one_line(str(error) or type(error).__name__)))
        if not isinstance(error, GateError):
            traceback.print_exc()  # a fault in the gate itself: keep the whole trace in the log
        # Never leave an older success standing: say the checks could not be read (a few tries, outside the budget).
        try:
            retrying(lambda: post_status(args.repo, args.sha, "failure", f"Could not read the checks, re-run this: {one_line(error)}", url, gh), sleep, print, clock() + 90, clock)
        except GateError as again:
            print(annotation("error", f"and the failure could not be set either: {again}"))
        return 1
    for name in verdict.failed:
        print(annotation("error", name))
    print(f"Status {verdict.state} on the pull request(s) {', '.join('#' + str(n) for n in pulls)}: {len(verdict.failed)} failed, {len(verdict.pending)} not finished, {verdict.passed} passed.")
    print(f"Requests to GitHub: {REQUESTS[0] - before}.")
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as out:
            out.write(summary(verdict, REQUESTS[0] - before))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
