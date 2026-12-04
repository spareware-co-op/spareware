"""Tests of the contributor map's asking of GitHub's GraphQL API, against a stand-in server on this
machine that gives the answers each test sets out (#1541: one 502 from GitHub failed a pull
request's checks).

Run: python tools/contributor-map/test_build.py (standard library only; no network).
"""
import contextlib
import http.server
import io
import json
import os
import sys
import threading
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build  # noqa: E402


def page(numbers, cursor=None):
    """A good answer: one page of merged pull requests, with the cursor of a next page if any."""
    return 200, {"data": {"repository": {"pullRequests": {
        "pageInfo": {"hasNextPage": cursor is not None, "endCursor": cursor},
        "nodes": [{"number": n, "title": f"pull request {n}", "mergedAt": "2026-12-01T00:00:00Z",
                   "author": {"login": "someone"},
                   "files": {"nodes": [{"path": "README.md", "additions": n, "deletions": 1}]}} for n in numbers]}}}}


GATEWAY = "<html><body><h1>502 Bad Gateway</h1></body></html>"


class StandIn(http.server.BaseHTTPRequestHandler):
    """Answers each POST with the next of the server's answers, and keeps what was asked."""

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.asked.append({"auth": self.headers["Authorization"], **asked})
        status, body = self.server.answers.pop(0)
        words = (body if isinstance(body, str) else json.dumps(body)).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Length", str(len(words)))
        self.end_headers()
        self.wfile.write(words)

    def log_message(self, *args):
        pass


class Asking(unittest.TestCase):
    def setUp(self):
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), StandIn)
        self.server.asked, self.server.answers = [], []
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.waits = []
        for name, value in (("GRAPHQL_URL", f"http://127.0.0.1:{self.server.server_port}/graphql"),
                            ("sleep", self.waits.append), ("REPO", "an-owner/a-repo")):
            patch = mock.patch.object(build, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        env = mock.patch.dict(os.environ, {"GH_TOKEN": "a-token"})
        env.start()
        self.addCleanup(env.stop)

    def answers(self, *answers):
        self.server.answers.extend(answers)

    def test_a_502_then_a_good_answer_is_asked_again_and_passes(self):
        self.answers((502, GATEWAY), page([7]))
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            prs = build.merged_prs()
        self.assertEqual(prs, [{"n": 7, "t": "pull request 7", "at": "2026-12-01T00:00:00Z", "by": "someone",
                                "files": [("README.md", 8)]}])
        self.assertEqual(len(self.server.asked), 2)
        self.assertEqual(self.waits, [build.WAITS[0]])
        self.assertEqual(said.getvalue(), f"GitHub's GraphQL API answered HTTP 502; asking again in {build.WAITS[0]} s\n")

    def test_a_503_and_a_504_are_asked_again_too(self):
        self.answers((503, "unavailable"), (504, "gateway timeout"), page([7]))
        self.assertEqual([pr["n"] for pr in build.merged_prs()], [7])
        self.assertEqual(self.waits, list(build.WAITS[:2]))

    def test_a_401_fails_at_once_with_its_words(self):
        self.answers((401, {"message": "Bad credentials"}), page([7]))
        with self.assertRaises(SystemExit) as failed:
            build.merged_prs()
        self.assertIn("HTTP 401", str(failed.exception))
        self.assertIn("Bad credentials", str(failed.exception))
        self.assertEqual((len(self.server.asked), self.waits), (1, []))

    def test_other_failures_of_the_server_fail_at_once(self):
        for status in (500, 501, 505):
            with self.subTest(status=status):
                self.server.asked.clear()
                self.server.answers[:] = [(status, f"answer {status}"), page([7])]
                with self.assertRaises(SystemExit) as failed:
                    build.merged_prs()
                self.assertIn(f"HTTP {status}", str(failed.exception))
                self.assertIn(f"answer {status}", str(failed.exception))
                self.assertEqual((len(self.server.asked), self.waits), (1, []))

    def test_502_every_time_fails_with_its_words_after_each_wait_growing(self):
        self.answers(*[(502, GATEWAY)] * (len(build.WAITS) + 1))
        with self.assertRaises(SystemExit) as failed:
            build.merged_prs()
        self.assertIn("HTTP 502", str(failed.exception))
        self.assertIn("502 Bad Gateway", str(failed.exception))
        self.assertEqual(len(self.server.asked), len(build.WAITS) + 1)
        self.assertEqual(self.waits, list(build.WAITS))
        self.assertGreater(len(self.waits), 2)
        self.assertTrue(all(a < b for a, b in zip(self.waits, self.waits[1:])), self.waits)

    def test_errors_in_a_good_answer_fail_at_once_with_their_words(self):
        self.answers((200, {"errors": [{"message": "Something went wrong"}]}), page([7]))
        with self.assertRaises(SystemExit) as failed:
            build.merged_prs()
        self.assertIn("Something went wrong", str(failed.exception))
        self.assertEqual((len(self.server.asked), self.waits), (1, []))

    def test_each_page_is_asked_for_after_the_last_one_with_the_token(self):
        self.answers(page([7, 8], cursor="after-8"), page([9]))
        self.assertEqual([pr["n"] for pr in build.merged_prs()], [7, 8, 9])
        self.assertEqual([asked["variables"] for asked in self.server.asked],
                         [{"owner": "an-owner", "name": "a-repo", "cursor": None},
                          {"owner": "an-owner", "name": "a-repo", "cursor": "after-8"}])
        self.assertEqual({asked["auth"] for asked in self.server.asked}, {"bearer a-token"})
        self.assertEqual({asked["query"] for asked in self.server.asked}, {build.QUERY})


class Token(unittest.TestCase):
    def test_the_workflows_token_first_then_the_github_clis_sign_in(self):
        with mock.patch.dict(os.environ, {"GH_TOKEN": "from-the-workflow", "GITHUB_TOKEN": "second"}):
            self.assertEqual(build.token(), "from-the-workflow")
        with mock.patch.dict(os.environ, {"GITHUB_TOKEN": "second"}):
            os.environ.pop("GH_TOKEN", None)
            self.assertEqual(build.token(), "second")
        asked = []
        with mock.patch.dict(os.environ, {}), mock.patch.object(build, "run", lambda *args: asked.append(args) or "signed-in\n"):
            os.environ.pop("GH_TOKEN", None)
            os.environ.pop("GITHUB_TOKEN", None)
            self.assertEqual(build.token(), "signed-in")
        self.assertEqual(asked, [("gh", "auth", "token")])


if __name__ == "__main__":
    unittest.main()
