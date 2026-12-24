import json
import os
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest.mock import patch

import cafe
import cafe_watch


class HourlyCollectionTest(unittest.TestCase):
    def test_single_workflow_and_account(self):
        workflows = Path(__file__).resolve().parents[1] / ".github" / "workflows"
        src = (workflows / "cafe.yml").read_text(encoding="utf-8")
        self.assertFalse((workflows / "spots.yml").exists())
        for key in ("EMAIL", "PASSWORD"):
            self.assertIn("FARMTROF_" + key + ": ${{ secrets.FARMTROF_BACKUP_" + key + " }}", src)
            self.assertNotIn("secrets.FARMTROF_" + key, src)
        self.assertIn("cron: '50 * * * *'", src)
        self.assertIn("FAILED_LOGIN_RUN: ${{ inputs.failed_login_run }}", src)
        self.assertEqual(src.count("cron:"), 1)
        self.assertNotIn("workflow_run:", src)
        self.assertIn("name: Собрать кафе и точки ФармТрофа", src)
        self.assertEqual(src.count("python -u cloud_collect.py"), 1)
        self.assertIn("if: steps.playwright.outcome == 'success'", src)
        self.assertIn("if: steps.base.outcome == 'success'", src)

    def test_failed_attempt_counts_but_skipped_job_does_not(self):
        now = datetime.fromisoformat("2026-12-17T19:50:00+00:00").timestamp()
        def api(path):
            if "workflows" in path:
                return {"workflow_runs": [
                    dict(id=i, status="completed", updated_at="2026-12-17T19:49:00Z")
                    for i in (3, 2, 1)]}
            self.assertNotIn("runs/3/", path)
            skipped = "runs/2/" in path
            return {"jobs": [{"steps": [dict(name="Собрать кафе и точки ФармТрофа",
                started_at="2026-12-17T19:48:00Z" if skipped else "2026-12-17T19:05:00Z",
                conclusion="skipped" if skipped else "failure")]}]}
        self.assertEqual(cafe_watch.next_attempt(api, now, 3), now + 15 * 60)
        self.assertIn("Собрать заказы кафе", cafe_watch.COLLECT_STEPS)

    def test_password_change_only_excludes_the_specified_failed_run_without_orders(self):
        now = datetime.fromisoformat("2026-12-24T14:50:00Z").timestamp()
        run = dict(id=42, status="completed", conclusion="failure", run_attempt=1,
                   updated_at="2026-12-24T14:46:00Z")
        orders = dict(name="Обновить список заказов", conclusion="skipped")
        job = dict(conclusion="failure", steps=[
            dict(name="Собрать кафе и точки ФармТрофа", started_at="2026-12-24T14:36:01Z",
                 conclusion="success"), orders])

        def api(path):
            return {"workflow_runs": [run]} if "workflows" in path else {"jobs": [job]}

        self.assertLess(cafe_watch.next_attempt(api, now, 45, "42"), now)
        for selected in ("", "43"):
            self.assertGreater(cafe_watch.next_attempt(api, now, 45, selected), now)
        for target, key, value in ((run, "run_attempt", 2), (run, "conclusion", "success"),
                                   (orders, "conclusion", "success"), (orders, "conclusion", "failure"),
                                   (job, "conclusion", "success")):
            with self.subTest(key=key, value=value), patch.dict(target, {key: value}):
                self.assertGreater(cafe_watch.next_attempt(api, now, 45, "42"), now)

    def test_schedule_does_not_apply_manual_password_change(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(
                os.environ, GITHUB_RUN_ATTEMPT="1", GITHUB_RUN_ID="45", FAILED_LOGIN_RUN="42",
                GITHUB_OUTPUT=str(Path(folder) / "output")), patch.object(
                cafe_watch, "next_attempt", return_value=0) as check:
            for event, expected in (("schedule", ""), ("workflow_dispatch", "42")):
                os.environ["GITHUB_EVENT_NAME"] = event
                cafe_watch.check_interval()
                self.assertEqual(check.call_args.args[2:], (45, expected))

    def test_retry_cannot_hide_a_recent_attempt(self):
        now = datetime.fromisoformat("2026-12-17T19:50:00+00:00").timestamp()
        def api(path):
            if "workflows" in path:
                return {"workflow_runs": [dict(id=8, status="completed", updated_at="2026-12-17T19:49:00Z")]}
            self.assertIn("filter=all", path)
            return {"jobs": [{"steps": [dict(name="Собрать кафе и точки ФармТрофа",
                    started_at=ts, conclusion=result)]} for ts, result in (
                    ("2026-12-17T19:48:00Z", "skipped"), ("2026-12-17T19:30:00Z", "success"))]}
        self.assertEqual(cafe_watch.next_attempt(api, now, 9), now + 40 * 60)

    def test_external_scheduler_and_manual_trigger(self):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "output"
            with patch.dict(os.environ, GITHUB_RUN_ATTEMPT="1", GITHUB_RUN_ID="1",
                            GITHUB_OUTPUT=str(output)), patch.object(cafe_watch.time, "time", return_value=5000), \
                    patch.object(cafe_watch, "next_attempt", side_effect=[7700, 5197, 4999]), \
                    patch.object(cafe_watch.time, "sleep") as sleep:
                cafe_watch.check_interval()
                self.assertFalse(output.exists())
                cafe_watch.check_interval()
                sleep.assert_called_once_with(197)
                cafe_watch.check_interval()
                self.assertEqual(output.read_text().splitlines(), ["due=true"] * 2)

    def test_watcher_waits_an_hour(self):
        assets = [dict(name="cafe.json", state="uploaded", updatedAt="2026-12-17T19:05:00Z")]
        self.assertFalse(cafe_watch.due(assets, datetime(2026, 12, 17, 20, 4, 59, tzinfo=timezone.utc)))
        self.assertTrue(cafe_watch.due(assets, datetime(2026, 12, 17, 20, 5, tzinfo=timezone.utc)))


class CafeScheduleTest(unittest.TestCase):
    def test_schedule_is_independent_of_application_start(self):
        for minute in (0, 60, 120, 1440):
            slot = minute * 60
            for elapsed in (0, 1, 180, 899, 1800, 3599):
                with self.subTest(slot=slot, elapsed=elapsed):
                    self.assertEqual(cafe._next_run(slot + elapsed), slot + 3600)

    def test_poll_and_network_retry_never_replace_countdown(self):
        with patch.object(cafe.time, "time", return_value=37 * 60), \
             patch.object(cafe.time, "monotonic", return_value=100), \
             patch.object(cafe.updater, "base_url", return_value="https://example.org/"), \
             patch.object(cafe.updater, "is_collector", return_value=False), \
             patch.object(cafe, "_read", return_value={"at": 0, "groups": []}):
            for delay, error in ((15, None), (1, None), (-1, None), (15, "offline")):
                with patch.object(cafe, "_schedule", (100 + delay, 2, error)):
                    state = cafe.current()
                    self.assertEqual(state["refreshAt"], (60 * 60 - 2) * 1000)
                    self.assertEqual(state["refreshIn"], max(1, delay))

    def test_update_between_scheduled_runs(self):
        def snapshot(at):
            return json.dumps({"at": at, "groups": [{"name": "Lake", "at": at, "orders": []}]}).encode()

        with tempfile.TemporaryDirectory() as folder, \
             patch.object(cafe, "SHARED", Path(folder) / "cafe.json"), \
             patch.object(cafe.updater, "base_url", return_value="https://example.org/"), \
             patch.object(cafe.updater, "_get_with_headers") as get:
            get.side_effect = [(snapshot(100), {"ETag": "first"}), (None, {}),
                               (snapshot(101), {"ETag": "second"}), OSError(),
                               (snapshot(100), {"ETag": "stale"})]
            self.assertEqual(cafe._download()[1], "first")
            self.assertEqual(cafe._download("first")[1], "first")
            self.assertEqual(get.call_args.kwargs["etag"], "first")
            self.assertEqual(cafe._download("first")[1], "second")
            self.assertEqual(cafe._read(cafe.SHARED)["at"], 101)
            self.assertIsNone(cafe._download("second"))
            cafe._download("second")
            self.assertEqual(cafe._read(cafe.SHARED)["at"], 101)


if __name__ == "__main__":
    unittest.main()
