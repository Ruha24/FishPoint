import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import cafe


class CafeScheduleTest(unittest.TestCase):
    def test_schedule_is_independent_of_application_start(self):
        for minute in (2, 17, 32, 47, 62):
            slot = minute * 60
            for elapsed in (0, 1, 180, 719, 899):
                with self.subTest(slot=slot, elapsed=elapsed):
                    self.assertEqual(cafe._next_run(slot + elapsed), slot + 900)

    def test_poll_and_network_retry_never_replace_countdown(self):
        with patch.object(cafe.time, "time", return_value=37 * 60), \
             patch.object(cafe.time, "monotonic", return_value=100), \
             patch.object(cafe.updater, "base_url", return_value="https://example.org/"), \
             patch.object(cafe.updater, "is_collector", return_value=False), \
             patch.object(cafe, "_read", return_value={"at": 0, "groups": []}):
            for delay, error in ((15, None), (1, None), (-1, None), (15, "offline")):
                with patch.object(cafe, "_schedule", (100 + delay, 2, error)):
                    state = cafe.current()
                    self.assertEqual(state["refreshAt"], (47 * 60 - 2) * 1000)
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
