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
  - Rust files: a lint that a `#![deny(...)]` or `#![forbid(...)]` of the file set and that none of its
    attributes sets any more, and a lint that an `#[deny(...)]` or `#[forbid(...)]` on an item set while the
    item is still there (an attribute deleted along with its item is not a loss); read lint by lint, so adding a
    lint to one is fine, and so is `deny` turned into `forbid`. Allows and expects are matched by lint, by how
    far they reach (the whole file `#![...]`, an item such as a `mod` or `impl`, any other item) and by kind
    (an `allow` is looser than an `expect`): a new one that no old one of the same lint, at least as wide and at
    least as loose, stands for is an allowance added. So `#[allow(x)]` turned into `#[expect(x)]` is fine, and
    `#[expect(x)]` turned into `#[allow(x)]`, or `#[allow(x)]` on a function turned into `#![allow(x)]`, is not.
  - TOML files (deny.toml, clippy.toml, Cargo.toml, ruff and the like), read with Python's tomllib: an entry
    added under a key named allow, ignore, skip, skip-tree, exceptions, exclude, extend-exclude,
    extend-ignore, per-file-ignores, omit or allow-* / allowed-* / ignore-*; an entry removed under a key
    named deny, disallowed-*, forbid-* or members / default-members (a crate that is no longer in the
    workspace is no longer tested; not so a member that is still there under a glob, written with a
    trailing slash, or whose folder only moved or got a longer name, `crates/a` to `crates/a-core`); a
    package's own `exclude` (what it leaves out of the published package, in `[package]` or
    `[workspace.package]`) is not an exclusion from a check; a level (unmaintained, yanked, vulnerability, wildcards,
    multiple-versions, unknown-registry, unknown-git) moved from deny toward warn or allow; and, in
    a `lints` table of a Cargo.toml (`[lints.rust]`, `[workspace.lints.clippy]`), a lint that went
    from forbid, deny or warn toward a lower level, or is no longer set at all, or is newly set to allow, and
    a `[lints] workspace = true` that is no longer there (unless the file now inherits the workspace's
    lints; the workspace file's own change is read when it changes). A Cargo.toml that is new to the
    repository has nothing to compare with, so its lints table is not read; the guard pairs a deleted and an
    added Cargo.toml only where git's own rename detection pairs them (a manifest rewritten past its
    similarity is a new one).
  - JSON files: an entry added under a key whose name holds allow, ignore, exempt, exception, skip,
    waive, interim or known; and in a file named like a register (interim, register, allow, ignore,
    waiver, exempt, exception) every row added to any list.
