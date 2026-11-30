"""Reports a workflow or test file that is renamed so that the guard, or GitHub, no longer reads it.

A pure rename has the same text before and after, so the other rules see nothing to compare. But
`ci.yml` to `ci.yml.off` stops GitHub running the workflow, and `test_x.py` to `test_x.py.off` stops the
test runner finding the tests: in effect a deletion. This rule treats a rename out of what is read like
a deletion, with the same rule names the deletions use (`workflow-job-removed`, `test-removed`).
A workflow is read where its path is `.github/workflows/<name>.yml` or `.yaml`. A test file is read
where it is on a test path and either has the extension of the old file or has a reader of its own
(core.UNITS). A rename that keeps a file read (one test file to another name or folder of the same
kind) is not reported here; the usual comparison of its tests applies to it.
Depends on: core.py.
"""
from __future__ import annotations

from core import UNITS, Change, Finding, is_test_path, is_workflow_path, rule


def _ext(path: str) -> str:
    name = path.rsplit("/", 1)[-1]
    return name.rsplit(".", 1)[-1].lower() if "." in name else ""


def _still_read_as_test(old_path: str, new_path: str) -> bool:
    new_ext = _ext(new_path)
    if new_ext in UNITS and UNITS[new_ext][1](new_path):
        return True
    return is_test_path(new_path) and new_ext == _ext(old_path)


@rule("renamed-out", "A workflow or test file was renamed so that it is no longer read")
def check(change: Change):
    if change.status != "R" or change.is_fixture:
        return []
    if is_workflow_path(change.old_path) and not is_workflow_path(change.path):
        return [
            Finding(
                "workflow-job-removed",
                change.old_path,
                None,
                f"the workflow file is renamed to `{change.path}`, which GitHub does not run",
            )
        ]
    if is_test_path(change.old_path) and not _still_read_as_test(change.old_path, change.path):
        return [
            Finding(
                "test-removed",
                change.old_path,
                None,
                f"the test file is renamed to `{change.path}`, which is no longer read as a test",
            )
        ]
    return []
