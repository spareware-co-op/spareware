"""Reports a change to the test guard itself or to its workflow, so the guard cannot be loosened quietly.

A file under tools/test-guard/ (its code, its rules, its fixtures) or its workflow that is added,
modified, renamed or deleted is a finding. An added file counts too: a new file in the guard's folder
can register a language reader again (and so replace one), or be named like a library module and be
imported in its place; a new rule file can also only add checks, but a person reads it either way.
The check job runs the guard from the base branch (see .github/workflows/test-guard.yml), so a pull
request cannot change how it is judged by changing the guard in the same pull request; this rule
makes the change visible and asks for its reason.
The workflow file is the exception to "the base branch's copy": a workflow runs as the pull request
writes it, so a pull request that edits .github/workflows/test-guard.yml is run by its own edited
copy. That is why every change to that file, of any kind, is a finding here and needs a "Test change:"
line; the workflow becomes a hard gate only where the owner makes `Test changes are explained` a
required check on main.
Depends on: core.py.
"""
from __future__ import annotations

from core import GUARD_DIR, Change, Finding, rule

WORKFLOW = ".github/workflows/test-guard.yml"


@rule("guard-changed", "The test guard or its workflow was added to, changed or removed")
def check(change: Change):
    watched = (
        change.path.startswith(GUARD_DIR)
        or change.old_path.startswith(GUARD_DIR)
        or WORKFLOW in (change.path, change.old_path)
    )
    if watched and change.status in ("A", "M", "D", "R"):
        word = {"A": "added", "M": "changed", "D": "deleted", "R": "renamed"}[change.status]
        return [Finding("guard-changed", change.path, None, f"the guard's own file is {word}")]
    return []
