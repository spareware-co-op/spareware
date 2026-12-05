"""The always-run gate: a commit status "All checks pass" on a pull request's head commit that says whether every
other check that ran on it has passed. Event driven and never waits: it judges when a workflow finishes, and a
sweep on a schedule judges the commits on which that never happened.

Usage (the workflow runs it; the values come from the event as environment variables, never from a command
line built out of text):
  python3 -I tools/always-gate/gate.py --repo <owner/name> --sha <head commit> --run-id <this run's id>
          --base <base branch> [--conclusion <the finished run's conclusion>] [--run-event <the finished run's event>]
          [--grace 600] [--required <file>] [--summary <file>]
  python3 -I tools/always-gate/gate.py --sweep --repo <owner/name> --run-id <this run's id> --base <base branch> [...]
  python3 -I tools/always-gate/gate.py --audit --repo <owner/name> --run-id <this run's id> --base <base branch> [...]
The first judges the commit once and sets the commit status `All checks pass` to success, failure or pending.
Exit 0 when it judged (whatever the verdict: the verdict is the status), 1 when GitHub could not be read.

When it runs (see always-gate.yml):
- ANY workflow finishing (`workflow_run`): it finds the open pull requests into the base branch whose head is the
  finished run's commit and judges it. It sets the status pending first, then judges, so an older success never
  stands while it reads. A pull request that is closed is not judged. Two pull requests on one head commit share the
  one status. A workflow that takes an hour is simply judged again when it finishes, and a run waiting for approval
  costs nothing while it waits.
- Every 10 minutes (`--sweep`, a `schedule` run of main's file): a required workflow that is never created, or a
  pull request on which no workflow runs at all (a conflicting one), raises no event, so nothing would judge it.
  The sweep lists the open pull requests into the base branch (one GraphQL query for each 50: each head commit, the
  state of the gate's own status on it, and the overall state of its checks and statuses, `statusCheckRollup`) and,
  for each head that has no final status (success or failure: none yet, pending, or error) and is past the grace
  time, judges it as final: what is required and has not run is now a failure. A head within the grace time is
  skipped; a head that already has a final status is skipped (an event judges it again when something changes), but
  for one thing: a head whose status is success while the rollup of its checks says failure or error is judged again
  and set to failure when the rules below say so, so a success that nothing re-reads (a forged or stale status)
  does not stand. A head whose status is pending while a workflow run of it is still going is skipped too: that
  run's own finish judges it (nothing but its list of runs is read). The sweep makes one attempt to set a status
  and never retries it: a retry after a wait would set a verdict older than the runs (a check that appeared or
  ended during the wait), and a failure is final, so nothing would read it again; a head whose status could not
  be set has no final status, so the next sweep judges it fresh (this run ends red and names the head). The grace
  time counts from the first workflow run on the commit (not the gate's own), or, with none, from the pull
  request's last update. This replaces the `pull_request_target` judging that GitHub stopped
  allowing on public repositories on 2 Dec 2026 (issue #1548): a pull request never starts the gate, so a pull
  request cannot change it.
- Every day (`--audit`): fails when an open pull request into the base branch is past the grace time plus
  AUDIT_SLACK with no final status, which is what a sweep that has stopped working looks like (a pending status is
  fine while a workflow really is still going or waiting for approval: the audit judges once more to see). It
  also fails on a head whose status is failure when the rules, applied to the runs it reads, now say success (a
  check was re-run and passed, and the judging that should have followed never came: a failure is final, so the
  sweep does not read it again). The audit only reads, and shares the sweep's workflow and schedule.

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
for `--grace` seconds from the first workflow run on the commit; after that it is a failure. The sweep makes that
verdict arrive without another event. A test reads the workflow files and fails when a workflow that runs on every
pull request is in neither the list nor the test's short list of reasons. Zero checks at all is a failure too
(after the grace time).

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
- The gate's own workflow runs (the runs of its own workflow file started by the events that run from main:
  SAFE_EVENTS) and this status are never counted. A run of the same file started by a pull request's own event is
  counted. `pull_request_target` stays in that set: the runs it started from 3 Dec 2026 on ended startup_failure
  on commits that are still open, and they must not fail those commits.

Names that come from a pull request (workflow, job and status names) are printed on one line, with control
characters turned into spaces, `%` escaped in annotations and backticks taken out of the summary's code spans,
so a name cannot start a workflow command or break the summary.

Requests: the workflow's token may make 1000 requests an hour for the whole repository. A judging is 1 request
(a run finished well while others go on) to about 5, plus 1 to set the status and 1 to find the pull request;
the count is printed ("Requests to GitHub"). A sweep is 1 request for its own run, 1 GraphQL query for each 50
open pull requests (one point of GitHub's GraphQL allowance, which is not the 1000 requests), and for each head
that is not final and past the grace time, or whose success the rollup doubts, 4 to 10 more (its runs; one for
every 100 of its check runs; its statuses; its runs again before it sets the status; the status), 1 when a run of it
is going and its status is pending; a head that is final costs nothing, however many pull requests are open.
One pull request that GitHub could not read (an error for it in the answer, or a last commit that is not its
head) is named and skipped, and the others are judged.

It changes no repository setting: making the status required is the owner's. A check re-run after its workflow
finished judges again when that re-run finishes (an event). It sets no status on GitHub's merge queue commits and
does not judge them: the queue keeps its own named required checks (a pull request's status is not theirs).

When GitHub cannot be read, the status is set to `error` ("could not read the checks, re-run this"), never left at an
older success: all reads of one judging share a budget of READ_BUDGET seconds (retries back off from 5 s), well inside
the job's 15 minutes, which leaves room to set it. `error` blocks a merge like a failure, but it is not final: it
says nothing about the checks, so the sweep judges the head again after the grace time and a good pull request does
not stay red until a person acts. A sweep sets no status for a head it could not read (it would be a made-up
verdict) or could not set: it goes on with the others, names the head, and ends with exit 1, so its run is red.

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
# are the gate's own and not counted. `pull_request_target` no longer starts the gate (GitHub blocks it on public
# repositories since 2 Dec 2026), but its runs from 3 Dec on, which ended startup_failure, are still on open commits.
SAFE_EVENTS = {"pull_request_target", "workflow_run", "schedule"}
# Final statuses: the sweep does not judge a head that has one (an event judges again when something changes). `error`
# is not final: the gate sets it when it could not read the checks, which says nothing about them.
FINAL = {"success", "failure"}
# The overall state of a commit's checks and statuses (statusCheckRollup, lower case) that doubts a success.
ROLLUP_FAILED = {"failure", "error"}
# Pages of 50 open pull requests the sweep reads at most (2000 pull requests): more is an error, not a silent cut.
MAX_PULL_PAGES = 40
# Seconds past the grace time before the audit calls a head with no final status a sweep that has not run (a scheduled
# run may start late, and the sweep runs every 10 minutes).
AUDIT_SLACK = 1800.0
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


class BudgetSpent(GateError):
    """The time for reading GitHub is spent (READ_BUDGET): no more reads in this run."""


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
JQ_PULLS = ".[] | {number, state, base: .base.ref, head: .head.sha, updated: .updated_at} | @json"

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


@dataclass(frozen=True)
class Pull:
    """An open pull request into the base branch: its number, its head commit and when it was last updated; and, when
    the sweep read it, the state of the gate's own status on the head (None: none yet) and the overall state of the
    head's checks and statuses (statusCheckRollup, None: nothing ran), both in lower case."""
    number: int
    head: str
    updated_at: str
    posted: str | None = None
    rollup: str | None = None


