"""The test guard: shows every change in a pull request that could make a check easier to pass, and
fails the pull request when there is one and its body does not say why.

Usage: python tools/test-guard/guard.py --base <ref> --head <ref> --body-file <file> [--repo .] [--summary <file>]
  --base / --head   the two commits (the diff is taken from where head left base, like a pull request's)
  --body-file       the pull request's description, as text
  --summary         a file to append the report to (GitHub's run summary: $GITHUB_STEP_SUMMARY)
Exit 0: nothing to explain, or every such change is explained by a "Test change:" line in the body.
Exit 1: such changes, and no "Test change:" line with a reason.   Exit 2: the guard itself failed
(a failure to read is a failure, never a pass).

What it lists (each is a rule file under rules/, which registers itself; a new language or rule is a
new file there and nothing else changes):
  tests       a test removed or renamed; an assertion removed, changed in shape, or made conditional; a
              test skipped, ignored, made conditional by a cfg, or expected to panic (Rust, JavaScript,
              Python)
  limit       a tolerance, timeout, threshold or limit made looser, in tests, workflows and limit files
  allow-list  a lint allowed, a check switched off, an allow or ignore list grown, a deny list or level
              loosened (Rust, JavaScript, Python, scripts, TOML, JSON registers)
  workflow    a job, step, check command, trigger path or matrix value removed; continue-on-error or an
              `if` put on a job or step
  guard       a file of the guard itself added, changed, renamed or deleted (and any change to its workflow)
  (also)      a workflow or test file renamed so that it is no longer read (ci.yml to ci.yml.off,
              test_x.py to test_x.py.off) is reported like a deletion
The "Test change:" line may be anywhere in the body; it needs at least three words saying why.

What it does not catch is printed at the foot of every report (NOT_CAUGHT below).
Depends on: core.py, rules/, Python 3.11 or newer, PyYAML (rules/workflow_yaml.py), and for JavaScript
Node with acorn (rules/lang_js.py, which names the variable that points at it).
"""
from __future__ import annotations

import os
import sys

# This folder goes LAST on the import path (Python puts a script's own folder first, so it is taken
# out and put back at the end, before anything else is imported; `os` and `sys` are already loaded
# when Python starts). A file added to this folder, named like a library module (yaml.py, json.py,
# tomllib.py), is then never imported in the library's place; only `core` and `rules`, which no
# library has in the job, are found here. A rule's own helper files belong inside rules/.
HERE = os.path.dirname(os.path.realpath(__file__))
sys.path[:] = [p for p in sys.path if os.path.realpath(p or os.getcwd()) != HERE]
sys.path.append(HERE)

import argparse  # noqa: E402
import core  # noqa: E402

NOT_CAUGHT = [
    "A changed expected value or message in an assertion that keeps its shape (a wrong answer made the expected one).",
    "A test body made to do less without losing an assertion (an early return, a smaller input, a mock that always agrees).",
    "A limit moved into a variable or another file, written in words, or on a line that does not name a limit.",
    "An `if` changed from one condition to another; a changed `needs`, environment value or step that still runs but does less.",
    "Rust: an assertion put under `if` inside a test; tests made by a macro of the repository's own.",
    "Languages with no reader (TypeScript, shell tests, Markdown checklists): only the allow-list, limit and workflow rules apply to them.",
    "A test that never ran (a new test nobody wired in), and a check the repository's settings stop being required (the owner's settings).",
]


def report(merge_base: str, findings: list[core.Finding], ok: bool, reason: str) -> str:
    lines = ["## Changes to tests, workflows and pass limits", ""]
    if not findings:
        lines.append("None. The pull request changes nothing that makes a check easier to pass.")
    else:
        lines.append(f"{len(findings)} change(s) to explain. {reason}")
        lines += ["", "| Rule | Where | What |", "| --- | --- | --- |"]
        for f in findings:
            where = f"`{f.path}`" + (f" line {f.line}" if f.line else "")
            lines.append(f"| {f.rule} | {where} | {f.what.replace('|', '/')} |")
        if not ok:
            lines += ["", 'To pass: add a line to the pull request body, "Test change: <why>", saying why each of these is right.']
    lines += ["", f"Compared with `{merge_base[:12]}`, where this branch left its base. Not caught:", ""]
    lines += [f"- {text}" for text in NOT_CAUGHT]
    return "\n".join(lines) + "\n"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--base", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--body-file", required=True)
    parser.add_argument("--repo", default=".")
    parser.add_argument("--summary")
    args = parser.parse_args(argv)
    try:
        core.load_rules()
        merge_base, changes = core.load_changes(args.repo, args.base, args.head)
        findings: list[core.Finding] = []
        for change in changes:
            for item in core.RULES:
                findings += list(item.check(change))
        with open(args.body_file, encoding="utf-8", errors="replace") as handle:
            body = handle.read()
    except Exception as why:  # noqa: BLE001 (any failure is a failure of the check, never a pass)
        print(f"::error::The test guard could not run: {why}")
        return 2
    seen: set[core.Finding] = set()
    findings = [f for f in findings if not (f in seen or seen.add(f))]
    findings.sort(key=lambda f: (f.path, f.line or 0, f.rule, f.what))
    ok, reason = core.reason_in(body)
    text = report(merge_base, findings, ok, reason)
    print(text)
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as handle:
            handle.write(text)
    if findings and not ok:
        for f in findings[:10]:
            place = f"file={f.path}" + (f",line={f.line}" if f.line else "")
            print(f"::error {place},title={f.rule}::{f.what}")
        print(f"::error::{reason} {len(findings)} change(s) to tests, workflows or limits need one.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
