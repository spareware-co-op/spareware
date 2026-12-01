"""Finds a tolerance, timeout, threshold or limit that was made looser, in any language.

It looks at the lines a pull request changed, in tests (a test path, or the lines of a test inside a
source file), workflow files and files that hold pass limits (budgets, baselines, ledgers,
thresholds, deny.toml, clippy.toml). A removed line and an added line that read the same except for
their numbers are a pair; the numbers are then judged:
  - on an assertion line, after `<` or `<=` a bigger number is looser; after `>` or `>=` a smaller one is;
  - on a line that names a limit (tolerance, epsilon, timeout, limit, max, budget, margin, retries,
    deadline, slack, ulp, delay) a bigger number is looser; on a line that names a floor (min,
    minimum, floor, coverage, score, least, required) a smaller one is;
  - on a line that names a threshold, any change is reported (which way is looser is not known).
A changed expected value (`assert_eq!(n, 3)` to `4`) names no limit and is not reported.
A number that follows a `fail-under` or `fail_under` flag (`--cov-fail-under`, `--fail-under-branches`...) is a
floor, lower is looser, unless the flag's name says max or ceiling.
Not caught: a limit moved to another line or into a variable, a limit written in words, and a number
the line does not name a limit for. Comment lines are skipped.
Depends on: core.py.
"""
from __future__ import annotations

import re

from core import NUMBER, Change, Finding, line_blocks, number_value, rule, skeleton

UP = {
    "tol", "tolerance", "tolerances", "epsilon", "eps", "timeout", "timeouts", "limit", "limits", "max",
    "maximum", "budget", "budgets", "margin", "retries", "retry", "deadline", "slack", "ulp", "ulps", "delay",
}
DOWN = {"min", "minimum", "floor", "coverage", "score", "least", "required"}
THRESHOLD = {"threshold", "thresholds"}
WORDS = re.compile(r"[A-Z]?[a-z]+|[A-Z]+(?![a-z])")
LIMIT_FILE = re.compile(
    r"(^|/)(deny|clippy|rustfmt)\.toml$|(budget|ledger|baseline|threshold|limit|tolerance)[^/]*\.(json|toml|ya?ml|txt|csv)$",
    re.IGNORECASE,
)
ASSERTION = re.compile(r"assert|expect|check|ensure|require|verify|\bok\b", re.IGNORECASE)
COMMENT = re.compile(r"^\s*(//|#|\*|/\*|--)")


def _applies(change: Change, line: int) -> bool:
    return change.is_workflow or bool(LIMIT_FILE.search(change.path)) or change.in_test(line)


FAIL_UNDER = re.compile(r"(--[\w-]*fail[-_]under[\w-]*)[= ]\s*$", re.IGNORECASE)  # the flag a number follows
NOT_A_FLOOR = re.compile(r"max|ceil", re.IGNORECASE)  # the number a coverage floor flag ends with


def _looser(line: str, match: re.Match, old: float, new: float) -> str | None:
    before = line[: match.start()]
    flag = FAIL_UNDER.search(before)
    if flag and not NOT_A_FLOOR.search(flag.group(1)):  # `--cov-fail-under=80`, `--fail-under-lines 80`: this number is a coverage floor
        return "loosened" if new < old else None
    compare = re.search(r"(<=|<|>=|>)\s*[-+]?\s*$", before)
    if compare and ASSERTION.search(line):
        looser = new > old if compare.group(1).startswith("<") else new < old
        return "loosened" if looser else None
    words = {w.lower() for w in WORDS.findall(line)}
    if words & UP:
        return "loosened" if new > old else None
    if words & DOWN:
        return "loosened" if new < old else None
    if words & THRESHOLD:
        return "changed"
    return None


@rule("limit", "A tolerance, timeout, threshold or limit was made looser")
def check(change: Change):
    if change.old is None or change.new is None or change.is_fixture:
        return []
    out: list[Finding] = []
    for removed, added in line_blocks(change.old, change.new):
        free = list(added)
        for _, old_line in removed:
            if COMMENT.match(old_line):
                continue
            for entry in free:
                number, new_line = entry
                if COMMENT.match(new_line) or skeleton(old_line) != skeleton(new_line) or not _applies(change, number):
                    continue
                free.remove(entry)
                olds, news = NUMBER.finditer(old_line), list(NUMBER.finditer(new_line))
                for old_m, new_m in zip(olds, news):
                    old_v, new_v = number_value(old_m.group(1)), number_value(new_m.group(1))
                    if old_v == new_v:
                        continue
                    kind = _looser(new_line, new_m, old_v, new_v)
                    if kind:
                        rule_id = "limit-raised" if kind == "loosened" else "threshold-changed"
                        out.append(
                            Finding(
                                rule_id,
                                change.path,
                                number,
                                f"`{old_m.group(1)}` became `{new_m.group(1)}` in `{new_line.strip()[:140]}`",
                            )
                        )
                break
    return out