def _pulls(rows: list[dict], base: str) -> list[Pull]:
    try:
        return [Pull(int(r["number"]), r["head"], r["updated"]) for r in rows if r["state"] == "open" and r["base"] == base]
    except (KeyError, TypeError, ValueError) as error:
        raise GateError(f"a pull request could not be read: {one_line(repr(error))}") from error


def open_pulls(repo: str, sha: str, base: str, gh: Gh = run_gh) -> list[int]:
    """The numbers of the open pull requests into `base` whose head is `sha` (a commit another workflow finished on)."""
    rows = _rows(gh, f"repos/{repo}/commits/{sha}/pulls?per_page=100", JQ_PULLS)
    return [p.number for p in _pulls(rows, base) if p.head == sha]


# One page of the sweep's read: the open pull requests into a branch, each with its head commit, the gate's own status on
# it and the overall state of its checks and statuses. `@CONTEXT@` is the status's name. A query with the values given
# apart (`-f`, never put into the text), 50 pull requests to a page (the rollup is a connection of its own for each).
GQL_PULLS = """query($owner: String!, $name: String!, $base: String!, $after: String) {
  repository(owner: $owner, name: $name) {
    pullRequests(states: OPEN, baseRefName: $base, first: 50, after: $after) {
      pageInfo { hasNextPage endCursor }
      nodes {
        number
        state
        baseRefName
        headRefOid
        updatedAt
        commits(last: 1) { nodes { commit { oid status { context(name: "@CONTEXT@") { state } } statusCheckRollup { state } } } }
      }
    }
  }
}""".replace("@CONTEXT@", CONTEXT)


