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
    backslash are read as one; identical lines are compared as counts (two the same cut to one);
    an action's own `with:` argument that holds a command (`command`, `args`, `run`...) is read the same
    way as a `run` script;
  - a value of an `env:` variable that carries check flags (a name ending FLAGS, ADDOPTS, OPTS or ARGS)
    that lost a word or gained a lint switched off (`-A`, `--allow`) or a narrowing argument;
  - a matrix value removed, an `include` entry removed, or a matrix `exclude` grown;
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
    "ignorerustversion", "ignorescripts", "ignorecase", "ignoreengines", "ignoreplatform", "ignoreplatformreqs",
    "ignoreexisting", "ignorewhitespace", "ignorespaceateol", "ignoreunmatch",
}
SHORT_NARROWING = {"-k", "-m"}  # pytest's `-k expression` and `-m markers`, in any command
# Flags that narrow a run in one tool but mean something else in another: (words one of which must be
# in the line, words none of which may be). `-E` is a filter of nextest and ctest and an extended
# pattern of grep and sed; `-g` is a test filter and npm's "global"; `-p` selects a package of cargo.
CONTEXT_FLAGS: dict[str, tuple[tuple[str, ...], tuple[str, ...]]] = {
    "-E": ((), ("grep", "egrep", "zgrep", "sed", "rg", "awk", "find", "xargs", "ls", "ssh")),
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
# Adding a second one of these only widens a run (`-p a` to `-p a -p b`), so only the first one counts.
REPEAT_WIDENS = {"-p", "-E", "--package", "--project", "--selectprojects", "--example", "--bench", "--test", "--bin"}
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


def _words(line: str) -> list[str]:
    """The words of a command as a shell reads them (`-m"not x"` is one word, `-mnot x`)."""
    try:
        return shlex.split(line)
    except ValueError:
        return line.split()


def _flag(word: str, line: str) -> str | None:
    """The canonical flag this word is, or None where it is not a flag.

    `--Test-Path=x` is `--testpath`; `-run=x` is `-run`; and in a line that runs a Python test runner a short
    `-k` or `-m` with its value glued on (`-knot_x`, `-m"not x"`) is `-k` or `-m`.
    """
    if not word.startswith("-") or word in ("-", "--"):
        return None
    name = word.split("=", 1)[0]
    if name.startswith("--"):
        return "--" + re.sub(r"[-_.]", "", name[2:]).lower()
    if len(name) > 2 and name[1] in "km" and PYTESTISH.search(line):
        return name[:2]
    return name


def _narrows(flag: str, line: str) -> bool:
    """Is this canonical flag, added to this line, an argument that makes a check run less?"""
    if flag in SHORT_NARROWING:
        return True
    if flag in CONTEXT_FLAGS:
        needs, forbids = CONTEXT_FLAGS[flag]
        tokens = set(re.findall(r"[\w.+-]+", line.lower()))
        return (not needs or bool(tokens & set(needs))) and not tokens & set(forbids)
    if not flag.startswith("--"):
        return False
    name = flag[2:]
    if name in NEUTRAL_IGNORES:
        return False
    return name in NARROWING_LONG or name.startswith(NARROWING_PREFIXES) or name.endswith(NARROWING_SUFFIXES)


def _flags(line: str) -> tuple[Counter, dict[str, str]]:
    """The flags of a command line, counted, and the word each was first written as."""
    counts: Counter = Counter()
    written: dict[str, str] = {}
    for word in _words(line):
        flag = _flag(word, line)
        if flag:
            counts[flag] += 1
            written.setdefault(flag, word)
    return counts, written


def _gained_narrowing(old_line: str, new_line: str) -> list[str]:
    """The flags the new line has more of than the old one that make a check run less, as written."""
    old, _ = _flags(old_line)
    new, written = _flags(new_line)
    return [
        written[flag]
        for flag in new
        if new[flag] > old[flag] and not (flag in REPEAT_WIDENS and old[flag]) and _narrows(flag, new_line)
    ]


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
        lost = list((Counter(words) - Counter(best.split())).elements())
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


def _compare_env(path: str, where: str, old: dict, new: dict, out: list[Finding]) -> None:
    """An `env:` value that carries check flags (RUSTFLAGS, PYTEST_ADDOPTS...) that lost a word, or gained a lint
    switched off or an argument that makes a check run less."""
    old_env = old.get("env") if isinstance(old.get("env"), dict) else {}
    new_env = new.get("env") if isinstance(new.get("env"), dict) else {}
    for key in dict.fromkeys([*old_env, *new_env]):
        if not ENV_FLAGS_NAME.search(str(key)):
            continue
        before, after = str(old_env.get(key, "")), str(new_env.get(key, ""))
        lost = list((Counter(before.split()) - Counter(after.split())).elements())
        words = [w for w in after.split() if w not in before.split()]
        loosened = [w for w in words if w in ("--allow", "--cap-lints") or w.startswith("-A")]
        gained = _gained_narrowing(f"cargo test {before}", f"cargo test {after}")
        said = []
        if lost:
            said.append(f"lost {', '.join(f'`{w}`' for w in lost)}")
        if loosened or gained:
            said.append(f"gained {', '.join(f'`{w}`' for w in [*loosened, *gained])}")
        if said:
            out.append(Finding("workflow-env-loosened", path, None, f"in {where}: `{key}` {' and '.join(said)} (now `{after[:120]}`)"))


def _compare_item(path: str, where: str, old: dict, new: dict, out: list[Finding]) -> None:
    _compare_env(path, where, old, new, out)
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


def _matrix(path: str, where: str, old: dict, new: dict, out: list[Finding]) -> None:
    old_m = (old.get("strategy") or {}).get("matrix") if isinstance(old.get("strategy"), dict) else None
    new_m = (new.get("strategy") or {}).get("matrix") if isinstance(new.get("strategy"), dict) else None
    if not isinstance(old_m, dict) or not isinstance(new_m, dict):
        return
    for key, values in old_m.items():
        if key in ("include", "exclude") or not isinstance(values, list):
            continue
        gone = [v for v in values if v not in (new_m.get(key) or [])]
        if gone:
            out.append(Finding("workflow-matrix-narrowed", path, None, f"{where} matrix `{key}` lost {gone}"))
    grown = [e for e in (new_m.get("exclude") or []) if e not in (old_m.get("exclude") or [])]
    if grown:
        out.append(Finding("workflow-matrix-narrowed", path, None, f"{where} matrix `exclude` gained {grown}"))
    dropped = [e for e in (old_m.get("include") or []) if e not in (new_m.get("include") or [])]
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
    _compare_env(change.path, "the workflow", old, new, out)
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
        _matrix(change.path, f"job `{key}`", job, after, out)
        old_steps, new_steps = _steps(job), _steps(after)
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
            for lost in _lost_checks(_script(step), _script(now)):
                out.append(Finding("workflow-check-removed", change.path, None, f"in {where}: {lost}"))
    return out
