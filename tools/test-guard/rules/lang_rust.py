"""Reads Rust tests for the guard: each test function with its assertion macros and its attributes.

A test is a function under `#[test]` (or `wasm_bindgen_test`, `rstest`, `quickcheck`, `test_case`).
Its body runs from its `fn` line to the first later line that is the same indent and starts a `}`:
the repository's format check (rustfmt) guarantees that layout. Its assertions are the assertion
macros in the body, each read to the closing bracket of its call (brackets are counted with
strings and characters skipped; that is a counter, not a parser: a macro call written over many
lines is joined into one). Marks that loosen a test: `#[ignore]`, `#[should_panic]`, and any other
`#[cfg(...)]` or `#[cfg_attr(...)]` on it (`#[cfg(test)]` alone is not one).
Not read: conditions inside a test body (an assertion put under `if` stays unseen), tests written
by a macro of the repository's own, and a `fn` written on two lines before its name.
Depends on: core.py (registers itself as the reader of `.rs`).
"""
from __future__ import annotations

import hashlib
import re

from core import Unit, norm, register_test_ranges, register_units

FN = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)")
MOD = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*\{\s*$")
TEST_ATTR = re.compile(r"^#\[\s*(?:\w+::)*(?:test|wasm_bindgen_test|rstest|quickcheck|test_case)\b")
ASSERT = re.compile(
    r"\b(?:debug_)?(?:assert(?:_eq|_ne|_matches|_approx_eq|_relative_eq|_abs_diff_eq|_snapshot|_json_snapshot)?"
    r"|prop_assert(?:_eq|_ne)?)!\s*[(\[{]"
)


def _balanced_end(text: str, start: int) -> int:
    """The index just past the bracket that closes the one at `start`; strings and characters are skipped."""
    depth, i, n = 0, start, len(text)
    while i < n:
        c = text[i]
        if c == '"':
            i += 1
            while i < n and text[i] != '"':
                i += 2 if text[i] == "\\" else 1
        elif c == "'" and re.match(r"'(?:\\.[^']*|[^\\'])'", text[i:i + 12]):
            i += len(re.match(r"'(?:\\.[^']*|[^\\'])'", text[i:i + 12]).group(0)) - 1
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return n


def _assertions(body: str) -> list[str]:
    found, pos = [], 0
    while True:
        m = ASSERT.search(body, pos)
        if m is None:
            return found
        end = _balanced_end(body, m.end() - 1)
        found.append(norm(body[m.start():end]))
        pos = end


def _end_of(lines: list[str], i: int, indent: str) -> int:
    if "{" in lines[i] and lines[i].rstrip().endswith("}"):
        return i
    closer = re.compile("^" + re.escape(indent) + r"\}[;)]*\s*$")
    for j in range(i + 1, len(lines)):
        if closer.match(lines[j]):
            return j
    return len(lines) - 1


def _walk(text: str):
    """Yields (kind, name, first line, last line, attributes) for each test function and each test module."""
    lines = text.splitlines()
    attrs: list[str] = []
    mods: list[tuple[str, str]] = []
    for i, line in enumerate(lines):
        s = line.strip()
        if mods and s.startswith("}") and line[: len(line) - len(line.lstrip())] == mods[-1][0]:
            mods.pop()
            continue
        if s.startswith("#["):
            attrs.append(s)
            continue
        if s == "" or s.startswith("//"):
            continue
        m = MOD.match(line)
        if m:
            if any(a.replace(" ", "") == "#[cfg(test)]" for a in attrs):
                yield "mod", m.group(2), i + 1, _end_of(lines, i, m.group(1)) + 1, attrs, lines
            mods.append((m.group(1), m.group(2)))
            attrs = []
            continue
        m = FN.match(line)
        if m and any(TEST_ATTR.match(a) for a in attrs):
            end = _end_of(lines, i, m.group(1))
            name = "::".join([n for _, n in mods] + [m.group(2)])
            yield "fn", name, i + 1, end + 1, attrs, lines
        attrs = []


def _marks(attrs: list[str]) -> set[str]:
    marks = set()
    for a in attrs:
        flat = a.replace(" ", "")
        if TEST_ATTR.match(a) or flat == "#[cfg(test)]":
            continue
        if re.match(r"#\[ignore\b", flat) or (flat.startswith("#[cfg_attr(") and "ignore" in flat):
            marks.add("`#[ignore]`")
        elif flat.startswith("#[should_panic"):
            marks.add("`#[should_panic]`")
        elif flat.startswith(("#[cfg(", "#[cfg_attr(")):
            marks.add(f"`{norm(a)}` (a condition)")
    return marks


def read(text: str) -> dict[str, Unit]:
    units: dict[str, Unit] = {}
    for kind, name, first, last, attrs, lines in _walk(text):
        if kind != "fn":
            continue
        body = "\n".join(lines[first - 1:last])
        units[name] = Unit(
            name,
            first,
            assertions=_assertions(body),
            marks=_marks(attrs),
            fingerprint=hashlib.sha256(norm(body.split("{", 1)[-1]).encode()).hexdigest(),
        )
    return units


def ranges(text: str) -> list[tuple[int, int]]:
    return [(first, last) for _, _, first, last, _, _ in _walk(text)]


register_units(["rs"], read, lambda path: True)
register_test_ranges("rs", ranges)
