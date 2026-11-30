"""Reports a workflow or test file that is renamed so that the guard, or GitHub, no longer reads it.

A pure rename has the same text before and after, so the other rules see nothing to compare. But
`ci.yml` to `ci.yml.off` stops GitHub running the workflow, and `test_x.py` to `test_x.py.off` or
`tests/helper.py` stops the test runner finding the tests: in effect a deletion. This rule treats a
rename out of what is read like a deletion, with the same rule names the deletions use
(`workflow-job-removed`, `test-removed`).
A workflow is read where its path is `.github/workflows/<name>.yml` or `.yaml`.
A test file is read where the language's own test runner would find it, by the runner's name
pattern and not by folder and extension:
  - Python (pytest and unittest): `test_*.py`, `test*.py`, `*_test.py`;
  - JavaScript (node's runner and the usual ones): `*.test.*`, `*.spec.*`, `*_test.*`, `*-test.*`,
    `test.*`, anything in a `test` or `__tests__` folder, and the browser test `two_browsers`;
  - Rust: any `.rs` file (a test file in `tests/` is a target, and other files hold tests inline).
A language with no pattern here keeps the plainer rule: still on a test path, with the same extension.
A rename that keeps a file read is not reported here; the usual comparison of its tests applies to it.
A file the runner did not read before (`tests/helper.py`) is not reported when renamed.
Depends on: core.py.
"""
from __future__ import annotations

import re

from core import Change, Finding, is_test_path, is_workflow_path, rule

PYTHON_TEST = re.compile(r"^(test.*|.*_test)\.py$", re.IGNORECASE)
JS_TEST = re.compile(r"^(.*[.\-_](test|spec)|test)\.[cm]?[jt]sx?$|two_browsers", re.IGNORECASE)
JS_EXTS = {"js", "mjs", "cjs", "ts", "mts", "cts", "jsx", "tsx"}


def _ext(path: str) -> str:
    name = path.rsplit("/", 1)[-1]
    return name.rsplit(".", 1)[-1].lower() if "." in name else ""


def _runner_reads(path: str) -> bool | None:
    """Would the language's test runner find this file? None where this file has no pattern for the language."""
    name = path.rsplit("/", 1)[-1]
    ext = _ext(path)
    if ext == "py":
        return bool(PYTHON_TEST.match(name))
    if ext in JS_EXTS:
        folders = path.lower().split("/")[:-1]
        return bool(JS_TEST.search(name)) or any(f in ("test", "__tests__") for f in folders)
    if ext == "rs":
        return True
    return None


def _was_read_as_test(path: str) -> bool:
    known = _runner_reads(path)
    if known is None or _ext(path) == "rs":  # any .rs is read, but only one on a test path is a test file
        return is_test_path(path)
    return known


def _still_read_as_test(old_path: str, new_path: str) -> bool:
    known = _runner_reads(new_path)
    if known is not None:
        return known
    return is_test_path(new_path) and _ext(new_path) == _ext(old_path)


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
    if _was_read_as_test(change.old_path) and not _still_read_as_test(change.old_path, change.path):
        return [
            Finding(
                "test-removed",
                change.old_path,
                None,
                f"the test file is renamed to `{change.path}`, which the test runner no longer finds",
            )
        ]
    return []
