"""The one comparison of a file's old tests with its new ones, for every language that has a reader.

A reader (rules/lang_*.py) gives each test by name with its assertions. This file reports, for a
test file that changed:
  - a test that is gone (deleted, or its file deleted); a test whose name changed but whose body is
    the same, or nearly (the same assertions), is a rename and not a removal;
  - an assertion that is gone from a test that is still there;
  - an assertion whose shape changed (its comparison, its kind: for example equal became true-ish),
    while a changed number or string alone is not reported here (limits.py reports a number that
    got looser; a changed expected value is not a loosened check);
  - a skip or other loosening mark newly on a test that already existed;
  - a test that is new but focused (`test.only`, `fit`): the runner then runs only the focused tests, so every
    other test of the file stops running;
  - an assertion newly inside a condition.
Depends on: core.py, a reader for the language. Promises: nothing is guessed from a test's name alone.
"""
from __future__ import annotations

import difflib
import re
from collections import Counter

from core import Change, Finding, ReadError, Unit, UNITS, rule, skeleton


FOCUS = re.compile(r"\.only\b|\bf(?:it|describe|test)\b")


def _pair_changes(removed: list[str], added: list[str]):
    """Match each removed assertion with its most alike added one (if alike enough); the rest stand alone."""
    pairs, left, rest = [], list(added), []
    for text in removed:  # first the ones that read the same but for numbers, strings and layout
        same = next((c for c in left if skeleton(c) == skeleton(text)), None)
        if same is None:
            rest.append(text)
        else:
            left.remove(same)
            pairs.append((text, same))
    for text in rest:
        best, score = None, 0.0
        for cand in left:
            ratio = difflib.SequenceMatcher(None, text, cand, autojunk=False).ratio()
            if ratio > score:
                best, score = cand, ratio
        if best is not None and score >= 0.6:
            left.remove(best)
            pairs.append((text, best))
        else:
            pairs.append((text, None))
    return pairs


def _renamed(old_unit: Unit, candidates: dict[str, Unit]) -> str | None:
    for name, unit in candidates.items():
        if unit.fingerprint and unit.fingerprint == old_unit.fingerprint:
            return name
    if not old_unit.assertions:
        return None
    best, score = None, 0.0
    text = "\n".join(old_unit.assertions)
    for name, unit in candidates.items():
        ratio = difflib.SequenceMatcher(None, text, "\n".join(unit.assertions), autojunk=False).ratio()
        if ratio > score:
            best, score = name, ratio
    return best if score >= 0.8 else None


def compare(path: str, old: dict[str, Unit], new: dict[str, Unit]) -> list[Finding]:
    out: list[Finding] = []
    gone = {n: u for n, u in old.items() if n not in new}
    fresh = {n: u for n, u in new.items() if n not in old}
    matched = {n: n for n in old if n in new}
    for name, unit in sorted(gone.items()):
        target = _renamed(unit, fresh)
        if target is not None:
            matched[name] = target
            del fresh[target]
        else:
            out.append(Finding("test-removed", path, unit.line, f"`{name}` is gone ({len(unit.assertions)} assertions)"))
    for name, unit in sorted(fresh.items()):
        for mark in sorted(m for m in unit.marks if FOCUS.search(m)):
            out.append(Finding("test-skipped", path, unit.line, f"new test `{name}` has {mark}, so the runner runs only the focused tests of the file"))
    for old_name, new_name in sorted(matched.items()):
        before, after = old[old_name], new[new_name]
        label = new_name if old_name == new_name else f"{old_name} (now {new_name})"
        removed = list((Counter(before.assertions) - Counter(after.assertions)).elements())
        added = list((Counter(after.assertions) - Counter(before.assertions)).elements())
        for text, other in _pair_changes(removed, added):
            if other is None:
                out.append(Finding("assertion-removed", path, before.line, f"in `{label}`: `{text[:160]}` is gone"))
            elif skeleton(text) != skeleton(other):
                out.append(
                    Finding("assertion-changed", path, after.line, f"in `{label}`: `{text[:110]}` became `{other[:110]}`")
                )
        for mark in sorted(after.marks - before.marks):
            out.append(Finding("test-skipped", path, after.line, f"`{label}` now has {mark}"))
        for text in sorted(after.guarded - before.guarded):
            if text in before.assertions and text in after.assertions:
                out.append(Finding("assertion-conditional", path, after.line, f"in `{label}`: `{text[:140]}` now runs only under a condition"))
    return out


@rule("tests", "A test or assertion was removed, weakened, skipped or made conditional")
def check(change: Change):
    entry = UNITS.get(change.ext)
    if entry is None or change.is_fixture:
        return []
    read, applies = entry
    if not (applies(change.path) or applies(change.old_path)):
        return []
    try:
        old = read(change.old) if change.old is not None else {}
        new = read(change.new) if change.new is not None else {}
    except ReadError as why:
        return [Finding("unreadable", change.path, None, f"could not be read by the guard ({why}); a person must read it")]
    return compare(change.path, old, new)


@rule("test-file-deleted", "A test file with no reader was deleted")
def deleted(change: Change):
    if change.status == "D" and change.is_test_path and not change.is_fixture and change.ext not in UNITS:
        return [Finding("test-removed", change.path, None, "the test file is deleted")]
    return []