def _named(node: object, index: int) -> str:
    """How a pull request of an answer is named in a message, with what the answer gives of it."""
    number = node.get("number") if isinstance(node, dict) else None
    head = node.get("headRefOid") if isinstance(node, dict) else None
    parts = [f"#{number}" if number is not None else f"pull request {index + 1} of a page"]
    if isinstance(head, str):
        parts.append(head[:7])
    return one_line(" ".join(parts))


def _pull_of(node: dict, base: str) -> Pull | None:
    """One pull request of the answer; None when it is not one the query asked for (not trusted: checked here)."""
    if node["state"] != "OPEN" or node["baseRefName"] != base:
        return None
    commit = node["commits"]["nodes"][0]["commit"]
    if commit["oid"] != node["headRefOid"]:
        raise GateError(f"the last commit is not the head ({one_line(commit['oid'][:7])} and {one_line(node['headRefOid'][:7])})")
    posted = ((commit["status"] or {}).get("context") or {}).get("state")
    rollup = (commit["statusCheckRollup"] or {}).get("state")
    return Pull(int(node["number"]), node["headRefOid"], node["updatedAt"], posted.lower() if posted else None, rollup.lower() if rollup else None)


def _errors_by_pull(doc: dict) -> dict[int, str]:
    """The errors of an answer, by the place in the page of the pull request each is about (GraphQL gives an error its
    `path`: repository, pullRequests, nodes, the index, ...). An error that is not about one pull request is an error
    of the whole answer: GateError."""
    found: dict[int, str] = {}
    for error in doc.get("errors") or []:
        path = error.get("path") if isinstance(error, dict) else None
        if isinstance(path, list) and path[:3] == ["repository", "pullRequests", "nodes"] and len(path) > 3 and isinstance(path[3], int):
            found.setdefault(path[3], str(error.get("message"))[:120])  # one_line() is applied where it is named
        else:
            raise GateError(f"GitHub answered the pull request query with errors: {one_line(json.dumps(doc['errors']))[:200]}")
    return found


def fetch_pulls(repo: str, base: str, gh: Gh = run_gh) -> tuple[list[Pull], list[str]]:
    """Every open pull request into `base` in one GraphQL query for each 50 (the cursor of one page starts the next): the
    head commit, the state of the gate's own status on it and the state of the commit's checks and statuses together.
    Returns them and the problems: a pull request the answer has an error for, or lacks a field of, or whose last
    commit is not its head, is named there and left out, and the others are kept. An answer that is wrong as a whole
    (an error that is not about one pull request, no data) is a GateError."""
    owner, _, name = repo.partition("/")
    pulls: list[Pull] = []
    problems: list[str] = []
    after = ""
    for _ in range(MAX_PULL_PAGES):
        args = ["api", "graphql", "-f", f"query={GQL_PULLS}", "-f", f"owner={owner}", "-f", f"name={name}", "-f", f"base={base}"]
        if after:
            args += ["-f", f"after={after}"]
        try:
            doc = json.loads(gh(args))
            bad = _errors_by_pull(doc)
            page = doc["data"]["repository"]["pullRequests"]
            for index, node in enumerate(page["nodes"]):
                try:
                    if index in bad:
                        raise GateError(f"GitHub could not read it: {bad[index]}")
                    pull = _pull_of(node, base)
                except GateError as error:
                    problems.append(f"{_named(node, index)}: {one_line(error)}")
                    continue
                except (ValueError, KeyError, TypeError, IndexError, AttributeError) as error:
                    problems.append(f"{_named(node, index)}: its answer lacks a field: {one_line(repr(error))}")
                    continue
                if pull is not None:
                    pulls.append(pull)
            if not page["pageInfo"]["hasNextPage"]:
                return pulls, problems
            after = page["pageInfo"]["endCursor"]
        except (ValueError, KeyError, TypeError, IndexError, AttributeError) as error:
            raise GateError(f"an answer from GitHub lacks a field: {one_line(repr(error))}") from error
    raise GateError(f"more than {MAX_PULL_PAGES * 50} open pull requests into {one_line(base)}")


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
    grace: float,
    grace_over: bool,
    now: float,
    gh: Gh = run_gh,
    runs: list[Run] | None = None,
) -> Verdict:
    """Judge a commit once (`runs`: the workflow runs, when the caller has read them already). The check runs are read
    unless a run that finished successfully triggered this and another run is still going (then the verdict is
    pending from the runs alone); the statuses are read only when the rest says success. The sweep passes no
    conclusion, so it always reads the check runs."""
    snap = Snapshot(runs=runs if runs is not None else fetch_runs(repo, sha, gh))
    going = [f"{one_line(r.name)} (workflow run, {r.status})" for r in snap.runs if not _is_own_run(r, own) and r.status != "completed"]
    if going and conclusion == "success":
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


