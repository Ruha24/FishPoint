import unittest
from unittest.mock import patch

import cloud_publish as cloud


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
