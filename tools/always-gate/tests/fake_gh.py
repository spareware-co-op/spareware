"""A stand-in for the `gh` command, for test_gate.py's end-to-end tests of main(). Not part of the gate.

It answers the four calls the gate makes (its own run, the workflow runs, the check runs, the commit
statuses) from a scenario file, printing what `gh api --paginate --jq ... | @json` prints: one compact
JSON value per line, all pages joined. Environment: FAKE_GH_SCENARIO (the scenario's path) and
FAKE_GH_STATE (a file where it counts its own calls; the first `fail_first` calls of a scenario fail).
"""
import json
import os
import sys


def main(argv: list[str]) -> int:
    scenario = json.load(open(os.environ["FAKE_GH_SCENARIO"], encoding="utf-8"))
    state = os.environ["FAKE_GH_STATE"]
    count = int(open(state).read()) + 1 if os.path.exists(state) else 1
    open(state, "w").write(str(count))
    if count <= scenario.get("fail_first", 0):
        sys.stderr.write("fake gh: API rate limit exceeded\n")
        return 1
    if argv[:1] != ["api"]:
        sys.stderr.write("fake gh: only `api` is answered\n")
        return 2
    path = ""
    skip = False
    for arg in argv[1:]:
        if skip:
            skip = False
        elif arg == "--jq":
            skip = True
        elif not arg.startswith("-"):
            path = arg
    if "/actions/runs/" in path and "head_sha" not in path:
        print(json.dumps(scenario["own"]))
        return 0
    if "/actions/runs?" in path:
        rows = scenario["runs"]
    elif "/check-runs" in path:
        rows = scenario["checks"]
    elif "/status" in path:
        rows = scenario["statuses"]
    else:
        sys.stderr.write(f"fake gh: unknown path {path}\n")
        return 2
    for row in rows:
        print(json.dumps(row))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
