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
  - Rust files: a lint that a `#[deny(...)]`, `#![deny(...)]`, `#[forbid(...)]` or `#![forbid(...)]` attribute
    set and that no attribute of the file sets any more (read lint by lint, so adding a lint to one is
    fine, and so is `deny` turned into `forbid`). Allows and expects are counted by lint too, so turning
    `#[allow(x)]` into `#[expect(x)]` (which is stricter) is not a new allowance.
  - TOML files (deny.toml, clippy.toml, Cargo.toml, ruff and the like), read with Python's tomllib: an entry
    added under a key named allow, ignore, skip, skip-tree, exceptions, exclude, extend-exclude,
    extend-ignore, per-file-ignores, omit or allow-* / allowed-* / ignore-*; an entry removed under a key
    named deny, disallowed-*, forbid-* or members / default-members (a crate that is no longer in the
    workspace is no longer tested; a member whose folder only moved, the last part of its path being the
    same, is not one); a package's own `exclude` (what it leaves out of the published package) is not an
    exclusion from a check; a level (unmaintained, yanked, vulnerability, wildcards,
    multiple-versions, unknown-registry, unknown-git) moved from deny toward warn or allow; and, in
    a `lints` table of a Cargo.toml (`[lints.rust]`, `[workspace.lints.clippy]`), a lint that went
    from forbid, deny or warn toward a lower level, or is no longer set at all, or is newly set to allow, and
    a `[lints] workspace = true` that is no longer there (unless the file now inherits the workspace's
    lints; the workspace file's own change is read when it changes). A Cargo.toml that is new to the
    repository has nothing to compare with, so its lints table is not read; the guard pairs a deleted and an
    added Cargo.toml (when git's own rename detection did not) so that a manifest moved to a new place is
    compared with what it was.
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
DENY_ATTR = re.compile(r"^\s*#!?\[\s*(deny|forbid)\s*\(")
SUPPRESS = re.compile(r"\b(?:allow|expect)\s*\(([^)]*)\)")
STRING = re.compile(r'"(?:[^"\\]|\\.)*"')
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
        if toml and path == ("package", "exclude"):
            continue  # what a package leaves out of its published files, not out of a check
        if (named and isinstance(value, (list, dict))) or (register and isinstance(value, list)):
            gained(path, value)
        before = old_map.get(path)
        if toml and key in LEVELS and isinstance(before, str) and isinstance(value, str):
            if RANK.get(value, 2) < RANK.get(before, 2):
                out.append(Finding("allow-grown", change.path, None, f"`{'.'.join(path)}` went from `{before}` to `{value}`"))
    if toml:
        if change.old is not None:  # a Cargo.toml that is new to the repository has no earlier level to compare with
            out += _lint_changes(change.path, old_map, new_map)
        for path, value in old_map.items():
            if LISTS_REMOVE.match(path[-1]) and isinstance(value, list):
                lost = _entries(value) - _entries(new_map.get(path, []))
                if path[-1] in ("members", "default-members"):  # a member whose folder moved (same last part) is still a member
                    moved = {i.rsplit("/", 1)[-1].strip('"') for i in (_entries(new_map.get(path, [])) - _entries(value)).elements()}
                    lost = Counter({i: n for i, n in lost.items() if i.rsplit("/", 1)[-1].strip('"') not in moved})
                for item in lost.elements():
                    out.append(Finding("allow-grown", change.path, None, f"`{'.'.join(path)}` lost {item[:160]}"))
    return out


def _lint_levels(table: dict) -> dict[tuple, str]:
    """Every lint of every `lints` table (`[lints.rust]`, `[workspace.lints.clippy]`) with its level, a workspace table keyed like a package's."""
    levels: dict[tuple, str] = {}
    for path, value in table.items():
        if "lints" not in path[:-1] or not isinstance(value, str) or value not in LINT_RANK:
            continue
        lint = path[:-1] if path[-1] == "level" else path  # `x = "deny"` and `x = { level = "deny" }`
        levels[lint[1:] if lint[0] == "workspace" else lint] = value
    return levels


def _lint_changes(where: str, old_map: dict, new_map: dict) -> list[Finding]:
    old, new = _lint_levels(old_map), _lint_levels(new_map)
    inherits = new_map.get(("lints", "workspace")) is True
    out: list[Finding] = []

    def say(what: str) -> None:
        out.append(Finding("allow-grown", where, None, what))

    for lint, level in new.items():
        name = ".".join(lint)
        if lint in old and LINT_RANK[level] < LINT_RANK[old[lint]]:
            say(f"lint `{name}` went from `{old[lint]}` to `{level}`")
        elif lint not in old and level == "allow":
            say(f"lint `{name}` is newly set to `allow`")
    if not inherits:
        for lint, level in old.items():
            if lint not in new and LINT_RANK[level] >= 1:
                say(f"lint `{'.'.join(lint)}` was `{level}` and is not set any more")
    if old_map.get(("lints", "workspace")) is True and not inherits:
        say("`[lints] workspace = true` is gone: the crate no longer takes the workspace's lints")
    return out


def _toml(text: str):
    return tomllib.loads(text)


def _json(text: str):
    return json.loads(text) if text.strip() else {}


def _attribute_lints(flat: str) -> list[str]:
    """The lints an attribute names inside its first brackets (`reason = "..."` is not one)."""
    inside = STRING.sub('""', flat).split("(", 1)[-1]
    return [item.strip() for item in inside.rsplit(")]", 1)[0].split(",") if item.strip() and not item.strip().startswith("reason")]


def _denied(text: str) -> dict[str, int]:
    """Each lint a `#[deny(...)]`, `#![deny(...)]`, `#[forbid(...)]` or `#![forbid(...)]` of the file sets, with its level (deny 2, forbid 3)."""
    lines = text.splitlines()
    found: dict[str, int] = {}
    for number, line in enumerate(lines):
        match = DENY_ATTR.match(line)
        if match:
            flat = norm(" ".join(lines[number:number + 8]))
            flat = flat[: flat.find(")]") + 2] if ")]" in flat else flat
            for lint in _attribute_lints(flat):
                found[lint] = max(found.get(lint, 0), 3 if match.group(1) == "forbid" else 2)
    return found


def _suppressed(flat: str) -> list[str]:
    """The lints an allow or expect (also inside a cfg_attr) names."""
    flat = STRING.sub('""', flat)
    names = [item.strip() for group in SUPPRESS.findall(flat) for item in group.split(",") if item.strip() and not item.strip().startswith("reason")]
    return [name.removeprefix("clippy::") for name in names]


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
        old_hits = list(_hits(change.old or "", change.is_test_path))
        had = Counter(flat for _, what, flat in old_hits if not what.startswith("a Rust lint"))
        old_allowed = Counter(lint for _, what, flat in old_hits if what.startswith("a Rust lint") for lint in _suppressed(flat))
        new_allowed: Counter = Counter()
        first_line: dict[str, int] = {}
        for number, what, flat in _hits(change.new, change.is_test_path):
            if what.startswith("a Rust lint"):
                for lint in _suppressed(flat):  # counted by lint, so allow turned into expect (stricter) adds nothing
                    new_allowed[lint] += 1
                    first_line.setdefault(lint, number)
            elif had[flat] > 0:
                had[flat] -= 1
            else:
                out.append(Finding("allow-grown", change.path, number, f"{what}: `{flat[:140]}`"))
        grown = new_allowed - old_allowed
        if grown:  # one finding for a file, so a large change stays readable
            lints = sorted(grown)
            out.append(Finding("allow-grown", change.path, min(first_line[lint] for lint in lints), f"{sum(grown.values())} Rust lint allowance(s) added: {', '.join(lints)[:160]}"))
        if change.ext == "rs" and change.old is not None:
            now = _denied(change.new)
            for lint, level in sorted(_denied(change.old).items()):
                if now.get(lint, 0) < level:
                    out.append(Finding("allow-grown", change.path, None, f"lint `{lint}` was {'forbidden' if level == 3 else 'denied'} by an attribute and is {'denied' if now.get(lint) == 2 else 'not set'} now"))
    try:
        if change.ext == "toml":
            out += _structured(change, _toml, False)
        elif change.ext == "json":
            out += _structured(change, _json, bool(REGISTER_FILE.search(change.path.rsplit("/", 1)[-1])))
    except (tomllib.TOMLDecodeError, ValueError) as why:
        out.append(Finding("unreadable", change.path, None, f"could not be read as data ({why}); a person must read it"))
    return out
