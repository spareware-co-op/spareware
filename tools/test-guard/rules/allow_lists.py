"""Finds an allow list, ignore list or lint exception that grew, or a ban or deny level that got looser.

Four readings:
  - Added lines that switch a check off: Rust `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]` and
    `#[cfg_attr(..., allow(...))]`; `eslint-disable`, `@ts-ignore`, `@ts-nocheck`, `@ts-expect-error`;
    Python `# noqa`, `# type: ignore`, `# nosec`, `# pylint: disable`, `# pyright: ignore`, `# mypy: ignore-errors`;
    code left out of coverage (`# pragma: no cover`, `istanbul ignore`, `c8 ignore`, `LCOV_EXCL`,
    `coverage(off)`); code left out of a format or lint check (`#[rustfmt::skip]`, `# fmt: off`,
    `prettier-ignore`, `# isort: skip`, `nolint`); in a script or workflow `|| true`, `set +e`,
    `--cap-lints`, `-A warnings` and `-A clippy::...`, `--allow clippy::...`. These directives are read in
    comment lines too (an `// eslint-disable-next-line` is a comment line); the Rust allow and the script
    ones are not, so prose about them is not a finding. A line that is only moved inside its file is not
    added. A Rust allow in a test file is not reported (it loosens a lint, not a test; the repository gives
    test code such exemptions as a rule); in other files all the allows of one file are one finding.
  - Rust files: a `#[deny(...)]`, `#![deny(...)]`, `#[forbid(...)]` or `#![forbid(...)]` attribute that was
    there and is not any more (a lint no longer fails the build).
  - TOML files (deny.toml, clippy.toml, Cargo.toml, ruff and the like), read with Python's tomllib: an entry
    added under a key named allow, ignore, skip, skip-tree, exceptions, exclude, extend-exclude,
    extend-ignore, per-file-ignores, omit or allow-* / allowed-* / ignore-*; an entry removed under a key
    named deny, disallowed-*, forbid-*, members or default-members (a crate that is no longer in the
    workspace is no longer tested); a level (unmaintained, yanked, vulnerability, wildcards,
    multiple-versions, unknown-registry, unknown-git) moved from deny toward warn or allow; and, in
    a `lints` table of a Cargo.toml that already existed (`[lints.rust]`, `[workspace.lints.clippy]`), a lint
    that went from forbid or deny toward warn or allow, or is newly set to allow (a new Cargo.toml has
    nothing to compare with, so its lints table is not read).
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

# (pattern, what it is, read in a comment line too). A directive that lives in a comment (`// eslint-disable-next-line`,
# `# pylint: disable=x` on its own line) is read there; a statement (`#[allow]`, `|| true`) is not read in prose.
LINE_PATTERNS = [
    (re.compile(r"^\s*#!?\[\s*(?:allow|expect)\s*\(|^\s*#!?\[\s*cfg_attr\s*\(.*\ballow\s*\("), "a Rust lint allowed", False),
    (re.compile(r"eslint-disable|@ts-ignore|@ts-nocheck|@ts-expect-error"), "a JavaScript check switched off", True),
    (
        re.compile(r"#\s*(noqa|type:\s*ignore|nosec|pylint:\s*disable|pyright:\s*ignore|mypy:\s*ignore-errors)"),
        "a Python check switched off",
        True,
    ),
    (
        re.compile(r"\|\|\s*true\b|\bset \+e\b|--cap-lints|\s-A\s+(warnings|clippy::|unused|dead_code)|--allow[ =](warnings|clippy::|unused|dead_code)"),
        "a failing step let through",
        False,
    ),
    (re.compile(r"pragma:\s*no\s*cover|istanbul\s+ignore|\b[cv]8\s+ignore|LCOV_EXCL|coverage\(off\)"), "code left out of coverage", True),
    (
        re.compile(r"rustfmt::skip|#\s*fmt:\s*(?:off|skip)|prettier-ignore|#\s*isort:\s*skip|[/#]\s*nolint\b"),
        "code left out of a format or lint check",
        True,
    ),
]
DENY_ATTR = re.compile(r"^\s*#!?\[\s*(?:deny|forbid)\s*\(")
LINE_EXTS ={"rs", "js", "mjs", "cjs", "ts", "py", "sh", "yml", "yaml", "toml"}
LISTS_ADD = re.compile(
    r"^(allow|ignore|skip|skip-tree|exceptions|exclude|extend-exclude|extend-ignore|per-file-ignores|omit|allow-.*|allowed-.*|ignore-.*)$"
)
LISTS_REMOVE = re.compile(r"^(deny|disallowed-.*|forbid-.*|members|default-members)$")
LINT_RANK = {"forbid": 3, "deny": 2, "warn": 1, "allow": 0}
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
        for path, value in new_map.items():
            if change.old is None:
                break  # a new Cargo.toml has no earlier level to compare with (new crates copy the house table)
            if "lints" not in path[:-1] or not isinstance(value, str) or value not in LINT_RANK:
                continue
            lint = path[:-1] if path[-1] == "level" else path  # `x = "deny"` and `x = { level = "deny" }`
            before = _lint_level(old_map, lint)
            if before is not None and LINT_RANK[value] < LINT_RANK[before]:
                out.append(Finding("allow-grown", change.path, None, f"lint `{'.'.join(lint)}` went from `{before}` to `{value}`"))
            elif before is None and value == "allow":
                out.append(Finding("allow-grown", change.path, None, f"lint `{'.'.join(lint)}` is newly set to `allow`"))
        for path, value in old_map.items():
            if LISTS_REMOVE.match(path[-1]) and isinstance(value, list):
                for item in (_entries(value) - _entries(new_map.get(path, []))).elements():
                    out.append(Finding("allow-grown", change.path, None, f"`{'.'.join(path)}` lost {item[:160]}"))
    return out


def _lint_level(table: dict, lint: tuple) -> str | None:
    """The level a Cargo.toml lints table gives a lint, written `x = "deny"` or `x = { level = "deny" }`."""
    value = table.get(lint)
    value = table.get(lint + ("level",)) if not isinstance(value, str) else value
    return value if isinstance(value, str) and value in LINT_RANK else None


def _toml(text: str):
    return tomllib.loads(text)


def _json(text: str):
    return json.loads(text) if text.strip() else {}


def _denies(text: str) -> Counter:
    """The `#[deny(...)]` and `#[forbid(...)]` attributes of a Rust file (each read to its closing bracket), counted."""
    lines = text.splitlines()
    found: Counter = Counter()
    for number, line in enumerate(lines):
        if DENY_ATTR.match(line):
            flat = norm(" ".join(lines[number:number + 8]))
            found[flat[: flat.find(")]") + 2] if ")]" in flat else flat] += 1
    return found


def _hits(text: str, test_file: bool):
    """(line, what, statement) for each line that switches a check off. A Rust allow is read to its closing bracket."""
    lines = text.splitlines()
    for number, line in enumerate(lines, 1):
        flat = norm(line)
        comment = flat.startswith(("//", "* ", "/*")) or (flat.startswith("#") and not flat.startswith(("#[", "#![")))
        for index, (pattern, what, in_comments) in enumerate(LINE_PATTERNS):
            if (comment and not in_comments) or not pattern.search(line):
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
        if change.ext == "rs" and change.old is not None:
            for text in (_denies(change.old) - _denies(change.new)).elements():
                out.append(Finding("allow-grown", change.path, None, f"a Rust deny or forbid attribute was removed: `{text[:140]}`"))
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