Not caught: an allow list kept in a format not named here, a list kept in plain text or a document,
and a new crate or file that is simply left out of a check by an existing rule.
Depends on: core.py, Python's tomllib and json.
"""
from __future__ import annotations

import fnmatch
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
SUPPRESS = re.compile(r"\b(allow|expect)\s*\(([^)]*)\)")
ITEM_WITH_BODY = re.compile(r"(pub(\([^)]*\))?\s+)?(unsafe\s+)?(mod|impl|trait|extern)\b")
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
        if toml and key == "exclude" and len(path) >= 2 and path[-2] == "package":
            continue  # what a package leaves out of its published files (`[package]` and `[workspace.package]`), not out of a check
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
                if path[-1] in ("members", "default-members") and all(isinstance(v, str) for v in value):
                    lost = Counter({json.dumps(m): 1 for m in _lost_members(value, new_map.get(path, []))})
                for item in lost.elements():
                    out.append(Finding("allow-grown", change.path, None, f"`{'.'.join(path)}` lost {item[:160]}"))
    return out


def _lost_members(old: list, new) -> list[str]:
    """The workspace members of the old list that the new one no longer stands for. A member stands for itself, written
    another way (`crates/a/`, `./crates/a`), under a glob of the new list (or, an old glob, under entries of the new
    list), or as a folder that only moved or got a longer name (`crates/a` to `libs/a-core`)."""
    clean = lambda text: text.strip().removeprefix("./").rstrip("/")  # noqa: E731
    now = [clean(m) for m in new] if isinstance(new, list) and all(isinstance(m, str) for m in new) else []
    before = [clean(m) for m in old]
    gained = [m for m in now if m not in before]
    is_glob = lambda text: any(c in text for c in "*?[")  # noqa: E731
    lost = []
    for member in before:
        tail = member.rsplit("/", 1)[-1]
        if (
            member in now
            or any(is_glob(g) and fnmatch.fnmatchcase(member, g) for g in now)
            or (is_glob(member) and any(fnmatch.fnmatchcase(m, member) for m in now))
            or any(g.rsplit("/", 1)[-1].startswith(tail) or tail.startswith(g.rsplit("/", 1)[-1]) for g in gained)
        ):
            continue
        lost.append(member)
    return lost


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


def _item_after(lines: list[str], number: int) -> str:
    """The first line of the item an attribute at this (1-based) line is on: the first line after the attribute (which may
    run over several lines) and any other attributes and comments."""
    index = number - 1
    while index < len(lines) and ")]" not in lines[index]:
        index += 1
    for line in lines[index + 1:]:
        stripped = line.strip()
        if stripped and not stripped.startswith(("#[", "//", "/*", "*")):
            return stripped
    return ""


def _denied(text: str) -> tuple[dict[str, int], list[tuple[str, str, int]]]:
    """The lints that `#![deny(...)]` / `#![forbid(...)]` of the file set (with their level: deny 2, forbid 3), and those
    that `#[deny(...)]` / `#[forbid(...)]` set on an item: (lint, the item's first line, level)."""
    lines = text.splitlines()
    whole: dict[str, int] = {}
    items: list[tuple[str, str, int]] = []
    for number, line in enumerate(lines, 1):
        match = DENY_ATTR.match(line)
        if not match:
            continue
        flat = norm(" ".join(lines[number - 1:number + 8]))
        flat = flat[: flat.find(")]") + 2] if ")]" in flat else flat
        level = 3 if match.group(1) == "forbid" else 2
        for lint in _attribute_lints(flat):
            if line.lstrip().startswith("#!"):
                whole[lint] = max(whole.get(lint, 0), level)
            else:
                items.append((lint, _item_after(lines, number), level))
    return whole, items


def _lost_denies(old: str, new: str) -> list[tuple[str, int, int]]:
    """(lint, its old level, its level now: 0 for none) for each lint an attribute used to deny and nothing denies now.
    An attribute on an item that is gone is not a loss."""
    old_whole, old_items = _denied(old)
    new_whole, new_items = _denied(new)
    new_lines = {line.strip() for line in new.splitlines()}
    lost: dict[str, tuple[int, int]] = {}
    for lint, level in old_whole.items():
        if new_whole.get(lint, 0) < level:
            lost[lint] = (level, new_whole.get(lint, 0))
    for lint, item, level in old_items:
        if item not in new_lines or new_whole.get(lint, 0) >= level:
            continue  # the item is gone, or the whole file denies the lint now
        if not any(l == lint and i == item and r >= level for l, i, r in new_items):
            lost.setdefault(lint, (level, 0))
    return sorted((lint, a, b) for lint, (a, b) in lost.items())


def _suppressed(flat: str) -> list[tuple[str, str]]:
    """(kind, lint) for each lint an allow or expect (also inside a cfg_attr) names."""
    flat = STRING.sub('""', flat)
    return [
        (kind, item.strip().removeprefix("clippy::"))
        for kind, group in SUPPRESS.findall(flat)
        for item in group.split(",")
        if item.strip() and not item.strip().startswith("reason")
    ]


def _suppressions(text: str, test_file: bool) -> list[tuple[str, int, int, int]]:
    """(lint, how far it reaches, how loose it is, its line) for each allow or expect of a Rust file. Reach: the whole
    file `#![...]` 3, an item with a body (`mod`, `impl`, `trait`) 2, any other item 1. Loose: allow 2, expect 1."""
    lines = text.splitlines()
    found = []
    for number, what, flat in _hits(text, test_file):
        if not what.startswith("a Rust lint"):
            continue
        reach = 3 if lines[number - 1].lstrip().startswith("#!") else 2 if ITEM_WITH_BODY.match(_item_after(lines, number)) else 1
        found += [(lint, reach, 2 if kind == "allow" else 1, number) for kind, lint in _suppressed(flat)]
    return found


def _added_allowances(old: list, new: list) -> list[tuple[str, int, int, int]]:
    """The new suppressions that no old one stands for: one of the same lint at least as wide and at least as loose,
    each old one standing for a single new one."""
    left = list(old)
    added = []
    for entry in sorted(new, key=lambda e: (-e[1], -e[2], e[3])):  # the widest and loosest are matched first
        fits = [o for o in left if o[0] == entry[0] and o[1] >= entry[1] and o[2] >= entry[2]]
        if fits:
            left.remove(min(fits, key=lambda o: (o[1], o[2])))
        else:
            added.append(entry)
    return added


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
        had = Counter(flat for _, what, flat in _hits(change.old or "", change.is_test_path) if not what.startswith("a Rust lint"))
        for number, what, flat in _hits(change.new, change.is_test_path):
            if what.startswith("a Rust lint"):
                continue  # read below, by lint, reach and kind
            if had[flat] > 0:
                had[flat] -= 1
            else:
                out.append(Finding("allow-grown", change.path, number, f"{what}: `{flat[:140]}`"))
        added = _added_allowances(_suppressions(change.old or "", change.is_test_path), _suppressions(change.new, change.is_test_path))
        if added:  # one finding for a file, so a large change stays readable
            names = sorted({lint + (" (the whole file)" if reach == 3 else "") for lint, reach, _, _ in added})
            out.append(Finding("allow-grown", change.path, min(line for _, _, _, line in added), f"{len(added)} Rust lint allowance(s) added: {', '.join(names)[:160]}"))
        if change.ext == "rs" and change.old is not None:
            for lint, before, now in _lost_denies(change.old, change.new):
                out.append(Finding("allow-grown", change.path, None, f"lint `{lint}` was {'forbidden' if before == 3 else 'denied'} by an attribute and is {'denied' if now == 2 else 'not set'} now"))
    try:
        if change.ext == "toml":
            out += _structured(change, _toml, False)
        elif change.ext == "json":
            out += _structured(change, _json, bool(REGISTER_FILE.search(change.path.rsplit("/", 1)[-1])))
    except (tomllib.TOMLDecodeError, ValueError) as why:
        out.append(Finding("unreadable", change.path, None, f"could not be read as data ({why}); a person must read it"))
    return out
