import contextlib
import io
import json
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import cloud_collect
import cloud_login
import farmtrof_capture
import farmtrof_parse


class SharedSessionTests(unittest.TestCase):
    def setUp(self):
        stack = contextlib.ExitStack()
        self.addCleanup(stack.close)
        stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
        work = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        stack.enter_context(contextlib.chdir(work))
        stack.enter_context(patch.object(farmtrof_capture, "_seen", set()))
        stack.enter_context(patch.object(farmtrof_capture, "status", {}))
        for module in (farmtrof_capture, farmtrof_parse):
            stack.enter_context(patch.object(module, "RAW", work / "raw"))
        stack.enter_context(patch.object(farmtrof_parse, "DATA", work))
        Path("spots.json").write_text(json.dumps({
            "spots": [{"posts": [{"source": "farmtrof", "id": "ft-42"}]}]
        }), encoding="utf-8")
        self.orders = {"groups": [{"name": "Куори", "orders": [
            {"fish": "Щука", "details": "1", "price": "120", "expires": int(time.time()*1000)+60000}
        ]}], "missed": []}
        self.posts = {"total": 2, "reason": "caught-up", "posts": [{"site_post_id": 43}]}
        self.browser = Mock()
        self.page = self.browser.new_page.return_value
        self.page.goto.side_effect = self.navigate
        self.accounts = [("основной", "user@example.org", "dummy"),
                         ("резервный", "other@example.org", "unused")]

    def navigate(self, url, **kwargs):
        self.page.url = url
        return Mock(status=200, ok=True)

    def run_collection(self, ready=True):
        self.page.evaluate.side_effect = [self.orders, self.posts]
        return cloud_collect.collect(self.browser, self.accounts, ready)

    def test_both_results_share_one_page_and_one_login(self):
        self.assertTrue(self.run_collection())
        self.browser.new_page.assert_called_once()
        self.assertEqual([c.args[0] for c in self.page.goto.call_args_list], [
            cloud_login.SITE + "/pages/" + p + ".php" for p in ("login", "cafe", "points")])
        self.page.wait_for_function.assert_called_once()
        self.assertEqual(self.page.evaluate.call_args.args[1], ["post:42"])
        self.assertEqual(json.loads(Path("dist/cafe.json").read_bytes())["groups"][0]["name"], "Куори")
        self.assertEqual(set(farmtrof_parse.raw_posts()), {"post:43"})

    def test_partial_cafe_keeps_points(self):
        self.orders["missed"] = ["Сура"]
        self.assertFalse(self.run_collection())
        self.assertFalse(Path("dist/cafe.json").exists())
        self.assertTrue(farmtrof_parse.raw_posts())

    def test_failed_points_keep_cafe(self):
        self.posts = TimeoutError()
        self.assertFalse(self.run_collection())
        self.assertTrue(Path("dist/cafe.json").exists())
        self.assertFalse(farmtrof_parse.raw_posts())

    def test_missing_database_does_not_trigger_full_scan(self):
        self.assertFalse(self.run_collection(ready=False))
        self.assertTrue(Path("dist/cafe.json").exists())
        self.page.evaluate.assert_called_once()

    def test_no_second_login_on_rejection(self):
        with patch.object(cloud_login, "login", side_effect=TimeoutError()) as login:
            with self.assertRaises(cloud_login.CollectionError):
                self.run_collection()
        login.assert_called_once()
        self.page.evaluate.assert_not_called()

    def test_restricted_section_stops_collection(self):
        def restrict(url, **kwargs):
            self.page.url = url
            return Mock(status=429, ok=False) if url.endswith("/cafe.php") else Mock(status=200, ok=True)
        self.page.goto.side_effect = restrict
        with self.assertRaisesRegex(cloud_login.CollectionError, "429"):
            self.run_collection()
        self.page.evaluate.assert_not_called()
        self.assertEqual(self.page.goto.call_count, 2)

    def test_expired_session_does_not_trigger_login(self):
        def expired(url, **kwargs):
            return self.navigate(cloud_login.SITE + "/pages/login.php")
        self.page.goto.side_effect = expired
        with self.assertRaisesRegex(cloud_login.CollectionError, "перенаправил"):
            self.run_collection()
        self.page.wait_for_function.assert_called_once()
        self.page.evaluate.assert_not_called()
