"""Finds a workflow change that lets a pull request through with less checked.

Reads the workflow before and after with PyYAML (MIT; the job installs it at a pinned version if the
runner has none) and compares the two structures, not the text:
  - a workflow file deleted; a job removed; a step removed (a step whose body is unchanged under a new
    name is a rename, not a removal);
  - `continue-on-error` newly true on a job or step;
  - a job or step newly given an `if` (a step that may now be skipped), or an `if` made false;
  - a check command taken out of a step's script (a line with test, clippy, lint, deny, audit, check,
    verify or a test runner's name), or kept with any word or argument of it removed or changed
    (`cargo test --workspace` to `cargo test --lib`, `cargo deny check licenses bans` to
    `cargo deny check bans`, `-D warnings` taken off), or kept with an argument ADDED that makes it run
    less or pass more easily: a filter, an exclusion, a skip, one kind of target, one package, an early
    stop, a retry, a pass when nothing ran (the lists are NARROWING, CONTEXT_FLAGS and the prefixes in
    this file; a few `--ignore-...` arguments that do not narrow anything are named in NEUTRAL_IGNORES,
    so they stay quiet; a flag written in one word (`-knot_x`, `-m"not x"`), with `=`, or in kebab or
    camel case (`--test-path-ignore-patterns`, `--testPathIgnorePatterns`) is the same flag);
    a line is the same command where its first two words are the same; lines continued with a
    backslash are read as one; identical lines are compared as counts (two the same cut to one); the
    flags are read command by command (the words around `|`, `&&` and `;` are other commands, so `grep -E`
    next to a nextest `-E` hides nothing), and inside `bash -c "..."`, `sh -c "..."` and `eval`; a version
    pin that moved (`pytest==8.0` to `pytest==8.1`, `tool@1.2`, `--version 1.2`) is not a word lost, a number
    that went down (`-ge 175`) is;
    an action's own `with:` argument that holds a command (`command`, `args`, `run`...) is read the same
    way as a `run` script;
  - an `env:` variable read as the tool that uses it reads it, by what each STEP that runs that tool ends up
    with (the workflow's, the job's and the step's values together, so moving a variable between those
    levels changes nothing, and moving it down to the one step that runs the tool loses nothing):
    RUSTFLAGS and RUSTDOCFLAGS lint by lint (`-D x` lowered or no longer there, `-A`, `-W`, `--allow`,
    `--warn`, `--cap-lints` newly there); MIRIFLAGS (a leak, borrow, validation or alignment check turned
    off, or a strict flag dropped or its seed range made smaller); NODE_OPTIONS (`--unhandled-rejections`
    made to warn); and a variable named for a test tool (PYTEST_ADDOPTS, JEST_ARGS, CARGO_ARGS, TEST_FLAGS...)
    as the arguments of that tool, with the same narrowing arguments as a script and a widening word lost
    (CFLAGS, DOCKER_BUILD_ARGS, SSH_OPTS and the like belong to no test tool and are not read);
  - the strictness of a step's shell: `set -e`, `set -u` or `set -o pipefail` taken out of a script, or a
    `shell:` (the step's, the job's or the workflow's default) that no longer runs with them (`bash -e {0}`
    to `bash {0}`, `bash` to `sh`);
  - a matrix value removed (a value whose number only moved, `macos-13` to `macos-15`, is not; a platform swapped
    for another is), a matrix list that became an expression or went away, an `include` entry removed (an entry
    that gained a key, or has one number moved in one value, is the same entry; one that only looks like another
    entry is not), or a matrix `exclude` grown;
  - a trigger removed, an entry removed from its `branches`, `paths` or `types`, a path filter put on a
    trigger that had none, or an entry added to `paths-ignore`, `branches-ignore` or `tags-ignore`.
A raised `timeout-minutes` or a number in a script is reported by limits.py, `|| true` and the like by
allow_lists.py. Not caught: an `if` changed from one condition to another, a changed `needs`, an
environment value that is not a flags value, a bare filter word after `--` (`cargo test -- name`), a step
that still runs but does less, and anything inside a called workflow's own file
(that file is read when it changes).
Depends on: core.py, PyYAML.
"""
from __future__ import annotations

import json
import re
import shlex
from collections import Counter

import yaml

from core import Change, Finding, norm, rule

CHECK_WORD = re.compile(
    r"\b(test|tests|clippy|lint|deny|audit|check|verify|nextest|fmt|pytest|unittest|jest|vitest|mocha|"
    r"playwright|ctest|tox|nox|karma|cypress|rspec|phpunit|tarpaulin|llvm-cov|miri|kani)\b",
    re.IGNORECASE,
)