# ---------------------------------------------------------------- the sweep and the audit

def grace_started(runs: list[Run], own: Own, pull: Pull) -> float:
    """When the grace time of a pull request's head began: the first workflow run on it (not the gate's own), or, with
    none (a conflicting pull request starts no workflow), the pull request's last update, the nearest to its push."""
    started = first_run_time(Snapshot(runs=runs), own)
    if started is None:
        started = parse_time(pull.updated_at)
    if started is None:
        raise GateError(f"no time to count the grace from ({one_line(repr(pull.updated_at))})")
    return started


def _others(runs: list[Run], own: Own) -> list[Run]:
    """The workflow runs that are not the gate's own, in a fixed order (the gate's own runs change while it judges)."""
    return sorted((r for r in runs if not _is_own_run(r, own)), key=lambda r: r.id)


def _where(pull: Pull) -> str:
    return f"#{pull.number} {pull.head[:7]}"


def _judge_final(
    repo: str, pull: Pull, own: Own, required: list[Required], runs: list[Run], *, now: float, grace: float, url: str, gh: Gh, read: Callable, only_failure: bool = False
) -> str:
    """Judge a head as final from its workflow runs and set the status. With `only_failure` (a head that has a success
    already) only a failure is set: a head that is merely busy again is left to the event that judges it when it ends."""
    where = _where(pull)
    verdict = read(lambda: evaluate(repo, pull.head, own, required, conclusion="", grace=grace, grace_over=True, now=now, gh=gh, runs=runs))
    if verdict.state == pull.posted:
        return f"{where}: still {pull.posted}, nothing to set"
    if only_failure and verdict.state != "failure":
        return f"{where}: success stands: its checks show {pull.rollup}, but the rules say {verdict.state}"
    # A workflow that finished (or began) while this read is judged is judged by an event of its own: do not post over
    # it with an older verdict, the next sweep looks again. Every field of a run counts (a re-run keeps its id).
    if _others(read(lambda: fetch_runs(repo, pull.head, gh)), own) != _others(runs, own):
        return f"{where}: a workflow run changed while it was judged, left to the next judging"
    # One attempt, not `read`: a retry after a wait would set a verdict older than the runs (a check that appears or ends
    # during the wait) and a failure is final, so nothing would read it again. A head whose status could not be set has
    # no final status: the next sweep judges it fresh, and this run ends red and names it.
    try:
        post_status(repo, pull.head, verdict.state, describe(verdict), url, gh)
    except GateError as error:
        raise GateError(f"the status could not be set and is not tried again, the next sweep judges the head again: {one_line(error)}") from error
    return f"{where}: set {verdict.state} (it was {pull.posted or 'not set'}): {describe(verdict)}"


def sweep_head(
    repo: str, pull: Pull, own: Own, required: list[Required], *, now: float, grace: float, url: str, gh: Gh, read: Callable
) -> str:
    """Judge the head commit of one open pull request as final, when it has no final status and is past the grace
    time; or set a failure on a success that its checks contradict. Returns one line that says what was done."""
    where = _where(pull)
    if pull.posted in FINAL:
        if pull.posted == "success" and pull.rollup in ROLLUP_FAILED:
            runs = read(lambda: fetch_runs(repo, pull.head, gh))
            return _judge_final(repo, pull, own, required, runs, now=now, grace=grace, url=url, gh=gh, read=read, only_failure=True)
        return f"{where}: already {pull.posted}, nothing to do"
    runs = read(lambda: fetch_runs(repo, pull.head, gh))
    left = grace - (now - grace_started(runs, own, pull))
    if left > 0:
        return f"{where}: within the grace time ({left:.0f} s left), skipped"
    if pull.posted == "pending" and any(r.status != "completed" for r in _others(runs, own)):
        return f"{where}: pending, and a workflow run of it is going: its own finish judges it, its checks are not read"
    return _judge_final(repo, pull, own, required, runs, now=now, grace=grace, url=url, gh=gh, read=read)


