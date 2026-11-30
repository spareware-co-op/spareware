"""What every part of the test guard shares: a change, a finding, the registries and the git reading.

The guard (guard.py) lists every change in a pull request that could make a check easier to pass:
an assertion removed or weakened, a limit raised, a test deleted or skipped, an allow list grown, a
workflow step removed. This file holds no rule. A rule is its own file under rules/ and registers
itself here when it is loaded:

    @rule("limit-raised", "A tolerance, timeout or limit was raised")
    def check(change): ...                      # returns Finding objects

A language adds one file too: it registers a reader that turns a file's text into named tests with
their assertions (register_units), and, if tests sit inside ordinary source files, the line ranges
where they are (register_test_ranges). The one comparison of old tests with new ones is in
rules/unit_compare.py and serves every language.

Promises: it reads only the two commits (git, read-only); it runs no code of the pull request; a
file it cannot read becomes a finding ("unreadable"), never a silent pass.
Depends on: Python's standard library only.
"""
from __future__ import annotations

import difflib
import importlib
import pkgutil
import re
import subprocess
from dataclasses import dataclass, field
from typing import Callable, Iterable

MAX_BYTES = 2_000_000
GUARD_DIR = "tools/test-guard/"
FIXTURE_DIR = GUARD_DIR + "tests/fixtures/"


@dataclass(frozen=True)
class Finding:
    rule: str
    path: str
    line: int | None
    what: str


@dataclass
class Change:
    path: str
    status: str  # A added, M modified, D deleted, R renamed
    old_path: str
    old: str | None
    new: str | None

    @property
    def ext(self) -> str:
        return self.path.rsplit(".", 1)[-1].lower() if "." in self.path.rsplit("/", 1)[-1] else ""

    @property
    def is_fixture(self) -> bool:
        return self.path.startswith(FIXTURE_DIR) or self.old_path.startswith(FIXTURE_DIR)

    @property
    def is_workflow(self) -> bool:
        return is_workflow_path(self.path)

    @property
    def is_test_path(self) -> bool:
        return is_test_path(self.path) or is_test_path(self.old_path)

    def in_test(self, line: int) -> bool:
        """Is this line (of the new text) part of a test: the whole file of a test path, or a test range."""
        if self.is_test_path:
            return True
        provider = TEST_RANGES.get(self.ext)
        if provider is None or self.new is None:
            return False
        return any(a <= line <= b for a, b in provider(self.new))


@dataclass
class Unit:
    """One named test (or one named section of a test) as a language reader sees it."""

    name: str
    line: int
    assertions: list[str] = field(default_factory=list)
    guarded: set[str] = field(default_factory=set)  # assertions that sit inside a condition
    marks: set[str] = field(default_factory=set)  # skips and other loosening marks
    fingerprint: str = ""  # equal for a body that did not change


@dataclass
class Rule:
    name: str
    summary: str
    check: Callable[[Change], Iterable[Finding]]


class ReadError(Exception):
    """A language reader could not read a file."""


RULES: list[Rule] = []
UNITS: dict[str, tuple[Callable[[str], dict[str, Unit]], Callable[[str], bool]]] = {}
TEST_RANGES: dict[str, Callable[[str], list[tuple[int, int]]]] = {}


def rule(name: str, summary: str):
    def add(fn):
        RULES.append(Rule(name, summary, fn))
        return fn

    return add


def register_units(exts: Iterable[str], read: Callable[[str], dict[str, Unit]], applies: Callable[[str], bool]):
    """A language reader: `read(text)` returns the file's tests by name; `applies(path)` says it is a test file."""
    for ext in exts:
        UNITS[ext] = (read, applies)


def register_test_ranges(ext: str, provider: Callable[[str], list[tuple[int, int]]]):
    TEST_RANGES[ext] = provider


def load_rules() -> None:
    """Import every module of rules/: each registers itself. A new rule or language is a new file there."""
    import rules  # noqa: PLC0415 (the package beside this file)

    for module in sorted(m.name for m in pkgutil.iter_modules(rules.__path__)):
        importlib.import_module(f"rules.{module}")


def is_workflow_path(path: str) -> bool:
    """Is this a workflow file, one GitHub reads (a file of .github/workflows/ ending .yml or .yaml)?"""
    return bool(re.match(r"^\.github/workflows/[^/]+\.ya?ml$", path))


def is_test_path(path: str) -> bool:
    parts = path.lower().split("/")
    name = parts[-1]
    if any(p in ("test", "tests", "__tests__", "spec", "specs", "testing") for p in parts[:-1]):
        return True
    return bool(
        re.match(r"^(test_.*|.*_tests?\.\w+|.*\.(test|spec)\.\w+|tests?\.\w+)$", name)
        or "two_browsers" in name
    )