# Arguments that, ADDED to a check command, make it run less or pass more easily: leave something out,
# skip it, filter it, run only one kind of target or one package, stop early, retry, or pass when nothing
# ran. `--include-ignored`, `--all-targets`, `--no-fail-fast` and the like widen or are neutral and are
# not here. A bare filter word after `--` (`cargo test -- name`) is not caught.
# Long flags are written here as the code normalises them: lower case, with every `-`, `_` and `.` taken
# out, so `--testPathIgnorePatterns`, `--test-path-ignore-patterns` and `--test_path_ignore_patterns`
# are one flag, `--testpathignorepatterns`.
NARROWING_LONG = {
    # which targets: one kind, one package, one project
    "lib", "bin", "bins", "test", "tests", "doc", "example", "examples", "bench", "benches", "package",
    "project", "selectprojects", "nodefaultfeatures",
    # which tests: a filter, an exclusion, only what is marked, only what failed or changed
    "filter", "filterset", "grep", "grepinvert", "fgrep", "deselect", "ignored", "testnamepattern",
    "testpathpattern", "testpathpatterns", "testmatch", "testregex", "runtestsbypath", "onlychanged",
    "changedsince", "findrelatedtests", "shard", "lf", "lastfailed", "stepwise", "sw",
    # nothing runs, or the run stops early, or a failure is run again until it passes
    "norun", "dryrun", "list", "listtests", "collectonly", "co", "maxfail", "maxfailures", "exitfirst", "bail",
    "passwithnotests", "retries", "retry", "reruns",
}
NARROWING_PREFIXES = ("exclude", "skip", "ignore")  # of the normalised long flag
NARROWING_SUFFIXES = ("ignorepatterns", "ignorepattern")
# `--ignore-...` arguments that do not leave a test out of a run (they ignore a version, a script, a case).
NEUTRAL_IGNORES = {
    "ignorerustversion", "ignorecase", "ignoreengines", "ignoreplatform", "ignoreplatformreqs",
    "ignoreexisting", "ignorewhitespace", "ignorespaceateol", "ignoreunmatch",
}
# `--ignore-scripts` is neutral for an install (it skips hooks of the packages), not for `npm test` or `npm run`
# (it skips the test's own hooks): it is neutral only in a command that has one of these words.
INSTALL_WORDS = {"install", "i", "ci", "add", "update", "upgrade", "rebuild", "uninstall", "remove", "link", "pack", "publish"}
SHORT_NARROWING = {"-k", "-m"}  # pytest's `-k expression` and `-m markers`, in any command
# Flags that narrow a run in one tool but mean something else in another: (words one of which must be
# in the line, words none of which may be). `-E` is a filter of nextest and ctest and an extended
# pattern of grep and sed; `-g` is a test filter and npm's "global"; `-p` selects a package of cargo.
CONTEXT_FLAGS: dict[str, tuple[tuple[str, ...], tuple[str, ...]]] = {
    "-E": ((), ("grep", "egrep", "zgrep", "sed", "rg", "awk", "find", "xargs", "ls", "ssh")),  # the words of the one command
    "-R": (("ctest",), ()),
    "-L": (("ctest",), ()),
    "-LE": (("ctest",), ()),
    "-I": (("ctest",), ()),
    "-g": ((), ("install", "add", "i", "remove", "uninstall", "update", "upgrade", "link", "global", "root")),
    "-t": (("jest", "vitest", "npm", "npx", "pnpm", "yarn"), ()),
    "-p": (("cargo",), ()),
    "-run": (("go", "gotestsum"), ()),
    "-skip": (("go", "gotestsum"), ()),
    "-short": (("go", "gotestsum"), ()),
    "-test.run": (("go", "gotestsum"), ()),
    "-test.skip": (("go", "gotestsum"), ()),
    "-test.short": (("go", "gotestsum"), ()),
}
# Adding a second one of these only widens a run (`-p a` to `-p a -p b`), so only the first one counts. (A second
# `-E` widens only for nextest, whose filters are joined with "or"; ctest's `-E a -E b` leaves out more.)
REPEAT_WIDENS = {"-p", "--package", "--project", "--selectprojects", "--example", "--bench", "--test", "--bin"}
SHELLS = {"bash", "sh", "zsh", "dash", "ksh"}
PYTESTISH = re.compile(r"\b(pytest|py\.test|unittest|nose2?|tox)\b")
# Keys of an action's `with:` that hold a command; read like a `run` script.
ACTION_COMMAND_KEYS = {"command", "commands", "args", "arguments", "run", "script", "cmd", "options", "flags", "test-args", "extra-args"}
ENV_FLAGS_NAME = re.compile(r"(FLAGS|ADDOPTS|OPTS|OPTIONS|ARGS)$", re.IGNORECASE)


def _load(text: str) -> dict:
    data = yaml.safe_load(text)
    return data if isinstance(data, dict) else {}


