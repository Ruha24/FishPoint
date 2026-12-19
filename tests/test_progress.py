import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import cafe
import server
import updater


class ProgressTests(unittest.TestCase):
    def test_deadline_is_based_on_previous_attempt(self):
        started = 1797641100000
        data = {"at": started+49000, "startedAt": started, "groups": []}
        with patch.object(cafe, "_read", return_value=data), \
             patch.object(cafe, "_schedule", (120, 0, None)), \
             patch.object(cafe.updater, "is_collector", return_value=False), \
             patch.object(cafe.updater, "base_url", return_value="https://example.org/"), \
             patch.object(cafe.time, "monotonic", return_value=110), \
             patch.object(cafe.time, "time", return_value=started/1000+3700):
            result = cafe.current()
            self.assertEqual(result["refreshAt"], started+3600000)
            self.assertFalse(result["nextEstimate"])
            self.assertEqual(result["refreshIn"], 10)
            del data["startedAt"]
            self.assertEqual(cafe.current()["refreshAt"], data["at"]+3600000)
            self.assertTrue(cafe.current()["nextEstimate"])

    def test_notes_and_journal_survive_late_writes(self):
        with tempfile.TemporaryDirectory() as d, \
             patch.object(server, "DATA", Path(d)), \
             patch.object(server, "USER", Path(d)/"user.json"), \
             patch.object(server, "USER_BACKUPS", Path(d)/"backup"), \
             patch.object(server, "_user_writes", {}):
            profile = {"v":1, "journal":[{"water":"amber"}]}
            server.accept_user_write(profile, "window", 1)
            server.accept_user_write({"id":"a","note":{"t":"25 м"}}, "window", 3, True)
            server.accept_user_write(profile, "window", 2)
            result = json.loads(server.USER.read_bytes())
            self.assertEqual(result["notes"]["a"]["t"],"25 м")
            self.assertEqual(result["journal"],profile["journal"])
            server.accept_user_write({"id":"a","note":None}, "window", 4, True)
            self.assertEqual(server.read_user()["notes"],{})

    def test_new_post_count_ignores_hidden_and_duplicate_entries(self):
        sample = {"spots":[{"waterbody":"amber","posts":[{"id":"a"},{"id":"a"},{"id":"b"}]},
                           {"waterbody":"strafnoi_prud","posts":[{"id":"other"}]}]}
        self.assertEqual(updater._post_ids(sample), {"a","b"})
