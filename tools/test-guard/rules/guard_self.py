"""Reports a change to the test guard itself or to its workflow, so the guard cannot be loosened quietly.

A file under tools/test-guard/ (its code, its rules, its fixtures) or its workflow that is modified,
renamed or deleted is a finding. A file that is only added (a new rule, a new fixture) is not: a new
rule file can only add checks. The check job runs the guard from the base branch (see
.github/workflows/test-guard.yml), so a pull request cannot change how it is judged by changing the
guard in the same pull request; this rule makes the change visible and asks for its reason.
Depends on: core.py.
"""
from __future__ import annotations

from core import GUARD_DIR, Change, Finding, rule

WORKFLOW = ".github/workflows/test-guard.yml"


@rule("guard-changed", "The test guard or its workflow was changed or removed")
def check(change: Change):
    watched = (
        change.path.startswith(GUARD_DIR)
        or change.old_path.startswith(GUARD_DIR)
        or WORKFLOW in (change.path, change.old_path)
    )
    if watched and change.status in ("M", "D", "R"):
        word = {"M": "changed", "D": "deleted", "R": "renamed"}[change.status]
        return [Finding("guard-changed", change.path, None, f"the guard's own file is {word}")]
    return []