def _triggers(doc: dict) -> dict:
    on = doc.get("on", doc.get(True))
    if isinstance(on, str):
        return {on: {}}
    if isinstance(on, list):
        return {str(k): {} for k in on}
    if isinstance(on, dict):
        return {str(k): (v if isinstance(v, dict) else {}) for k, v in on.items()}
    return {}


def _steps(job: dict) -> dict[str, dict]:
    keyed: dict[str, dict] = {}
    for index, step in enumerate(job.get("steps") or []):
        if not isinstance(step, dict):
            continue
        run = str(step.get("run", "")).strip().splitlines()
        key = str(step.get("id") or step.get("name") or step.get("uses") or (run[0] if run else f"step {index + 1}"))
        base, n = key, 1
        while key in keyed:
            n += 1
            key = f"{base} #{n}"
        keyed[key] = step
    return keyed


def _body(item: dict) -> str:
    return json.dumps({k: v for k, v in item.items() if k not in ("name", "id")}, sort_keys=True, default=str)


def _truthy(value) -> bool:
    return value is True or (isinstance(value, str) and value.strip().lower() not in ("false", "") and value.strip() != "")


def _falsy_if(value) -> bool:
    return isinstance(value, bool) and not value or (isinstance(value, str) and value.strip().strip("${} ").lower() == "false")


def _logical_lines(run: str) -> list[str]:
    """The script's lines with each backslash continuation joined to its line, spaces made single."""
    return [norm(x) for x in run.replace("\\\r\n", " ").replace("\\\n", " ").splitlines()]


def _tokens(line: str) -> list[str]:
    """The words of a line as a shell reads them: `-m"not x"` is one word, `-mnot x`, and `|`, `&&`, `;` are words of their own."""
    try:
        lexer = shlex.shlex(line, posix=True, punctuation_chars=True)
        lexer.whitespace_split = True
        return list(lexer)
    except ValueError:
        return line.split()


def _commands(line: str, depth: int = 0) -> list[list[str]]:
    """The commands of a line (split at `|`, `||`, `&&`, `;`, `&`), and those inside `sh -c "..."` and `eval ...`, each as its words."""
    commands: list[list[str]] = []
    current: list[str] = []
    for word in _tokens(line):
        if word and set(word) <= set("();<>|&") and not set(word) & set("<>"):
            if current:
                commands.append(current)
            current = []
        else:
            current.append(word)
    if current:
        commands.append(current)
    out: list[list[str]] = []
    for command in commands:
        out.append(command)
        if depth >= 3:
            continue
        head = command[0].rsplit("/", 1)[-1]
        if head in SHELLS:
            for index, word in enumerate(command[1:], 1):
                if re.fullmatch(r"-[a-zA-Z]*c", word) and index + 1 < len(command):
                    out += _commands(command[index + 1], depth + 1)
        elif head == "eval":
            out += _commands(" ".join(command[1:]), depth + 1)
    return out


def _flag(word: str, command: list[str]) -> str | None:
    """The canonical flag this word is, or None where it is not a flag.

    `--Test-Path=x` is `--testpath`; `-run=x` is `-run`; and in a command that runs a Python test runner a short
    `-k` or `-m` with its value glued on (`-knot_x`, `-m"not x"`) is `-k` or `-m`.
    """
    if not word.startswith("-") or word in ("-", "--"):
        return None
    name = word.split("=", 1)[0]
    if name.startswith("--"):
        return "--" + re.sub(r"[-_.]", "", name[2:]).lower()
    if len(name) > 2 and name[1] in "km" and PYTESTISH.search(" ".join(command)):
        return name[:2]
    return name


def _narrows(flag: str, commands: list[list[str]]) -> bool:
    """Is this canonical flag, written in one of these commands, an argument that makes a check run less?"""
    for command in commands:
        tokens = set(re.findall(r"[\w.+-]+", " ".join(command).lower()))
        if flag in SHORT_NARROWING:
            return True
        if flag in CONTEXT_FLAGS:
            needs, forbids = CONTEXT_FLAGS[flag]
            if (not needs or tokens & set(needs)) and not tokens & set(forbids):
                return True
            continue
        if not flag.startswith("--"):
            continue
        name = flag[2:]
        if name == "ignorescripts":
            if not tokens & INSTALL_WORDS:
                return True
            continue
        if name in NEUTRAL_IGNORES:
            continue
        if name in NARROWING_LONG or name.startswith(NARROWING_PREFIXES) or name.endswith(NARROWING_SUFFIXES):
            return True
    return False


