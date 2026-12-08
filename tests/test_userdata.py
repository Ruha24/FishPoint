"""Файл личных данных и проверка «есть ли что публиковать»."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import autopublish  # noqa: E402
import server  # noqa: E402


class UserFile(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        d = Path(self.tmp.name)
        self.old = (server.DATA, server.USER, server.USER_BACKUPS)
        server.DATA, server.USER, server.USER_BACKUPS = d, d / "user.json", d / "backup"

    def tearDown(self):
        server.DATA, server.USER, server.USER_BACKUPS = self.old
        self.tmp.cleanup()

    def test_roundtrip_and_daily_backup(self):
        self.assertIsNone(server.read_user())
        server.write_user({"v": 1, "favs": ["a"]})
        server.write_user({"v": 1, "favs": ["a", "b"]})
        server.write_user({"v": 1, "favs": ["c"]})
        self.assertEqual(server.read_user()["favs"], ["c"])
        backups = list(server.USER_BACKUPS.glob("user-*.json"))
        self.assertEqual(len(backups), 1)  # одна копия в день: первая версия дня
        self.assertEqual(json.loads(backups[0].read_text(encoding="utf-8"))["favs"], ["a"])

    def test_keeps_14_backups(self):
        server.USER_BACKUPS.mkdir()
        for i in range(20):
            (server.USER_BACKUPS / f"user-2026-01-{i + 1:02d}.json").write_text("{}", encoding="utf-8")
        server.write_user({"v": 1})
        server.write_user({"v": 1})
        self.assertEqual(len(list(server.USER_BACKUPS.glob("user-*.json"))), 14)

    def test_rejects_non_object(self):
        with self.assertRaises(ValueError):
            server.write_user(["x"])


class ContentHash(unittest.TestCase):
    def test_order_does_not_matter(self):
        with tempfile.TemporaryDirectory() as d:
            old = autopublish.DATA
            autopublish.DATA = Path(d)
            f = Path(d) / "spots.json"
            try:
                f.write_text(json.dumps({"generatedAt": "1", "spots": [
                    {"id": "a", "posts": [{"id": 1}, {"id": 2}]}, {"id": "b", "posts": [{"id": 3}]}]}), encoding="utf-8")
                h1 = autopublish.content_hash()
                f.write_text(json.dumps({"generatedAt": "2", "spots": [
                    {"id": "b", "posts": [{"id": 3}]}, {"id": "a", "posts": [{"id": 2}, {"id": 1}]}]}), encoding="utf-8")
                self.assertEqual(autopublish.content_hash(), h1)
                f.write_text(json.dumps({"spots": [{"id": "a", "posts": [{"id": 1}, {"id": 2}, {"id": 9}]}, {"id": "b", "posts": [{"id": 3}]}]}), encoding="utf-8")
                self.assertNotEqual(autopublish.content_hash(), h1)
            finally:
                autopublish.DATA = old


if __name__ == "__main__":
    unittest.main()