def sweep(
    repo: str, base: str, own: Own, required: list[Required], *, now: float, grace: float, url: str, gh: Gh, read: Callable
) -> tuple[list[str], list[str]]:
    """Judge every open pull request into `base` that is past the grace time and not yet final. Returns what was done
    for each and the problems (a head that could not be read does not stop the others)."""
    lines: list[str] = []
    pulls, problems = read(lambda: fetch_pulls(repo, base, gh))
    for pull in pulls:
        try:
            lines.append(sweep_head(repo, pull, own, required, now=now, grace=grace, url=url, gh=gh, read=read))
        except BudgetSpent as error:
            problems.append(f"{_where(pull)}: {one_line(error)}; this and the pull requests after it were not swept")
            break
        except Exception as error:  # one head's fault must not keep the others from being judged
            problems.append(f"{_where(pull)}: {one_line(str(error) or type(error).__name__)}")
            if not isinstance(error, GateError):
                traceback.print_exc()
    return lines, problems


def audit_head(repo: str, pull: Pull, own: Own, required: list[Required], *, now: float, grace: float, gh: Gh, read: Callable) -> tuple[str, bool]:
    """Whether the late judging has run for the head of one open pull request: (a line, ok). A head has had it when it
    has a success, or is still young (grace time plus AUDIT_SLACK), or is pending and a judging now says pending too
    (a workflow really is still going or waiting for approval), or has a failure that a judging now agrees with (a
    failure is final: a check re-run since that passed would never be read by a sweep). Only reads."""
    where = _where(pull)
    posted = pull.posted
    if posted in FINAL and posted != "failure":
        return f"{where}: {posted}", True
    runs = read(lambda: fetch_runs(repo, pull.head, gh))
    waited = now - grace_started(runs, own, pull)
    if waited < grace + AUDIT_SLACK:
        return f"{where}: young ({waited:.0f} s), not due", True
    if posted == "failure":
        # A failure is final: no sweep reads it again. A check that was re-run and passed, whose judging never came (an
        # incident at GitHub), leaves the head red with everything green: only this read can say so.
        verdict = read(lambda: evaluate(repo, pull.head, own, required, conclusion="", grace=grace, grace_over=True, now=now, gh=gh, runs=runs))
        if verdict.state == "success":
            return f"{where}: failure, but a judging now says success ({verdict.passed} passed): the judging after a re-run has not run", False
        return f"{where}: failure", True
    if posted is None:
        return f"{where}: no status `{CONTEXT}` {waited / 60:.0f} minutes after its first workflow run (or its last update): the late judging has not run", False
    verdict = read(lambda: evaluate(repo, pull.head, own, required, conclusion="", grace=grace, grace_over=True, now=now, gh=gh, runs=runs))
    if verdict.state == "pending":
        return f"{where}: {posted}, and a judging now says pending too", True
    return f"{where}: still {posted} {waited / 60:.0f} minutes on, but a judging now says {verdict.state}: the late judging has not run", False


def audit(repo: str, base: str, own: Own, required: list[Required], *, now: float, grace: float, gh: Gh, read: Callable) -> tuple[list[str], list[str]]:
    """Check every open pull request into `base` (see audit_head). Returns a line for each and the problems."""
    lines: list[str] = []
    pulls, problems = read(lambda: fetch_pulls(repo, base, gh))
    for pull in pulls:
        try:
            line, ok = audit_head(repo, pull, own, required, now=now, grace=grace, gh=gh, read=read)
        except BudgetSpent as error:
            problems.append(f"{_where(pull)}: {one_line(error)}; this and the pull requests after it were not checked")
            break
        except Exception as error:
            problems.append(f"{_where(pull)}: could not be checked: {one_line(str(error) or type(error).__name__)}")
            if not isinstance(error, GateError):
                traceback.print_exc()
            continue
        lines.append(line)
        if not ok:
            problems.append(line)
    return lines, problems


def sweep_summary(title: str, lines: list[str], problems: list[str], requests: int) -> str:
    out = [f"## {title}", "", f"{len(lines)} open pull requests looked at, {len(problems)} problems."]
    for heading, items in (("Problems", problems), ("Looked at", lines)):
        if items:
            out += ["", f"{heading}:", ""] + [f"- {code_span(i)}" for i in items]
    return "\n".join(out + ["", f"Requests to GitHub: {requests}."]) + "\n"


