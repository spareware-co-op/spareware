"""Finds an allow list, ignore list or lint exception that grew, or a ban or deny level that got looser.

Three readings:
  - Added lines that switch a check off: Rust `#[allow(...)]` and `#![allow(...)]`; `eslint-disable`,
    `@ts-ignore`, `@ts-nocheck`; Python `# noqa`, `# type: ignore`, `# nosec`, `# pylint: disable`;
    in a script or workflow `|| true`, `set +e`, `--cap-lints`, `-A warnings` and `-A clippy::...`.
    A line that is only moved inside its file is not added. A Rust allow in a test file is not reported (it
    loosens a lint, not a test; the repository gives test code such exemptions as a rule); in other files all
    the allows of one file are one finding.
  - TOML files (deny.toml, clippy.toml and the like), read with Python's tomllib: an entry added
    under a key named allow, ignore, skip, skip-tree, exceptions or allow-* / allowed-*; an entry
    removed under a key named deny, disallowed-* or forbid-*; a level (unmaintained, yanked,
    vulnerability, wildcards, multiple-versions, unknown-registry, unknown-git) moved from deny
    toward warn or allow.
  - JSON files: an entry added under a key whose name holds allow, ignore, exempt, exception, skip,
    waive, interim or known; and in a file named like a register (interim, register, allow, ignore,
    waiver, exempt, exception) every row added to any list.
Not caught: an allow list kept in a format not named here, a list kept in plain text or a document,
and a new crate or file that is simply left out of a check by an existing rule.
Depends on: core.py, Python's tomllib and json.
"""
from __future__ import annotations

import json
import re
import tomllib
from collections import Counter

from core import Change, Finding, norm, rule

LINE_PATTERNS = [
    (re.compile(r"^\s*#!?\[\s*allow\s*\("), "a Rust lint allowed"),
    (re.compile(r"eslint-disable|@ts-ignore|@ts-nocheck"), "a JavaScript check switched off"),
    (re.compile(r"#\s*(noqa|type:\s*ignore|nosec|pylint:\s*disable)"), "a Python check switched off"),
    (re.compile(r"\|\|\s*true\b|\bset \+e\b|--cap-lints|\s-A\s+(warnings|clippy::|unused|dead_code)"), "a failing step let through"),
]
LINE_EXTS ={"rs", "js", "mjs", "cjs", "ts", "py", "sh", "yml", "yaml", "toml"}
LISTS_ADD = re.compile(r"^(allow|ignore|skip|skip-tree|exceptions|allow-.*|allowed-.*)$")
LISTS_REMOVE = re.compile(r"^(deny|disallowed-.*|forbid-.*)$")
LEVELS = {"unmaintained", "yanked", "vulnerability", "wildcards", "multiple-versions", "unknown-registry", "unknown-git"}
RANK = {"deny": 2, "warn": 1, "allow": 0}
JSON_KEY = re.compile(r"allow|ignore|exempt|exception|skip|waive|interim|known", re.IGNORECASE)
REGISTER_FILE = re.compile(r"(interim|register|allow|ignore|waiver|exempt|exception)", re.IGNORECASE)


def _entries(value) -> Counter:
    items = value if isinstance(value, list) else list(value) if isinstance(value, dict) else [value]
    return Counter(json.dumps(i, sort_keys=True, default=str) for i in items)


def _walk(doc, path=()):
    """Every key of every table, with its path. Lists are not entered: a list is compared as a whole set of rows."""
    if isinstance(doc, dict):
        for key, value in doc.items():
            yield path + (str(key),), value
            yield from _walk(value, path + (str(key),))


def _structured(change: Change, load, register: bool):
    toml = load is _toml
    old_map, new_map = dict(_walk(load(change.old or ""))), dict(_walk(load(change.new or "")))
    out: list[Finding] = []

    def gained(path, value):
        before = old_map.get(path)
        for item in (_entries(value) - _entries(before if before is not None else [])).elements():
            out.append(Finding("allow-grown", change.path, None, f"`{'.'.join(path)}` gained {item[:160]}"))

    for path, value in new_map.items():
        key = path[-1]
        named = LISTS_ADD.match(key) if toml else JSON_KEY.search(key)
        if (named and isinstance(value, (list, dict))) or (register and isinstance(value, list)):
            gained(path, value)
        before = old_map.get(path)
        if toml and key in LEVELS and isinstance(before, str) and isinstance(value, str):
            if RANK.get(value, 2) < RANK.get(before, 2):
                out.append(Finding("allow-grown", change.path, None, f"`{'.'.join(path)}` went from `{before}` to `{value}`"))
    if toml:
        for path, value in old_map.items():
            if LISTS_REMOVE.match(path[-1]) and isinstance(value, list):
                for item in (_entries(value) - _entries(new_map.get(path, []))).elements():
                    out.append(Finding("allow-grown", change.path, None, f"`{'.'.join(path)}` lost {item[:160]}"))
    return out


def _toml(text: str):
    return tomllib.loads(text)


def _json(text: str):
    return json.loads(text) if text.strip() else {}


def _hits(text: str, test_file: bool):
    """(line, what, statement) for each line that switches a check off. A Rust allow is read to its closing bracket."""
    lines = text.splitlines()
    for number, line in enumerate(lines, 1):
        flat = norm(line)
        if flat.startswith(("//", "* ", "/*")) or (flat.startswith("#") and not flat.startswith(("#[", "#!["))):
            continue  # a comment line
        for index, (pattern, what) in enumerate(LINE_PATTERNS):
            if not pattern.search(line):
                continue
            if index == 0:
                if test_file:
                    break  # lint attributes in test code loosen a lint, not a test: not reported
                flat = norm(" ".join(lines[number - 1:number + 8]))
                flat = flat[: flat.find(")]") + 2] if ")]" in flat else flat
            yield number, what, flat
            break


@rule("allow-list", "An allow list, ignore list or lint exception grew")
def check(change: Change):
    if change.new is None or change.is_fixture:
        return []
    out: list[Finding] = []
    if change.ext in LINE_EXTS:
        had = Counter(flat for _, _, flat in _hits(change.old or "", change.is_test_path))
        rust_allows: list[tuple[int, str]] = []
        for number, what, flat in _hits(change.new, change.is_test_path):
            if had[flat] > 0:
                had[flat] -= 1
            elif what.startswith("a Rust lint"):
                rust_allows.append((number, flat))
            else:
                out.append(Finding("allow-grown", change.path, number, f"{what}: `{flat[:140]}`"))
        if rust_allows:  # one finding for a file, so a large change stays readable
            lints = sorted({m for _, flat in rust_allows for m in re.findall(r"(?:clippy::)?(\w+)(?=[,)\s])", flat.split("(", 1)[1].split("reason")[0])})
            out.append(Finding("allow-grown", change.path, rust_allows[0][0], f"{len(rust_allows)} Rust lint allowance(s) added: {', '.join(lints)[:160]}"))
    try:
        if change.ext == "toml":
            out += _structured(change, _toml, False)
        elif change.ext == "json":
            out += _structured(change, _json, bool(REGISTER_FILE.search(change.path.rsplit("/", 1)[-1])))
    except (tomllib.TOMLDecodeError, ValueError) as why:
        out.append(Finding("unreadable", change.path, None, f"could not be read as data ({why}); a person must read it"))
    return out
