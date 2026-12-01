"""Finds an allow list, ignore list or lint exception that grew, or a ban or deny level that got looser.

Four readings:
  - Added lines that switch a check off: Rust `#[allow(...)]`, `#![allow(...)]`, `#[expect(...)]` and
    `#[cfg_attr(..., allow(...))]`; `eslint-disable`, `@ts-ignore`, `@ts-nocheck`, `@ts-expect-error`;
    Python `# noqa`, `# type: ignore`, `# nosec`, `# pylint: disable`, `# pyright: ignore`, `# mypy: ignore-errors`;
    code left out of coverage (`# pragma: no cover`, `istanbul ignore`, `c8 ignore`, `LCOV_EXCL`,
    `coverage(off)`); code left out of a format or lint check (`#[rustfmt::skip]`, `# fmt: off`,
    `prettier-ignore`, `# isort: skip`, `nolint`); in a script or workflow `|| true`, `set +e`,
    `--cap-lints`, `-A warnings` and `-A clippy::...`, `--allow clippy::...`. These directives are read in
    comment lines too (an `// eslint-disable-next-line` is a comment line), in any file; the Rust allow and the
    script ones are not, so prose about them is not a finding; a Rust attribute word (`coverage(off)`,
    `rustfmt::skip`) in a comment of a YAML or TOML file is prose and is not either. A line that is only moved inside its file is not
    added. A Rust allow in a test file is not reported (it loosens a lint, not a test; the repository gives
    test code such exemptions as a rule); in other files all the allows of one file are one finding.
  - Rust files: a lint that a `#![deny(...)]` or `#![forbid(...)]` of the file set and that none of its
    attributes sets any more, and a lint that an `#[deny(...)]` or `#[forbid(...)]` on an item set while the
    item is still there (an attribute deleted along with its item is not a loss); read lint by lint, so adding a
    lint to one is fine, and so is `deny` turned into `forbid`.
  - Rust allows: each `#[allow(...)]`, `#![allow(...)]`, `#[cfg_attr(..., allow(...))]`, and each `#[expect(...)]`
    (also inside a cfg_attr) that gives no `reason = "..."`, whose text is not in the old file (one finding for the
    file, counting them). An `#[expect(.., reason = "...")]` is this repository's own pattern and is not reported (an empty reason is not a
    reason, and nor is a `reason` in a cfg_attr condition). An
    attribute that is only moved is not new. The one exception, whose test is exact: an `#[allow(x)]` of the old file
    that became `#[expect(x)]` of the same lint on the same item, the item being named by its own line and the
    `mod`, `impl`, `trait` or `fn` lines that enclose it (an expect is stricter: it fails when the lint no longer fires). An attribute whose text is
    in the old file too but that now reaches further (on a `mod`, `impl` or `trait` where it was on a function) is
    a new allowance as well.
  - TOML files (deny.toml, clippy.toml, Cargo.toml, ruff and the like), read with Python's tomllib: an entry
    added under a key named allow, ignore, skip, skip-tree, exceptions, exclude, extend-exclude,
    extend-ignore, per-file-ignores, omit or allow-* / allowed-* / ignore-*; an entry removed under a key
    named deny, disallowed-*, forbid-* or members / default-members (a crate that is no longer in the
    workspace is no longer tested; the exceptions, exact: the same path written with a trailing slash or a
    leading `./`, and a member that a glob of the new list matches, `crates/a` under `crates/*`, where `*` stops at a `/`); a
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
    (re.compile(r"^\s*#!?\[\s*(?:allow|expect)\s*\(|^\s*#!?\[\s*cfg_attr\s*\(.*\b(?:allow|expect)\s*\("), "a Rust lint allowed", False),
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
ITEM_WITH_BODY = re.compile(r"(pub(\([^)]*\))?\s+)?(unsafe\s+)?(mod|impl|trait|extern)\b")
SUPPRESS = re.compile(r"\b(allow|expect)\s*\(([^)]*)\)")
STRING = re.compile(r'"(?:[^"\\]|\\.)*"')
# A directive in a comment line (`# noqa`, `// eslint-disable-next-line`, `# pragma: no cover`) is read in any file. The one
# exception: a Rust attribute word (`coverage(off)`, `rustfmt::skip`) in a comment of a YAML or TOML file can only be prose.
PROSE_EXTS = {"yml", "yaml", "toml"}
RUST_ATTRIBUTE_WORDS = re.compile(r"coverage\(off\)|rustfmt::skip")
EXPECT_ARGS = re.compile(r'\bexpect\s*\(((?:"(?:[^"\\]|\\.)*"|[^)"])*)\)')
REASON = re.compile(r'\breason\s*=\s*"((?:[^"\\]|\\.)*)"')
SCOPE_LINE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(?:async\s+)?(?:mod|impl|trait|fn|struct|enum)\b")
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


def _glob_match(path: str, pattern: str) -> bool:
    """Does a workspace glob match a path? As cargo's does: each `/`-separated part against its own part (`*` stops at a `/`)."""
    parts, globs = path.split("/"), pattern.split("/")
    return len(parts) == len(globs) and all(fnmatch.fnmatchcase(p, g) for p, g in zip(parts, globs))


def _lost_members(old: list, new) -> list[str]:
    """The workspace members of the old list that the new one no longer stands for. A member stands for itself, written
    with a trailing slash or a leading `./` (the same path), or when a glob of the new list matches it. Nothing else does:
    a folder that moved or got another name is a member lost until the diff says otherwise."""
    clean = lambda text: text.strip().removeprefix("./").rstrip("/")  # noqa: E731
    now = [clean(m) for m in new] if isinstance(new, list) and all(isinstance(m, str) for m in new) else []
    is_glob = lambda text: any(c in text for c in "*?[")  # noqa: E731
    return [m for m in map(clean, old) if m not in now and not any(is_glob(g) and _glob_match(m, g) for g in now)]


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


