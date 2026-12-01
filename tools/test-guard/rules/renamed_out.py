"""Reports a workflow or test file that is renamed so that the guard, or GitHub, no longer reads it.

A pure rename has the same text before and after, so the other rules see nothing to compare. But
`ci.yml` to `ci.yml.off` stops GitHub running the workflow, and `test_x.py` to `test_x.py.off` or
`tests/helper.py` stops the test runner finding the tests: in effect a deletion. This rule treats a
rename out of what is read like a deletion, with the same rule names the deletions use
(`workflow-job-removed`, `test-removed`).
A workflow is read where its path is `.github/workflows/<name>.yml` or `.yaml`.
A test file is read where the language's own test runner would find it, by the runner's name
pattern and not by folder and extension:
  - Python (pytest and unittest): `test_*.py`, `*_test.py`, `test.py` and `tests.py` always; any other name that
    starts with `test` (`testing.py`, `testdata.py`) only when the file holds a test (a test function or a method of
    a test class, by the Python reader): such a file with no test in it is an ordinary file;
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

from core import UNITS, Change, Finding, ReadError, is_test_path, is_workflow_path, rule

# The names a runner opens: pytest's `test_*.py` and `*_test.py` (and `test.py`, `tests.py`) are always tests. A name that
# only starts with `test` (unittest discovery's `test*.py`: `testing.py`, `testdata.py`) counts only if the file holds a
# test (see _holds_python_tests); that is the one exception, and it is exact.
PYTHON_TEST = re.compile(r"^(test_.*|.*_test|tests?)\.py$", re.IGNORECASE)
PYTHON_TEST_LOOSE = re.compile(r"^test.*\.py$", re.IGNORECASE)
JS_TEST = re.compile(r"^(.*[.\-_](test|spec)|test)\.[cm]?[jt]sx?$|two_browsers", re.IGNORECASE)
JS_EXTS = {"js", "mjs", "cjs", "ts", "mts", "cts", "jsx", "tsx"}


def _ext(path: str) -> str:
    name = path.rsplit("/", 1)[-1]
    return name.rsplit(".", 1)[-1].lower() if "." in name else ""


def _holds_python_tests(text: str | None) -> bool:
    """Does this Python text hold a test (by the Python reader)? A file that cannot be read or seen is taken as one."""
    reader = UNITS.get("py")
    if text is None or reader is None:
        return True
    try:
        return bool(reader[0](text))
    except ReadError:
        return True


def _runner_reads(path: str, text: str | None) -> bool | None:
    """Would the language's test runner find a test in this file? None where this file has no pattern for the language."""
    name = path.rsplit("/", 1)[-1]
    ext = _ext(path)
    if ext == "py":
        return bool(PYTHON_TEST.match(name)) or (bool(PYTHON_TEST_LOOSE.match(name)) and _holds_python_tests(text))
    if ext in JS_EXTS:
        folders = path.lower().split("/")[:-1]
        return bool(JS_TEST.search(name)) or any(f in ("test", "__tests__") for f in folders)
    if ext == "rs":
        return True
    return None


def _was_read_as_test(path: str, text: str | None) -> bool:
    known = _runner_reads(path, text)
    if known is None or _ext(path) == "rs":  # any .rs is read, but only one on a test path is a test file
        return is_test_path(path)
    return known


def _still_read_as_test(old_path: str, new_path: str, text: str | None) -> bool:
    known = _runner_reads(new_path, text)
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
    if _was_read_as_test(change.old_path, change.old) and not _still_read_as_test(change.old_path, change.path, change.new):
        return [
            Finding(
                "test-removed",
                change.old_path,
                None,
                f"the test file is renamed to `{change.path}`, which the test runner no longer finds",
            )
        ]
    return []