def _flags(line: str) -> tuple[Counter, dict[str, str], dict[str, list[list[str]]]]:
    """The flags of a line, counted; the word each was first written as; the commands each is written in."""
    counts: Counter = Counter()
    written: dict[str, str] = {}
    where: dict[str, list[list[str]]] = {}
    for command in _commands(line):
        for word in command:
            flag = _flag(word, command)
            if flag:
                counts[flag] += 1
                written.setdefault(flag, word)
                where.setdefault(flag, []).append(command)
    return counts, written, where


def _repeat_widens(flag: str, commands: list[list[str]]) -> bool:
    return flag in REPEAT_WIDENS or (flag == "-E" and any("nextest" in " ".join(c) for c in commands))


def _gained_narrowing(old_line: str, new_line: str) -> list[str]:
    """The flags the new line has more of than the old one that make a check run less, as written."""
    old, _, _ = _flags(old_line)
    new, written, where = _flags(new_line)
    return [
        written[flag]
        for flag in new
        if new[flag] > old[flag] and not (old[flag] and _repeat_widens(flag, where[flag])) and _narrows(flag, where[flag])
    ]


PIN = re.compile(r"^(?:([\w.\-\[\],]+?)(?:===|==|>=|<=|~=|!=)[\w.*+!\-]+|(@?[\w.\-/]+)@[\w.^~*<>=\-]+)$")
VERSION = re.compile(r"^v?\d[\w.+\-]*$")
VERSION_FLAGS = {"--version", "--tag", "--rev", "--toolchain"}


def _unversioned(words: list[str]) -> list[str]:
    """The words with a version that only moved taken out: a package pin (`pytest==8.0` is `pytest`, `tool@1.2` is
    `tool`) and the value of `--version`, `--tag` and the like. A bare number elsewhere (`-ge 175`) is kept: a floor
    that went down is a loosened check."""
    out: list[str] = []
    for index, word in enumerate(words):
        found = None if word.startswith("-") else PIN.match(word)
        if found:
            out.append(found.group(1) or found.group(2))
        elif index and words[index - 1].split("=", 1)[0] in VERSION_FLAGS and VERSION.match(word):
            out.append("<version>")
        else:
            out.append(word)
    return out


def _lost_checks(old_run: str, new_run: str) -> list[str]:
    """What a script lost: each check line that is gone, cut, or kept with a word lost or a narrowing argument gained."""
    old_lines = _logical_lines(old_run)
    new_lines = _logical_lines(new_run)
    old_count, new_count = Counter(old_lines), Counter(new_lines)
    out = []
    for line in dict.fromkeys(old_lines):
        if not line or line.startswith("#") or not CHECK_WORD.search(line):
            continue
        have = new_count[line]
        if have >= old_count[line]:
            continue  # every copy of the line is still there (a line is compared as a count, not as present or not)
        words = line.split()
        near = [n for n in new_count if n != line and n.split()[: len(words[:2])] == words[:2]]
        if not near:
            if have == 0:
                out.append(f"`{line[:120]}` is gone")
            else:
                out.append(f"`{line[:120]}` was there {old_count[line]} times and is there {have} now")
            continue
        # The same command still there. Any word of the old line the new one lacks is a check made
        # narrower (`cargo test --workspace` to `cargo test --lib`, `deny check licenses bans` to
        # `deny check bans`, `-D warnings` taken off); so is an added argument that makes it run less
        # (`--exclude`, `--skip`, `--ignore`, a filter). The new line that keeps most of the words is the one compared.
        best = max(near, key=lambda n: sum((Counter(words) & Counter(n.split())).values()))
        first_written: dict[str, str] = {}
        for plain, word in zip(_unversioned(words), words):
            first_written.setdefault(plain, word)
        lost = [first_written[w] for w in (Counter(_unversioned(words)) - Counter(_unversioned(best.split()))).elements()]
        gained = _gained_narrowing(line, best)
        said = []
        if lost:
            said.append(f"lost {', '.join(f'`{w}`' for w in lost)}")
        if gained:
            said.append(f"gained {', '.join(f'`{w}`' for w in gained)}, which makes it run less or pass more easily")
        if said:
            out.append(f"`{line[:120]}` {' and '.join(said)} (now `{best[:120]}`)")
    return out


def _script(step: dict) -> str:
    """A step's commands: its `run` script and the values of its action's `with:` keys that hold a command."""
    parts = [str(step.get("run", ""))]
    with_ = step.get("with")
    if isinstance(with_, dict):
        parts += [f"{key} {value}" for key, value in with_.items() if str(key).lower() in ACTION_COMMAND_KEYS and isinstance(value, str)]
    return "\n".join(parts)