def run_sweep(args: argparse.Namespace, url: str, before: int, gh: Gh, read: Callable, clock: Callable[[], float]) -> int:
    """`--sweep` and `--audit`: every open pull request into the base branch, not one commit."""
    title = "Sweep of the open pull requests" if args.sweep else "Audit of the late judging"
    try:
        required = load_required(args.required)
        own = read(lambda: read_own(args.repo, args.run_id, gh))
        work = sweep if args.sweep else audit
        extra = {"url": url} if args.sweep else {}
        lines, problems = work(args.repo, args.base, own, required, now=clock(), grace=args.grace, gh=gh, read=read, **extra)
    except Exception as error:
        print(annotation("error", one_line(str(error) or type(error).__name__)))
        if not isinstance(error, GateError):
            traceback.print_exc()
        return 1
    for line in lines:
        print(one_line(line))
    for problem in problems:
        print(annotation("error", problem))
    spent = REQUESTS[0] - before
    print(f"{title}: {len(lines)} looked at, {len(problems)} problems. Requests to GitHub: {spent}.")
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as out:
            out.write(sweep_summary(title, lines, problems, spent))
    return 1 if problems else 0


def main(argv: list[str], gh: Gh = run_gh, sleep: Callable[[float], None] = time.sleep, clock: Callable[[], float] = time.time) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--repo", required=True)
    parser.add_argument("--sha", default="", help="the commit to judge (the commit a finished workflow ran on)")
    parser.add_argument("--run-id", required=True)
    parser.add_argument("--base", required=True, help="the branch the pull requests go into")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--sweep", action="store_true", help="judge the open pull requests that are past the grace time and not yet final")
    mode.add_argument("--audit", action="store_true", help="fail when an open pull request is past the grace time and has no final status")
    parser.add_argument("--conclusion", default="", help="the conclusion of the workflow run that finished (a workflow_run event)")
    parser.add_argument("--run-event", default="", help="the event of the workflow run that finished")
    parser.add_argument("--grace", type=float, default=GRACE)
    parser.add_argument("--required", default=str(REQUIRED_FILE), help="the list of workflows that run on every pull request")
    parser.add_argument("--summary")
    args = parser.parse_args(argv)
    if not (args.sweep or args.audit) and not args.sha:
        parser.error("--sha is required, unless --sweep or --audit")
    url = f"https://github.com/{args.repo}/actions/runs/{args.run_id}"
    before = REQUESTS[0]
    if args.run_event == "merge_group":
        # The merge queue's commit is not a pull request's head: no status there, the queue keeps its own required checks.
        print("A merge queue commit: not judged, no status set.")
        return 0
    deadline = clock() + READ_BUDGET

    def read(fn: Callable[[], T]) -> T:
        if clock() > deadline:
            raise BudgetSpent("the time for reading GitHub is spent")
        return retrying(fn, sleep, print, deadline, clock)

    if args.sweep or args.audit:
        return run_sweep(args, url, before, gh, read, clock)
    try:
        required = load_required(args.required)
        own = read(lambda: read_own(args.repo, args.run_id, gh))
        pulls = read(lambda: open_pulls(args.repo, args.sha, args.base, gh))
        if not pulls:
            print(f"No open pull request into {one_line(args.base)} has this commit as its head: nothing to judge.")
            return 0
        read(lambda: post_status(args.repo, args.sha, "pending", "Waiting for the other checks", url, gh))  # an older success must not stand while this reads
        verdict = read(lambda: evaluate(args.repo, args.sha, own, required, conclusion=args.conclusion, grace=args.grace, grace_over=False, now=clock(), gh=gh))
        read(lambda: post_status(args.repo, args.sha, verdict.state, describe(verdict), url, gh))
    except Exception as error:  # any error, not only a failed read (main, 1 Dec review)
        print(annotation("error", one_line(str(error) or type(error).__name__)))
        if not isinstance(error, GateError):
            traceback.print_exc()  # a fault in the gate itself: keep the whole trace in the log
        # Never leave an older success standing: say the checks could not be read (a few tries, outside the budget). `error`,
        # not `failure`: it blocks a merge all the same, but it says nothing about the checks, so the sweep judges it again.
        try:
            retrying(lambda: post_status(args.repo, args.sha, "error", f"Could not read the checks, re-run this: {one_line(error)}", url, gh), sleep, print, clock() + 90, clock)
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