def norm(text: str) -> str:
    return " ".join(text.split())


NUMBER = re.compile(r"(?<![\w.])(\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)")


def skeleton(text: str) -> str:
    """The text with every number and string made the same and no spaces, so only its shape is compared."""
    text = re.sub(r'"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)*\'', '"s"', text)
    text = re.sub(r"\s+", "", NUMBER.sub("#", text))
    return re.sub(r",([)\]}])", r"\1", text)  # a line wrap and its trailing comma do not change a shape


def number_value(text: str) -> float:
    return float(text.replace("_", ""))


def line_blocks(old: str, new: str):
    """The changed blocks between two texts: (removed [(line, text)], added [(line, text)]), 1-based lines.

    Uses difflib (standard library) on whole lines.
    """
    a, b = old.splitlines(), new.splitlines()
    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if tag == "equal":
            continue
        yield [(i + 1, a[i]) for i in range(i1, i2)], [(j + 1, b[j]) for j in range(j1, j2)]


# ---- git, read only --------------------------------------------------------------------------


def git(repo: str, *args: str) -> bytes:
    done = subprocess.run(["git", "-c", "safe.directory=*", "-C", repo, *args], capture_output=True, check=False)
    if done.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {done.stderr.decode(errors='replace').strip()}")
    return done.stdout


def _text(repo: str, ref: str, path: str) -> str | None:
    try:
        data = git(repo, "show", f"{ref}:{path}")
    except RuntimeError:
        return None
    if b"\0" in data or len(data) > MAX_BYTES:
        return None
    return data.decode("utf-8", errors="replace")


def load_changes(repo: str, base: str, head: str) -> tuple[str, list[Change]]:
    """The files the pull request changes, against the commit where it left the base branch."""
    merge_base = git(repo, "merge-base", base, head).decode().strip()
    raw = git(repo, "diff", "-z", "--name-status", "-M", merge_base, head).decode("utf-8", errors="replace")
    tokens = [t for t in raw.split("\0") if t != ""]
    changes: list[Change] = []
    i = 0
    while i < len(tokens):
        status = tokens[i][0]
        if status in "RC":
            old_path, path = tokens[i + 1], tokens[i + 2]
            i += 3
        else:
            old_path = path = tokens[i + 1]
            i += 2
        if status == "C":
            status = "A"
            old_path = path
        old = None if status == "A" else _text(repo, merge_base, old_path)
        new = None if status == "D" else _text(repo, head, path)
        changes.append(Change(path, status, old_path, old, new))
    _pair_manifests(changes)
    return merge_base, changes


def _pair_manifests(changes: list[Change]) -> None:
    """A deleted and an added Cargo.toml that git's rename detection did not pair: give the added one the deleted one's text.

    A manifest moved to a new place and rewritten (below git's similarity) is not a new crate: its lints are
    compared with what they were. One deleted and one added: they are paired. Several: each added one is
    paired with the deleted one it is most like, if it is at least half alike. An added manifest with no
    pair is new to the repository.
    """
    gone = [c for c in changes if c.status == "D" and c.old is not None and c.path.rsplit("/", 1)[-1] == "Cargo.toml"]
    fresh = [c for c in changes if c.status == "A" and c.new is not None and c.path.rsplit("/", 1)[-1] == "Cargo.toml"]
    for added in fresh:
        if len(gone) == 1 and len(fresh) == 1:
            added.old = gone[0].old
            continue
        best, score = None, 0.0
        for old in gone:
            ratio = difflib.SequenceMatcher(None, old.old or "", added.new or "", autojunk=False).ratio()
            if ratio > score:
                best, score = old, ratio
        if best is not None and score >= 0.5:
            added.old = best.old


# ---- the pull request's reason ---------------------------------------------------------------

_REASON = re.compile(r"^[ \t>*_\-]*Test change:[ \t*_]*(.*?)[ \t*_]*$", re.IGNORECASE | re.MULTILINE)
_EMPTY = {"none", "n/a", "na", "no", "nil", "-", "tbd", "todo", "x", "yes", "why", "reason", "see above"}


def reason_in(body: str) -> tuple[bool, str]:
    """Does the body hold a `Test change:` line that says why? Returns (yes, a sentence for the report)."""
    lines = _REASON.findall(body or "")
    if not lines:
        return False, 'The pull request body has no "Test change:" line.'
    for text in lines:
        words = text.split()
        if len(words) >= 3 and text.lower() not in _EMPTY and not re.fullmatch(r"[<\[].*[>\]]", text):
            return True, f'The body says why: "Test change: {text[:200]}"'
    return False, 'The "Test change:" line has no reason (it needs at least three words saying why).'