RANK = {"allow": 0, "warn": 1, "deny": 2, "forbid": 3}
LEVEL_FLAGS = {"-A": "allow", "--allow": "allow", "-W": "warn", "--warn": "warn", "--force-warn": "warn", "-D": "deny", "--deny": "deny", "-F": "forbid", "--forbid": "forbid"}
MIRI_LOOSE = re.compile(
    r"^-Zmiri-(ignore-leaks|disable-stacked-borrows|disable-validation|disable-alignment-check|disable-data-race-detector"
    r"|permissive-provenance|isolation-error=(warn|ignore))$"
)
MIRI_STRICT = re.compile(r"^-Zmiri-(strict-provenance|symbolic-alignment-check|many-seeds(=.*)?)$")
NODE_LOOSE = re.compile(r"^--unhandled-rejections=(warn|none|warn-with-error-code)$")
NODE_STRICT = re.compile(r"^--(throw-deprecation|unhandled-rejections=(strict|throw))$")
WIDENING_WORDS = {"--workspace", "--all", "--all-targets", "--all-features", "--include-ignored", "--no-fail-fast", "--locked", "--frozen"}


def _rustc_levels(text: str) -> tuple[dict[str, str], list[str]]:
    """The lint levels a RUSTFLAGS value sets (the last flag for a lint wins), and its `--cap-lints` values."""
    words = text.split()
    levels: dict[str, str] = {}
    caps: list[str] = []
    index = 0
    while index < len(words):
        name, eq, value = words[index].partition("=")
        glued = words[index][:2] in ("-A", "-W", "-D", "-F") and len(words[index]) > 2 and not words[index].startswith("--")
        if glued:
            levels[words[index][2:]] = LEVEL_FLAGS[words[index][:2]]
        elif name in LEVEL_FLAGS or name == "--cap-lints":
            if not eq and index + 1 < len(words):
                index += 1
                value = words[index]
            if name == "--cap-lints":
                caps.append(value)
            else:
                levels[value] = LEVEL_FLAGS[name]
        index += 1
    return levels, caps


def _read_rustc(before: str, after: str) -> list[str]:
    old, old_caps = _rustc_levels(before)
    new, new_caps = _rustc_levels(after)
    said = []
    for lint, level in new.items():
        if lint not in old and level in ("allow", "warn"):
            said.append(f"sets lint `{lint}` to {level}")
        elif lint in old and RANK[level] < RANK[old[lint]]:
            said.append(f"lowers lint `{lint}` from {old[lint]} to {level}")
    said += [f"no longer sets lint `{lint}` to {level}" for lint, level in old.items() if lint not in new and RANK[level] >= 2]
    said += [f"caps lints at `{cap}`" for cap in new_caps if cap in ("allow", "warn") and cap not in old_caps]
    return said


def _seed_count(word: str) -> int | None:
    """How many seeds a `-Zmiri-many-seeds=0..64` runs (None where it names no range)."""
    found = re.search(r"=(\d+)\.\.(\d+)$", word)
    return int(found.group(2)) - int(found.group(1)) if found else None


def _read_miri(before: str, after: str) -> list[str]:
    old, new = before.split(), after.split()
    said = [f"turns a check off with `{w}`" for w in new if MIRI_LOOSE.match(w) and w not in old]
    now = {w.split("=", 1)[0]: w for w in new}
    for word in old:
        if not MIRI_STRICT.match(word):
            continue
        name = word.split("=", 1)[0]
        if name not in now:
            said.append(f"drops `{word}`")
        elif _seed_count(word) is not None and (_seed_count(now[name]) or 0) < (_seed_count(word) or 0):
            said.append(f"runs fewer seeds: `{word}` became `{now[name]}`")
    return said


def _read_node(before: str, after: str) -> list[str]:
    old, new = before.split(), after.split()
    said = [f"lets a failure through with `{w}`" for w in new if NODE_LOOSE.match(w) and w not in old]
    return said + [f"drops `{w}`" for w in old if NODE_STRICT.match(w) and w not in new]


# Variables named for a test tool: the command put in front of the value so its arguments are read as that tool reads
# them, and the words that show a step runs the tool.
TEST_TOOLS = (
    ("PYTEST", "pytest", re.compile(r"pytest|py\.test|tox|nox")),
    ("JEST", "npx jest", re.compile(r"jest|npm|npx|yarn|pnpm")),
    ("VITEST", "npx vitest", re.compile(r"vitest|npm|npx|yarn|pnpm")),
    ("MOCHA", "npx mocha", re.compile(r"mocha|npm|npx|yarn|pnpm")),
    ("NEXTEST", "cargo nextest run", re.compile(r"cargo|nextest")),
    ("GOFLAGS", "go test", re.compile(r"\bgo\b|gotestsum")),
    ("CARGO", "cargo test", re.compile(r"cargo")),
    ("(^|_)TESTS?(_|$)", "cargo test pytest npx jest go test", re.compile(r"test|cargo|pytest|jest|\bgo\b|make|npm|npx")),
)
RUST_TOOL = re.compile(r"\b(cargo|rustc|rustdoc|clippy|miri|cross|wasm-pack|maturin|trunk)\b|cargo-")
NODE_TOOL = re.compile(r"\b(node|npm|npx|pnpm|yarn|jest|vitest|mocha|playwright|tsc|bun|deno|cypress)\b")


