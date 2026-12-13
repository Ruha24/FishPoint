import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import cloud_publish as cloud
import merge


class CollectorSync(unittest.TestCase):
    def test_merge_keeps_local_and_remote_farmtrof(self):
        def db(version, *ids):
            return {"rf4mapAt": version, "waterbodies": [{"slug": "sura", "name": "Сура"}],
                    "spots": [{"id": "sura:1-2", "waterbody": "sura", "x": 1, "y": 2,
                               "posts": [{"id": key, "source": "farmtrof" if key.startswith("ft") else "rf4map",
                                          "values": {}} for key in ids]}]}

        with tempfile.TemporaryDirectory() as d, patch.object(merge, "OUT", Path(d) / "spots.json"), \
                patch.object(merge, "RF4", Path(d) / "rf4map.json"), \
                patch.object(merge.farmtrof_parse, "raw_posts", return_value={}):
            merge.OUT.write_text(json.dumps(db("1", "old", "ft1")), encoding="utf-8")
            merge.build(remote=db("2", "new", "ft1", "ft2"))
            posts = merge.previous()["spots"][0]["posts"]
            self.assertCountEqual([p["id"] for p in posts], ["new", "ft1", "ft2"])


class CloudPublish(unittest.TestCase):
    def collect(self, count=101, farm=True, changed=True, remote="1"):
        with (
            patch.dict("os.environ", GITHUB_REPOSITORY=cloud.updater.config()["repo"]),
            patch.object(cloud.updater, "DATA") as data,
            patch.object(cloud.updater, "update"),
            patch.object(cloud, "inventory", side_effect=[
                ("1", 100, {"ft"}), ("2", count, {"ft"} if farm else set())]),
            patch.object(cloud.autopublish, "content_hash", side_effect=["a", "b" if changed else "a"]),
            patch.object(cloud.scraper, "main"),
            patch.object(cloud.updater, "remote_manifest", return_value={"generatedAt": remote}),
            patch.object(cloud.publish, "publish") as upload,
        ):
            data.exists.return_value = False
            cloud.run()
            return upload.call_count

    def test_only_upload_changes(self):
        self.assertEqual(self.collect(), 1)
        self.assertEqual(self.collect(changed=False), 0)

    def test_reject_incomplete_or_stale(self):
        for kwargs in ({"count": 89}, {"farm": False}, {"remote": "3"}):
            with self.subTest(kwargs=kwargs), self.assertRaises(RuntimeError):
                self.collect(**kwargs)
