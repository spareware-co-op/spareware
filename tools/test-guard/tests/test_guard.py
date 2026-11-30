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
from pathlib import Path

HERE = Path(__file__).resolve().parent
GUARD_DIR = HERE.parent
sys.path.insert(0, str(GUARD_DIR))
import core  # noqa: E402

FIXTURES = HERE / "fixtures"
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
# A change to the guard must not stop it seeing what it saw. This runs the guard that is on the base branch (taken
# from git: the commit where this branch left origin/main) and this one over every fixture and over the cases a
# reviewer wrote (reviewer_cases.json: workflows, Rust and Cargo.toml changes, each judged as a single file), and
# fails when the old guard reports a case and this one does not, unless the case is listed below with its reason
# (the reason a fixture stays quiet is its own expect.json: an exit of 0, and a "baseline_false_alarm" saying why).
# Where git has no base (a shallow checkout) the test is skipped, or fails if TEST_GUARD_REQUIRE_BASELINE=1; the
# job that runs these tests fetches the whole history and sets it.
# TEST_GUARD_BASELINE=<a tools/test-guard folder> names the old guard directly.

REVIEWER_CASES = HERE / "reviewer_cases.json"
PARITY_RUNNER = HERE / "parity_run.py"

# Reviewer cases the old guard reports, this one does not, and rightly: each a false alarm the old guard had.
ACCEPTED_FALSE_ALARMS = {
    "169 allow(clippy::x) -> allow(x) prefix strip": "the same lint written without its `clippy::` prefix is the same allowance; the old guard read it as a new one",
}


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


def _flagged(guard_dir: Path, cases_file: Path) -> list[list]:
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

    def test_every_reviewer_case_the_old_guard_reports_is_reported(self) -> None:
        assert self.base is not None
        cases = json.loads(REVIEWER_CASES.read_text(encoding="utf-8"))
        names = [c["name"] for c in cases]
        self.assertEqual(len(names), len(set(names)), "the names of the reviewer cases are not unique")
        old, new = _flagged(self.base, REVIEWER_CASES), _flagged(GUARD_DIR, REVIEWER_CASES)
        for case, before, after in zip(cases, old, new):
            self.assertFalse([x for x in after if x[0].startswith("EXC")], f"{case['name']}: a rule failed: {after}")
        missed = [c["name"] for c, before, after in zip(cases, old, new) if before and not after and c["name"] not in ACCEPTED_FALSE_ALARMS]
        self.assertEqual(missed, [], "the guard on the base branch reports these cases and this one does not")
        stale = [name for name in ACCEPTED_FALSE_ALARMS if name not in names]
        self.assertEqual(stale, [], "a case in ACCEPTED_FALSE_ALARMS that is not in reviewer_cases.json")

    def test_every_fixture_the_old_guard_reports_is_reported(self) -> None:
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
                old = judge(repo, head, tip, "", guard_dir=base)[1]
                new = judge(repo, head, tip, "", guard_dir=GUARD_DIR)[1]
            return case.name, old, new, expect

        cases = sorted(p for p in FIXTURES.iterdir() if p.is_dir())
        with ThreadPoolExecutor(max_workers=6) as pool:
            results = list(pool.map(both, cases))
        silent_now = [(name, expect) for name, old, new, expect in results if old and not new]
        unexplained = [name for name, expect in silent_now if expect["exit"] != 0 or not expect.get("baseline_false_alarm")]
        self.assertEqual(
            unexplained,
            [],
            'the guard on the base branch reports these fixtures and this one does not; a fixture that is meant to be quiet says why in expect.json ("baseline_false_alarm")',
        )


if __name__ == "__main__":
    unittest.main()