def _read_test_args(key: str, before: str, after: str) -> list[str]:
    prefix = next(command for word, command, _ in TEST_TOOLS if re.search(word, key.upper()))
    said = [f"gains `{w}`, which makes the run smaller or easier to pass" for w in _gained_narrowing(f"{prefix} {before}", f"{prefix} {after}")]
    return said + [f"loses `{w}`" for w in (Counter(before.split()) - Counter(after.split())).elements() if w in WIDENING_WORDS]


def _env_reader(key: str):
    """(the words that show a step runs the tool that reads this variable, how to read it) or None where no test tool reads it."""
    upper = key.upper()
    if upper.endswith(("RUSTFLAGS", "RUSTDOCFLAGS")):
        return RUST_TOOL, lambda k, b, a: _read_rustc(b, a)
    if upper.endswith("MIRIFLAGS"):
        return re.compile(r"miri"), lambda k, b, a: _read_miri(b, a)
    if upper == "NODE_OPTIONS":
        return NODE_TOOL, lambda k, b, a: _read_node(b, a)
    if ENV_FLAGS_NAME.search(key):
        for word, _, tool in TEST_TOOLS:
            if re.search(word, upper):
                return tool, _read_test_args
    return None


def _env(item: dict) -> dict[str, str]:
    env = item.get("env")
    return {str(k): str(v) for k, v in env.items()} if isinstance(env, dict) else {}


def _runs(step: dict, tool: re.Pattern) -> bool:
    """Does this step run the tool: its script or its action's name or command argument names it (`actions-rs/cargo`)?"""
    return bool(tool.search(f"{_script(step)} {step.get('uses', '')}".lower()))


def _env_said(old_env: dict[str, str], new_env: dict[str, str], step: dict | None) -> list[tuple[str, list[str], str]]:
    """For each environment variable that carries check flags and that a step ends up with different: what it loosens."""
    found = []
    for key in dict.fromkeys([*old_env, *new_env]):
        reader = _env_reader(key)
        before, after = old_env.get(key, ""), new_env.get(key, "")
        if reader is None or before == after or (step is not None and not _runs(step, reader[0])):
            continue
        said = reader[1](key, before, after)
        if said:
            found.append((key, said, after))
    return found


def _report_env(path: str, found: dict[tuple, list[str]], out: list[Finding]) -> None:
    """One finding for a change that every one of several steps has, naming the steps."""
    for (key, said, after), wheres in found.items():
        names = ", ".join(wheres[:3]) + (f" and {len(wheres) - 3} more" if len(wheres) > 3 else "")
        out.append(Finding("workflow-env-loosened", path, None, f"in {names}: `{key}` {'; '.join(said)} (now `{after[:120]}`)"))


# ---- the strictness of a step's shell --------------------------------------------------------------
STRICT_OPTIONS = {"e", "u", "o:pipefail"}


def _shell_options(shell) -> set[str] | None:
    """The options a `shell:` value runs a script with (None where it is not a Bourne shell the guard can read).
    GitHub's own defaults: `bash` is `bash --noprofile --norc -eo pipefail {0}`, `sh` is `sh -e {0}`, and a step with
    no `shell:` on Linux or macOS is `bash -e {0}`."""
    if shell is None:
        return {"e"}
    words = str(shell).split()
    if not words or words[0].rsplit("/", 1)[-1] not in ("bash", "sh", "dash", "zsh", "ksh"):
        return None
    if len(words) == 1:
        return {"e", "o:pipefail"} if words[0] == "bash" else {"e"}
    return _set_options(words[1:])


def _set_options(words: list[str], start: set[str] | None = None) -> set[str]:
    """The options after `set` (or after the shell's name): -e, -u, -o pipefail, and clusters such as -euo."""
    options = set(start or ())
    index = 0
    while index < len(words):
        word = words[index]
        if word.startswith("-") and not word.startswith("--"):
            for letter in word[1:]:
                if letter in "eu":
                    options.add(letter)
                elif letter == "o" and index + 1 < len(words):
                    options.add(f"o:{words[index + 1]}")
                    index += 1
        index += 1
    return options


def _script_options(run: str, shell) -> set[str] | None:
    """The strict options a step ends up with: its shell's, and every `set -...` line of its script (a `set +e` is
    left to allow_lists.py, which reports it)."""
    options = _shell_options(shell)
    if options is None:
        return None
    for line in _logical_lines(run):
        words = line.split()
        if words[:1] == ["set"]:
            options = _set_options(words[1:], options)
    return options & STRICT_OPTIONS