def _item_id(lines: list[str], number: int) -> tuple[tuple[str, ...], str]:
    """The item an attribute at this (1-based) line is on, by itself: its first line, and the `mod`, `impl`, `trait` and
    `fn` lines (outermost first) that enclose the attribute."""
    indent = len(lines[number - 1]) - len(lines[number - 1].lstrip())
    path: list[str] = []
    for line in reversed(lines[: number - 1]):
        if not line.strip():
            continue
        depth = len(line) - len(line.lstrip())
        if depth < indent and SCOPE_LINE.match(line):
            path.append(line.strip())
            indent = depth
        if indent == 0:
            break
    return tuple(reversed(path)), _item_after(lines, number)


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


def _reach(lines: list[str], number: int) -> int:
    """How far an attribute at this (1-based) line reaches: the whole file `#![...]` 3, an item with a body (`mod`,
    `impl`, `trait`) 2, any other item 1."""
    if lines[number - 1].lstrip().startswith("#!"):
        return 3
    return 2 if ITEM_WITH_BODY.match(_item_after(lines, number)) else 1


def _lint_names(flat: str) -> list[str]:
    """The lints an allow or expect attribute names, for the report (the same word may be named in a cfg_attr)."""
    flat = STRING.sub('""', flat)
    inside = [g for _, g in SUPPRESS.findall(flat)] or [flat.split("(", 1)[1].split("reason")[0]]
    return sorted({m for group in inside for m in re.findall(r"(?:clippy::)?(\w+)(?=[,)\s]|$)", group)})


def _expect_gives_reason(flat: str) -> bool:
    """Does the `expect(...)` of this attribute give `reason = "..."` with something in it (not an empty string, and not a
    `reason` of a cfg_attr condition around it)?"""
    found = EXPECT_ARGS.search(flat)
    reason = REASON.search(found.group(1)) if found else None
    return bool(reason and reason.group(1).strip())


def _hits(text: str, test_file: bool, ext: str = ""):
    """(line, what, statement) for each line that switches a check off. A Rust allow is read to its closing bracket."""
    lines = text.splitlines()
    for number, line in enumerate(lines, 1):
        flat = norm(line)
        comment = flat.startswith(("//", "* ", "/*")) or (flat.startswith("#") and not flat.startswith(("#[", "#![")))
        for index, (pattern, what, in_comments) in enumerate(LINE_PATTERNS):
            seen = RUST_ATTRIBUTE_WORDS.sub("", line) if comment and ext in PROSE_EXTS else line
            if (comment and not in_comments) or not pattern.search(seen):
                continue
            if index == 0:
                if test_file:
                    break  # lint attributes in test code loosen a lint, not a test: not reported
                flat = norm(" ".join(lines[number - 1:number + 8]))
                flat = flat[: flat.find(")]") + 2] if ")]" in flat else flat
                if re.search(r"\bexpect\s*\(", flat) and not re.search(r"\ballow\s*\(", flat) and _expect_gives_reason(flat):
                    break  # an expect that gives its reason: the repository's own pattern
            yield number, what, flat
            break


@rule("allow-list", "An allow list, ignore list or lint exception grew")
def check(change: Change):
    if change.new is None or change.is_fixture:
        return []
    out: list[Finding] = []
    if change.ext in LINE_EXTS:
        old_hits = list(_hits(change.old or "", change.is_test_path, change.ext))
        old_lines, new_lines = (change.old or "").splitlines(), change.new.splitlines()
        had = Counter(flat for _, _, flat in old_hits)
        old_reach = Counter((flat, _reach(old_lines, number)) for number, what, flat in old_hits if what.startswith("a Rust lint"))
        # an allow of the old file, by its text and the item it is on: what an `expect` of the same lint may stand for
        allowed_on = Counter((flat, _item_id(old_lines, number)) for number, what, flat in old_hits if what.startswith("a Rust lint"))
        rust_allows: list[tuple[int, str]] = []
        for number, what, flat in _hits(change.new, change.is_test_path, change.ext):
            if had[flat] > 0:
                had[flat] -= 1
                if what.startswith("a Rust lint"):
                    reach = _reach(new_lines, number)
                    if old_reach[(flat, reach)] > 0:
                        old_reach[(flat, reach)] -= 1
                    elif any(n > 0 and f == flat and r < reach for (f, r), n in old_reach.items()):
                        rust_allows.append((number, flat))  # the same attribute, now reaching further
                continue
            if what.startswith("a Rust lint"):
                twin = (re.sub(r"\bexpect\(", "allow(", flat, count=1), _item_id(new_lines, number))
                if twin[0] != flat and allowed_on[twin] > 0:
                    allowed_on[twin] -= 1  # the exception: an allow turned into an expect of the same lint on the same item
                    continue
                rust_allows.append((number, flat))
            else:
                out.append(Finding("allow-grown", change.path, number, f"{what}: `{flat[:140]}`"))
        if rust_allows:  # one finding for a file, so a large change stays readable
            lints = sorted({m for _, flat in rust_allows for m in _lint_names(flat)})
            out.append(Finding("allow-grown", change.path, rust_allows[0][0], f"{len(rust_allows)} Rust lint allowance(s) added: {', '.join(lints)[:160]}"))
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
