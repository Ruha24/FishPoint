import contextlib
import io
import json
import tempfile
import time
import unittest
from email.message import Message
from pathlib import Path
from unittest.mock import Mock, call, patch

import cafe_collect
import cloud_collect
import cloud_login
import cloud_points
import farmtrof_capture
import farmtrof_parse


def feed(*numbers, cursor=None):
    return {"ok": True, "posts": [{"site_post_id": n} for n in numbers],
            "paging": {"has_more": cursor is not None, "next_cursor": cursor}}


def connection(payload, status=200, mime="application/json; charset=utf-8"):
    headers = Message()
    headers["Content-Type"] = mime
    headers["Set-Cookie"] = "session=first-page"
    if 300 <= status < 400:
        headers["Location"] = cloud_login.SITE + "/pages/login.php"
    response = Mock(status=status, headers=headers)
    response.read.return_value = payload if isinstance(payload, bytes) else json.dumps(payload).encode()
    client = Mock()
    client.getresponse.return_value = contextlib.nullcontext(response)
    return client


class SeparateCollectionTests(unittest.TestCase):
    def setUp(self):
        stack = contextlib.ExitStack()
        self.addCleanup(stack.close)
        self.log = stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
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
        self.browser = Mock()
        self.page = self.browser.new_page.return_value
        self.page.goto.side_effect = self.navigate
        self.page.evaluate.return_value = self.orders
        self.accounts = [("основной", "user@example.org", "dummy"),
                         ("резервный", "other@example.org", "unused")]
        self.wait = stack.enter_context(patch.object(cloud_points.time, "sleep"))
        stack.enter_context(patch.object(cloud_points.updater, "_ssl_context"))
        self.http = stack.enter_context(patch.object(cloud_points.http.client, "HTTPSConnection"))
        self.first = connection(feed(43, 42))
        self.http.side_effect = [self.first]
        self.events = Mock()
        self.events.attach_mock(self.page.close, "close")
        self.events.attach_mock(self.http, "connect")

    def navigate(self, url, **kwargs):
        self.page.url = url
        return Mock(status=200, ok=True)

    def run_collection(self, ready=True):
        return cloud_collect.collect(self.browser, self.accounts, ready)

    def test_cafe_closes_before_anonymous_points_on_every_page(self):
        first = connection(feed(44, 43, cursor="a+/b=&"))
        second = connection(feed(43, 42))
        self.http.side_effect = [first, second]
        self.assertTrue(self.run_collection())
        self.browser.new_page.assert_called_once()
        self.assertEqual(self.browser.new_page.call_args.kwargs["service_workers"], "block")
        self.assertEqual([c.args[0] for c in self.page.goto.call_args_list], [
            cloud_login.SITE + "/pages/" + p + ".php" for p in ("login", "cafe")])
        self.page.wait_for_function.assert_called_once()
        self.page.evaluate.assert_called_once_with(cafe_collect.COLLECT)
        self.assertEqual([c[0] for c in self.events.mock_calls], ["close", "connect", "connect"])
        for request in self.http.call_args_list:
            self.assertEqual(request.args, ("rr4farmtrof.com",))
        for client, suffix in ((first, ""), (second, "&cursor=a%2B%2Fb%3D%26")):
            client.request.assert_called_once()
            request = client.request.call_args
            self.assertEqual(request.args, ("GET", "/assets/data/points-page-v1.json?days=0" + suffix))
            headers = {key.lower(): value for key, value in request.kwargs["headers"].items()}
            self.assertEqual(headers["accept"], "application/json")
            self.assertNotIn("cookie", headers)
            self.assertNotIn("authorization", headers)
            self.assertNotIn("first-page", str(request))
            for _, email, password in self.accounts:
                for value in (email, password):
                    self.assertNotIn(value, str(request))
                    self.assertNotIn(value, self.log.getvalue())
            client.close.assert_called_once()
        self.wait.assert_called_once_with(2.5)
        self.assertEqual(json.loads(Path("dist/cafe.json").read_bytes())["groups"][0]["name"], "Куори")
        self.assertEqual(set(farmtrof_parse.raw_posts()), {"post:43", "post:44"})

    def test_points_route_is_blocked_before_login(self):
        self.assertTrue(self.run_collection())
        self.page.context.route.assert_called_once()
        pattern, handler = self.page.context.route.call_args.args
        self.assertEqual(pattern, "**/assets/data/points-page-v1.json*")
        methods = [c[0] for c in self.page.mock_calls]
        self.assertLess(methods.index("context.route"), methods.index("goto"))
        route = Mock()
        handler(route)
        self.assertEqual(route.mock_calls, [call.abort()])

    def test_partial_cafe_keeps_points(self):
        self.orders["missed"] = ["Сура"]
        self.assertFalse(self.run_collection())
        self.assertFalse(Path("dist/cafe.json").exists())
        self.assertTrue(farmtrof_parse.raw_posts())

    def test_failed_points_keep_cafe(self):
        self.first.getresponse.side_effect = TimeoutError()
        self.assertFalse(self.run_collection())
        self.http.assert_called_once()
        self.first.close.assert_called_once()
        self.assertTrue(Path("dist/cafe.json").exists())
        self.assertFalse(farmtrof_parse.raw_posts())

    def test_blocked_second_page_keeps_cafe_and_prior_posts_without_partial_save(self):
        farmtrof_capture.save(cloud_login.SITE + cloud_points.FEED, json.dumps(feed(41)))
        self.http.side_effect = [connection(feed(43, cursor="next")), connection({}, status=403)]
        self.assertFalse(self.run_collection())
        self.browser.new_page.assert_called_once()
        self.assertEqual(self.http.call_count, 2)
        self.assertTrue(Path("dist/cafe.json").exists())
        self.assertEqual(set(farmtrof_parse.raw_posts()), {"post:41"})

    def test_missing_database_does_not_trigger_full_scan(self):
        self.assertFalse(self.run_collection(ready=False))
        self.assertTrue(Path("dist/cafe.json").exists())
        self.page.evaluate.assert_called_once()
        self.page.close.assert_called_once()
        with self.assertRaises(RuntimeError):
            cloud_points.collect(known=[])
        self.http.assert_not_called()

    def test_no_second_login_on_rejection(self):
        with patch.object(cloud_login, "login", side_effect=TimeoutError()) as login:
            with self.assertRaises(cloud_login.CollectionError):
                self.run_collection()
        login.assert_called_once()
        self.page.evaluate.assert_not_called()
        self.http.assert_not_called()

    def test_restricted_section_stops_collection(self):
        def restrict(url, **kwargs):
            self.page.url = url
            return Mock(status=429, ok=False) if url.endswith("/cafe.php") else Mock(status=200, ok=True)
        self.page.goto.side_effect = restrict
        with self.assertRaisesRegex(cloud_login.CollectionError, "429"):
            self.run_collection()
        self.page.evaluate.assert_not_called()
        self.assertEqual(self.page.goto.call_count, 2)
        self.page.close.assert_called_once()
        self.http.assert_not_called()

    def test_expired_session_does_not_trigger_login(self):
        def expired(url, **kwargs):
            return self.navigate(cloud_login.SITE + "/pages/login.php")
        self.page.goto.side_effect = expired
        with self.assertRaisesRegex(cloud_login.CollectionError, "перенаправил"):
            self.run_collection()
        self.page.wait_for_function.assert_called_once()
        self.page.evaluate.assert_not_called()
        self.page.close.assert_called_once()
        self.http.assert_not_called()

    def test_public_feed_does_not_follow_redirects_or_retry_refusals(self):
        for status in (301, 302, 307, 308, 401, 403, 429, 503):
            with self.subTest(status=status):
                client = connection(feed(43), status=status)
                self.http.reset_mock()
                self.http.side_effect = [client]
                with self.assertRaisesRegex(RuntimeError, f"HTTP {status}"):
                    cloud_points.collect()
                self.http.assert_called_once()
                client.request.assert_called_once()
                client.close.assert_called_once()
        self.browser.new_page.assert_not_called()
        self.wait.assert_not_called()

    def test_public_feed_rejects_wrong_content_type_invalid_json_and_oversized_response(self):
        for reason, client in (("mime", connection({}, mime="text/html")),
                               ("json", connection(b"not-json")),
                               ("size", connection(b" " * 63 + b"{}"))):
            with self.subTest(reason=reason), patch.object(cloud_points, "MAX_BYTES", 64):
                self.http.side_effect = [client]
                with self.assertRaises(ValueError):
                    cloud_points.fetch_page(None)
                client.close.assert_called_once()

    def test_incomplete_feed_and_stuck_cursor_are_rejected(self):
        for data in ({"ok": False}, {"ok": True, "posts": []}, feed(cursor="more"),
                     feed(42, cursor=""), dict(feed(43), posts=[{}]), dict(feed(43), posts=[None]),
                     dict(feed(43), paging={"has_more": "false"})):
            with self.subTest(data=data), patch.object(cloud_points, "fetch_page", return_value=data) as fetch:
                with self.assertRaises(ValueError):
                    cloud_points.collect()
                fetch.assert_called_once_with(None)
        with patch.object(cloud_points, "fetch_page", return_value=feed(43, cursor="loop")) as fetch:
            with self.assertRaises(ValueError):
                cloud_points.collect()
            self.assertEqual(fetch.call_args_list, [call(None), call("loop")])

    def test_known_pages_stop_at_two_in_a_row_and_progress_counts_all_rows(self):
        pages = [feed(42, cursor="a"), feed(43, 43, cursor="b"), feed(42, cursor="c"), feed(42, cursor="d")]
        progress = Mock()
        with patch.object(cloud_points, "fetch_page", side_effect=pages):
            result = cloud_points.collect(progress=progress)
        self.assertEqual(result, {"pages": 4, "total": 5, "reason": "caught-up", "posts": [{"site_post_id": 43}]})
        self.assertEqual(progress.call_args_list, [call(1, 1), call(2, 3), call(3, 4), call(4, 5)])
        self.assertEqual(self.wait.call_args_list, [call(2.5)] * 3)

    def test_page_limits_abort_before_partial_results_are_saved(self):
        for requested, maximum in ((1, 2), (3, 2)):
            pages = [feed(43, cursor="a"), feed(44, cursor="b")]
            with self.subTest(requested=requested), patch.object(cloud_points, "PAGE_LIMIT", maximum), \
                    patch.object(cloud_points, "fetch_page", side_effect=pages) as fetch:
                with self.assertRaisesRegex(RuntimeError, "предел"):
                    cloud_points.collect(max_pages=requested)
                self.assertEqual(fetch.call_count, min(maximum, requested))
        self.assertFalse(farmtrof_parse.raw_posts())

    def test_local_cafe_watcher_ignores_points_from_browser(self):
        watcher = farmtrof_capture.Watcher(0)
        watcher.call = Mock()
        for path in (cloud_points.FEED, "/pages/cafe_data.php"):
            watcher.handle({"method": "Network.responseReceived", "params": {
                "type": "Fetch", "requestId": path, "response": {"url": cloud_login.SITE + path + "?days=0"}}})
            watcher.handle({"method": "Network.loadingFinished", "params": {"requestId": path}})
        watcher.call.assert_called_once()
        self.assertEqual(watcher.call.call_args.args[:2],
                         ("Network.getResponseBody", {"requestId": "/pages/cafe_data.php"}))