def _default_shell(doc: dict):
    run = (doc.get("defaults") or {}).get("run") if isinstance(doc.get("defaults"), dict) else None
    return run.get("shell") if isinstance(run, dict) else None


def _compare_shell(path: str, where: str, old: tuple[dict, object], new: tuple[dict, object], out: list[Finding]) -> None:
    (old_step, old_default), (new_step, new_default) = old, new
    if "run" not in old_step or "run" not in new_step:
        return
    before = _script_options(str(old_step["run"]), old_step.get("shell", old_default))
    after = _script_options(str(new_step["run"]), new_step.get("shell", new_default))
    if before is None or after is None:
        return
    lost = sorted(before - after)
    if lost:
        said = ", ".join("`-o pipefail`" if o == "o:pipefail" else f"`-{o}`" for o in lost)
        out.append(Finding("workflow-shell-loosened", path, None, f"in {where}: the script no longer runs with {said} (a failing command can pass)"))


def _compare_item(path: str, where: str, old: dict, new: dict, out: list[Finding]) -> None:
    if not _truthy(old.get("continue-on-error")) and _truthy(new.get("continue-on-error")):
        out.append(Finding("workflow-continue-on-error", path, None, f"{where} now has `continue-on-error`"))
    if "if" not in old and "if" in new:
        out.append(Finding("workflow-conditional", path, None, f"{where} now runs only `if: {str(new['if'])[:100]}`"))
    elif "if" in new and _falsy_if(new["if"]) and not _falsy_if(old.get("if")):
        out.append(Finding("workflow-conditional", path, None, f"{where} is switched off with `if: {new['if']}`"))


def _filters(path: str, old: dict, new: dict, out: list[Finding]) -> None:
    old_t, new_t = _triggers(old), _triggers(new)
    for name, config in old_t.items():
        if name not in new_t:
            out.append(Finding("workflow-trigger-removed", path, None, f"the `{name}` trigger is gone"))
            continue
        after = new_t[name]
        for key in ("branches", "paths", "types"):
            gone = set(map(str, config.get(key) or [])) - set(map(str, after.get(key) or []))
            if config.get(key) and gone:
                out.append(Finding("workflow-trigger-removed", path, None, f"`{name}.{key}` lost {sorted(gone)}"))
        if "paths" not in config and after.get("paths"):
            out.append(Finding("workflow-trigger-removed", path, None, f"`{name}` now runs only for some paths"))
    for name, after in new_t.items():
        before = old_t.get(name, {})
        for key in ("paths-ignore", "branches-ignore", "tags-ignore"):
            grown = set(map(str, after.get(key) or [])) - set(map(str, before.get(key) or []))
            if grown and name in old_t:
                out.append(Finding("workflow-trigger-removed", path, None, f"`{name}.{key}` gained {sorted(grown)}"))


def _skeleton(value) -> str:
    """A value with its numbers made the same: `macos-13` and `macos-15` are one skeleton, `windows` and `linux` are not."""
    return re.sub(r"\d+", "#", str(value))


def _lost_entries(old: list, new: list) -> list:
    """The `include` entries of the old list that nothing in the new list stands for. An entry stands for itself, or
    for itself with keys added; or, once, for an entry that has the same keys and one value whose number moved. A new
    entry stands for one old entry only, so one that already stands for another does not hide a deletion."""
    left = list(new)
    open_entries = []
    for entry in old:
        match = next(
            (i for i, other in enumerate(left) if (entry == other) or (isinstance(entry, dict) and isinstance(other, dict) and all(k in other and other[k] == v for k, v in entry.items()))),
            None,
        )
        if match is None:
            open_entries.append(entry)
        else:
            left.pop(match)
    lost = []
    for entry in open_entries:
        bumped = next(
            (
                i
                for i, other in enumerate(left)
                if isinstance(entry, dict)
                and isinstance(other, dict)
                and set(entry) == set(other)
                and len([k for k in entry if entry[k] != other[k]]) == 1
                and all(_skeleton(entry[k]) == _skeleton(other[k]) for k in entry)
            ),
            None,
        )
        if bumped is None:
            lost.append(entry)
        else:
            left.pop(bumped)
    return lost


