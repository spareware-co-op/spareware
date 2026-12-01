"""Tests of the test guard on known good and known bad pull requests.

Run: python3 tools/test-guard/tests/test_guard.py   (Python 3.11 or newer, PyYAML; no network)
JavaScript cases need Node and acorn: set TEST_GUARD_MODULES to a folder that holds node_modules/acorn.
Without it they are skipped, unless TEST_GUARD_REQUIRE_JS=1 (the pull request's job sets it), when a
missing Node is a failure.

Each folder of fixtures/ is one pull request: before/ is the base branch, after/ is the branch,
expect.json says the exit code (0 passes, 1 fails) and the rules that must be listed, and may hold the
pull request body, texts that must be in the listed changes ("says": the reason, not only the rule) and texts
that must not be ("says_not"). Each case is built into a real git repository in a temporary folder and judged by
guard.py exactly as the workflow runs it.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
GUARD_DIR = HERE.parent
sys.path.insert(0, str(GUARD_DIR))
import core  # noqa: E402

FIXTURES = HERE / "fixtures"
FIXTURE_REPORTS: dict[str, str] = {}  # what the guard said about each fixture (filled by the Fixtures tests; the parity test reuses it)
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgsign=false", "-c", "safe.directory=*"]


def _run(*args: str, cwd: Path, **kw) -> subprocess.CompletedProcess:
    return subprocess.run(args, cwd=cwd, capture_output=True, text=True, check=False, **kw)


def _fill(repo: Path, source: Path) -> None:
    for item in repo.iterdir():
        if item.name != ".git":
            shutil.rmtree(item) if item.is_dir() else item.unlink()
    if source.is_dir():
        for path in source.rglob("*"):
            if path.is_file():
                target = repo / path.relative_to(source)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, target)


def build_repo(case: Path, where: Path) -> tuple[str, str]:
    where.mkdir(parents=True)
    _run(*GIT, "init", "-q", "-b", "main", cwd=where)
    _fill(where, case / "before")
    _run(*GIT, "add", "-A", cwd=where)
    _run(*GIT, "commit", "-q", "--allow-empty", "-m", "base", cwd=where)
    _run(*GIT, "checkout", "-q", "-b", "branch", cwd=where)
    _fill(where, case / "after")
    _run(*GIT, "add", "-A", cwd=where)
    _run(*GIT, "commit", "-q", "--allow-empty", "-m", "change", cwd=where)
    return "main", "branch"


def judge(repo: Path, base: str, head: str, body: str, guard_dir: Path = GUARD_DIR) -> tuple[int, list[str], str]:
    body_file = repo.parent / "body.txt"
    body_file.write_text(body, encoding="utf-8")
    done = _run(
        sys.executable, str(guard_dir / "guard.py"), "--repo", str(repo), "--base", base, "--head", head,
        "--body-file", str(body_file), cwd=repo.parent,
    )
    rules = sorted(re.findall(r"^\| ([a-z][a-z-]+) \| ", done.stdout, re.MULTILINE))
    return done.returncode, rules, done.stdout + done.stderr


def node_ready() -> bool:
    modules = os.environ.get("TEST_GUARD_MODULES")
    return bool(modules) and bool(shutil.which("node") or shutil.which("node.exe"))


class Fixtures(unittest.TestCase):
    """One test per fixture folder (made below)."""


def _make(case: Path):
    def run(self: unittest.TestCase) -> None:
        expect = json.loads((case / "expect.json").read_text(encoding="utf-8"))
        if case.name.startswith("js_") and not node_ready():
            if os.environ.get("TEST_GUARD_REQUIRE_JS") == "1":
                self.fail("Node and TEST_GUARD_MODULES are needed for the JavaScript cases")
            self.skipTest("no Node or TEST_GUARD_MODULES")
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp) / "repo"
            base, head = build_repo(case, repo)
            code, rules, text = judge(repo, base, head, expect.get("body", ""))
        FIXTURE_REPORTS[case.name] = text
        self.assertEqual(rules, expect["rules"], text)
        self.assertEqual(code, expect["exit"], text)
        # The reason, not only the rule: each text of "says" is in a listed change, and none of "says_not" is.
        rows = "\n".join(line for line in text.splitlines() if re.match(r"^\| [a-z]", line))
        for part in expect.get("says", []):
            self.assertIn(part, rows, text)
        for part in expect.get("says_not", []):
            self.assertNotIn(part, rows, text)

    return run


for _case in sorted(p for p in FIXTURES.iterdir() if p.is_dir()):
    setattr(Fixtures, f"test_{_case.name}", _make(_case))


class Reason(unittest.TestCase):
    def test_a_line_with_a_reason(self) -> None:
        self.assertTrue(core.reason_in("Text\n\nTest change: the old limit was wrong\n")[0])

    def test_a_list_item_or_quote_is_fine(self) -> None:
        self.assertTrue(core.reason_in("- Test change: the check moved into its own file")[0])

    def test_no_line(self) -> None:
        self.assertFalse(core.reason_in("Nothing here")[0])

    def test_empty_words_do_not_count(self) -> None:
        for text in ("Test change:", "Test change: none", "Test change: n/a", "Test change: <why>"):
            self.assertFalse(core.reason_in(text)[0], text)

    def test_only_the_body_counts_not_a_word_inside_a_sentence(self) -> None:
        self.assertFalse(core.reason_in("I made a Test change: of sorts")[0])


class Expandable(unittest.TestCase):
    def test_a_new_rule_is_a_new_file_and_nothing_else(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "guard"
            shutil.copytree(GUARD_DIR, copy, ignore=shutil.ignore_patterns("tests", "__pycache__"))
            (copy / "rules" / "zz_extra.py").write_text(
                "from core import Finding, rule\n\n\n@rule('extra', 'a rule added as one file')\n"
                "def check(change):\n    return [Finding('extra-rule', change.path, None, 'seen')] if change.path.endswith('.txt') else []\n",
                encoding="utf-8",
            )
            repo = Path(tmp) / "repo"
            base, head = build_repo(FIXTURES / "ordinary_change", repo)
            (repo / "note.txt").write_text("x\n", encoding="utf-8")
            _run(*GIT, "add", "-A", cwd=repo)
            _run(*GIT, "commit", "-q", "-m", "more", cwd=repo)
            code, rules, text = judge(repo, base, "HEAD", "", guard_dir=copy)
        self.assertEqual(rules, ["extra-rule"], text)
        self.assertEqual(code, 1, text)

    def test_a_new_file_named_like_a_library_module_does_not_shadow_it(self) -> None:
        """A file added to the guard's folder (yaml.py, tomllib.py, difflib.py) must not be imported in the library's place."""
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "guard"
            shutil.copytree(GUARD_DIR, copy, ignore=shutil.ignore_patterns("tests", "__pycache__"))
            for name in ("yaml", "tomllib", "difflib", "argparse"):
                (copy / f"{name}.py").write_text("raise SystemExit('shadowed by a file of the guard folder')\n", encoding="utf-8")
            repo = Path(tmp) / "repo"
            base, head = build_repo(FIXTURES / "workflow_check_command_removed", repo)
            code, rules, text = judge(repo, base, head, "", guard_dir=copy)
        self.assertEqual(rules, ["workflow-check-removed"], text)
        self.assertEqual(code, 1, text)

    def test_every_rule_file_registers_itself(self) -> None:
        core.load_rules()
        names = {r.name for r in core.RULES}
        for expected in ("tests", "limit", "allow-list", "workflow", "guard-changed"):
            self.assertIn(expected, names)
        self.assertIn("rs", core.UNITS)
        self.assertIn("py", core.UNITS)
        self.assertIn("mjs", core.UNITS)


# ---- parity with the guard on the base branch --------------------------------------------------------------
#
# The guard's findings are the base branch's rules' findings plus the new rules' findings, minus only narrow named
# exceptions whose test is exact (an exact flag name; an allow turned into an expect of the same lint on the same
# item; the same path written another way or covered by a glob; a Python helper whose name starts with test and that
# holds no test; an include entry with keys added). This runs the guard that is on the base branch (taken from git:
# the commit where this branch left origin/main) and this one over every fixture and over the cases reviewers wrote
# (reviewer_cases.json: workflows, Rust and Cargo.toml changes, each judged as a single file), and fails when the old
# guard reports a finding, by its kind and its place (rule, file, line, and the step or job it is about), that this one
# does not, unless the case is listed below with its reason (the reason a fixture stays quiet is its own expect.json:
# a "baseline_false_alarm" saying why). Where git has no base (a shallow checkout) the test is skipped, or fails if
# TEST_GUARD_REQUIRE_BASELINE=1; the job that runs these tests fetches the whole history and sets it.
# TEST_GUARD_BASELINE=<a tools/test-guard folder> names the old guard directly.

REVIEWER_CASES = HERE / "reviewer_cases.json"
PARITY_RUNNER = HERE / "parity_run.py"

# Reviewer cases where the old guard reports something this one does not, and rightly: case name -> why. Each is one of
# the named exceptions.
ACCEPTED_FALSE_ALARMS: dict[str, str] = {
    "b075 ignore-rust-version": "the exact flag `--ignore-rust-version` ignores a toolchain version and leaves no test out (the one `--ignore...` flag that is neutral)",
    "b210 fail-under raised timeout lowered": "the number after `--cov-fail-under` is a coverage floor, so raising it is stricter; the old guard read it as a raised timeout because the line names one",
}

PLACE = re.compile(r"(step `[^`]*` of job `[^`]*`|job `[^`]*`)")
ROW = re.compile(r"^\| ([a-z][a-z-]*) \| `([^`]*)`(?: line (\d+))? \| (.*) \|$")


def place_of(what: str) -> str:
    found = PLACE.search(what)
    return found.group(1) if found else ""


def finding_keys(findings) -> Counter:
    """(rule, file, line, the step or job it is about) of each finding, counted."""
    return Counter((rule, path, line, place_of(what)) for rule, path, line, what in findings)


def findings_in_report(text: str):
    out = []
    for line in text.splitlines():
        found = ROW.match(line)
        if found:
            out.append((found.group(1), found.group(2), int(found.group(3)) if found.group(3) else None, found.group(4)))
    return out


def baseline_guard(into: Path) -> Path | None:
    """The guard folder of the base branch, written under `into` (None where git has no base commit)."""
    named = os.environ.get("TEST_GUARD_BASELINE")
    if named:
        return Path(named)
    root = GUARD_DIR.parent.parent
    for ref in ("origin/main", "main"):
        done = subprocess.run(["git", "-c", "safe.directory=*", "-C", str(root), "merge-base", ref, "HEAD"], capture_output=True, text=True, check=False)
        if done.returncode == 0 and done.stdout.strip():
            base = done.stdout.strip()
            break
    else:
        return None
    packed = subprocess.run(["git", "-c", "safe.directory=*", "-C", str(root), "archive", "--format=tar", base, "tools/test-guard"], capture_output=True, check=False)
    if packed.returncode != 0:
        return None
    import io
    import tarfile

    with tarfile.open(fileobj=io.BytesIO(packed.stdout)) as archive:
        archive.extractall(into)  # noqa: S202 (what git archive wrote from a commit of this repository)
    return into / "tools" / "test-guard"


def _findings(guard_dir: Path, cases_file: Path) -> list[list]:
    done = subprocess.run([sys.executable, str(PARITY_RUNNER), str(guard_dir), str(cases_file)], capture_output=True, text=True, check=False)
    if done.returncode != 0:
        raise AssertionError(f"the parity runner failed on {guard_dir}: {done.stderr[-400:]}")
    return json.loads(done.stdout)


class Parity(unittest.TestCase):
    base: Path | None = None
    tmp: tempfile.TemporaryDirectory | None = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.tmp = tempfile.TemporaryDirectory()
        cls.base = baseline_guard(Path(cls.tmp.name))
        if cls.base is None:
            if os.environ.get("TEST_GUARD_REQUIRE_BASELINE") == "1":
                raise AssertionError("TEST_GUARD_REQUIRE_BASELINE=1 and git has no base commit (a shallow checkout?)")
            raise unittest.SkipTest("no base commit in git: the parity test needs the history")

    @classmethod
    def tearDownClass(cls) -> None:
        if cls.tmp is not None:
            cls.tmp.cleanup()

    def test_every_finding_of_the_old_guard_on_a_reviewer_case_is_still_made(self) -> None:
        assert self.base is not None
        cases = json.loads(REVIEWER_CASES.read_text(encoding="utf-8"))
        names = [c["name"] for c in cases]
        self.assertEqual(len(names), len(set(names)), "the names of the reviewer cases are not unique")
        old, new = _findings(self.base, REVIEWER_CASES), _findings(GUARD_DIR, REVIEWER_CASES)
        failed = [f"{c['name']}: a rule failed: {a}" for c, a in zip(cases, new) if [x for x in a if x[0].startswith("EXC")]]
        self.assertEqual(failed, [])
        missing = []
        for case, before, after in zip(cases, old, new):
            lost = finding_keys(before) - finding_keys(after)
            if lost and case["name"] not in ACCEPTED_FALSE_ALARMS:
                missing.append(f"{case['name']}: {sorted(lost, key=str)}")
        self.assertEqual(missing, [], "the guard on the base branch makes these findings and this one does not")
        stale = [name for name in ACCEPTED_FALSE_ALARMS if name not in names]
        self.assertEqual(stale, [], "a case in ACCEPTED_FALSE_ALARMS that is not in reviewer_cases.json")

    def test_every_finding_of_the_old_guard_on_a_fixture_is_still_made(self) -> None:
        assert self.base is not None
        base = self.base
        from concurrent.futures import ThreadPoolExecutor

        def both(case: Path):
            expect = json.loads((case / "expect.json").read_text(encoding="utf-8"))
            if case.name.startswith("js_") and not node_ready():
                return case.name, None, None, expect
            with tempfile.TemporaryDirectory() as tmp:
                repo = Path(tmp) / "repo"
                head, tip = build_repo(case, repo)
                old = judge(repo, head, tip, "", guard_dir=base)[2]
                new = FIXTURE_REPORTS.get(case.name) or judge(repo, head, tip, "", guard_dir=GUARD_DIR)[2]
            return case.name, findings_in_report(old), findings_in_report(new), expect

        cases = sorted(p for p in FIXTURES.iterdir() if p.is_dir())
        with ThreadPoolExecutor(max_workers=6) as pool:
            results = list(pool.map(both, cases))
        unexplained = []
        for name, old, new, expect in results:
            if old is None:
                continue
            lost = finding_keys(old) - finding_keys(new)
            if lost and not expect.get("baseline_false_alarm"):
                unexplained.append(f"{name}: {sorted(lost, key=str)}")
        self.assertEqual(
            unexplained,
            [],
            'the guard on the base branch makes these findings and this one does not; a fixture that is meant to be quiet says why in expect.json ("baseline_false_alarm")',
        )


if __name__ == "__main__":
    unittest.main()
