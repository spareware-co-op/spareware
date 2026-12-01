"""Runs a guard's rules over recorded changes and prints, for each, what it reports.

Usage: python3 parity_run.py <a guard's folder (tools/test-guard)> <cases.json>
Output (JSON on standard output): a list, one entry per case, of [rule, path, line, what] (an exception is ["EXC <rule>", path, null, text]).
Each case: {path, status, old_path, old, new}. Used by the parity test (test_guard.py) with two guards: the one on
the base branch and this one, so it imports nothing of this repository but the guard folder it is given.
"""
import json
import os
import sys

guard = os.path.abspath(sys.argv[1])
sys.path.insert(0, guard)
import core  # noqa: E402

core.load_rules()
with open(sys.argv[2], encoding="utf-8") as handle:
    cases = json.load(handle)
answers = []
for case in cases:
    change = core.Change(path=case["path"], status=case["status"], old_path=case.get("old_path") or case["path"], old=case["old"], new=case["new"])
    found = []
    for item in core.RULES:
        try:
            found += [[f.rule, f.path, f.line, f.what] for f in item.check(change)]
        except Exception as why:  # noqa: BLE001 (a rule that fails is a finding of the harness, never silence)
            found.append(["EXC " + item.name, case["path"], None, repr(why)])
    answers.append(found)
sys.stdout.write(json.dumps(answers))