def _matrix(path: str, where: str, old: dict, new: dict, out: list[Finding]) -> None:
    old_m = (old.get("strategy") or {}).get("matrix") if isinstance(old.get("strategy"), dict) else None
    new_m = (new.get("strategy") or {}).get("matrix") if isinstance(new.get("strategy"), dict) else None
    if not isinstance(old_m, dict):
        return
    if not isinstance(new_m, dict):
        now = "gone" if new_m is None else f"now `{str(new_m)[:60]}`, which the guard cannot read"
        out.append(Finding("workflow-matrix-narrowed", path, None, f"{where} matrix is {now}"))
        return
    for key, values in old_m.items():
        if key in ("include", "exclude") or not isinstance(values, list):
            continue
        now = new_m.get(key)
        if not isinstance(now, list):
            said = "gone" if now is None else f"now `{str(now)[:60]}`, not a list the guard can read"
            out.append(Finding("workflow-matrix-narrowed", path, None, f"{where} matrix `{key}` is {said}"))
            continue
        added = [v for v in now if v not in values]
        lost = []
        for value in (v for v in values if v not in now):
            twin = next((a for a in added if _skeleton(a) == _skeleton(value)), None)  # only its number moved
            if twin is None:
                lost.append(value)
            else:
                added.remove(twin)
        if lost:
            out.append(Finding("workflow-matrix-narrowed", path, None, f"{where} matrix `{key}` lost {lost}"))
    old_exclude, new_exclude = old_m.get("exclude"), new_m.get("exclude")
    grown = [e for e in (new_exclude if isinstance(new_exclude, list) else []) if e not in (old_exclude if isinstance(old_exclude, list) else [])]
    if grown:
        out.append(Finding("workflow-matrix-narrowed", path, None, f"{where} matrix `exclude` gained {grown}"))
    old_include, new_include = old_m.get("include"), new_m.get("include")
    if isinstance(old_include, list):
        dropped = _lost_entries(old_include, new_include if isinstance(new_include, list) else [])
        if dropped:
            out.append(Finding("workflow-matrix-narrowed", path, None, f"{where} matrix `include` lost {dropped}"))


@rule("workflow", "A workflow lost a job, a step or a check, or lets a failure through")
def check(change: Change):
    if not change.is_workflow or change.is_fixture:
        return []
    out: list[Finding] = []
    if change.new is None:
        return [Finding("workflow-job-removed", change.path, None, "the workflow file is deleted")]
    try:
        old = _load(change.old) if change.old else {}
        new = _load(change.new)
    except yaml.YAMLError as why:
        return [Finding("unreadable", change.path, None, f"could not be read as YAML ({str(why)[:100]}); a person must read it")]
    if change.old is None:
        return []
    _filters(change.path, old, new, out)
    old_jobs, new_jobs = old.get("jobs") or {}, new.get("jobs") or {}
    fresh = {k: v for k, v in new_jobs.items() if k not in old_jobs}
    for key, job in old_jobs.items():
        if not isinstance(job, dict):
            continue
        if key not in new_jobs:
            same = [k for k, v in fresh.items() if isinstance(v, dict) and _body(v) == _body(job)]
            if same:
                del fresh[same[0]]
            else:
                out.append(Finding("workflow-job-removed", change.path, None, f"job `{key}` ({job.get('name', key)}) is gone"))
            continue
        after = new_jobs[key]
        if not isinstance(after, dict):
            continue
        _compare_item(change.path, f"job `{key}`", job, after, out)
        job_old, job_new = {**_env(old), **_env(job)}, {**_env(new), **_env(after)}
        old_steps, new_steps = _steps(job), _steps(after)
        env_found: dict[tuple, list[str]] = {}

        def note(where: str, found: list) -> None:
            for key_, said, value in found:
                env_found.setdefault((key_, tuple(said), value), []).append(where)

        if not old_steps and not new_steps:  # a job that calls a workflow: what it passes down is all there is
            note(f"job `{key}`", _env_said(job_old, job_new, None))
        _matrix(change.path, f"job `{key}`", job, after, out)
        added = {k: v for k, v in new_steps.items() if k not in old_steps}
        for name, step in old_steps.items():
            if name not in new_steps:
                twin = [k for k, v in added.items() if _body(v) == _body(step)]
                if twin:
                    del added[twin[0]]
                else:
                    out.append(Finding("workflow-step-removed", change.path, None, f"step `{name}` of job `{key}` is gone"))
                continue
            now = new_steps[name]
            where = f"step `{name}` of job `{key}`"
            _compare_item(change.path, where, step, now, out)
            note(f"step `{name}` of job `{key}`", _env_said({**job_old, **_env(step)}, {**job_new, **_env(now)}, now))
            _compare_shell(
                change.path,
                where,
                (step, _default_shell(job) or _default_shell(old)),
                (now, _default_shell(after) or _default_shell(new)),
                out,
            )
            for lost in _lost_checks(_script(step), _script(now)):
                out.append(Finding("workflow-check-removed", change.path, None, f"in {where}: {lost}"))
        _report_env(change.path, env_found, out)
    return out
