import json
import os
import tempfile
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest.mock import Mock, patch

import autopublish
import cloud_ocr
import cloud_publish


def image(char):
    return "/media/telegram/" + char * 2 + "/" + char * 64 + ".jpg"


def post(day=0, **kwargs):
    date = datetime.now(timezone.utc) - timedelta(days=day)
    return {"id": "p1", "source": "rf4map", "date": date.isoformat(), "media": [image("a")], **kwargs}


KIT = {"name": "Westhill Wingate FF130XH", "reel": "Beluga Tagara II 6000"}
FULL = {**KIT, "line": "Snake Invisible 7LB EMD 100m"}


class CloudOCRTests(unittest.TestCase):
    def test_require_both_languages_before_download(self):
        with patch.object(cloud_ocr.shutil, "which", return_value="tesseract"), \
                patch.object(cloud_ocr.subprocess, "check_output") as check:
            check.return_value = b"eng\nosd\n"
            self.assertFalse(cloud_ocr.ocr_available())
            check.return_value = b"eng\nosd\nrus\n"
            self.assertTrue(cloud_ocr.ocr_available())

    def test_only_recent_public_rf4map_media(self):
        read = Mock(return_value=FULL)
        posts = [post(source="farmtrof"), post(20), post(rod=FULL), post(media=[
            "https://rr4farmtrof.com/" + image("a"), "/media/../../a.jpg", "//other" + image("a")]),
            post(media=[image("a"), image("b")])]
        stats = cloud_ocr.enrich(posts, {}, {}, read=read)
        read.assert_called_once_with(image("b"))
        self.assertEqual(stats["matched"], 1)
        self.assertEqual(posts[-1]["rod"], {**FULL, "photo": 1, "photoHash": "b" * 64})
        with self.assertRaises(ValueError):
            cloud_ocr.read_screen("https://example.org/" + image("a"))

    def test_known_image_or_bundled_kit_needs_no_download(self):
        posts = [post(), post(id="p2"), post(id="p3", media=[image("b")])]
        cache = {"a" * 64: KIT, "b" * 64: None}
        read = Mock()
        stats = cloud_ocr.enrich(posts, cache, {"p2": FULL}, read=read)
        read.assert_not_called()
        self.assertEqual(stats["matched"], 1)
        self.assertEqual(stats["bundled"], 1)
        self.assertNotIn("rod", posts[2])

    def test_limit_negative_cache_and_stop_on_restriction(self):
        first = post(media=[image("a"), image("b"), image("c")])
        cache = {}
        read = Mock(return_value=None)
        cloud_ocr.enrich([first], cache, {}, read=read, limit=1)
        read.assert_called_once_with(image("b"))
        self.assertEqual(cache, {"b" * 64: None})
        read = Mock(side_effect=PermissionError)
        cloud_ocr.enrich([first], cache, {}, read=read)
        read.assert_called_once_with(image("c"))
        self.assertEqual(cache, {"b" * 64: None})

    def test_catalog_match_uses_one_screen(self):
        with patch.object(cloud_ocr.http.client, "HTTPSConnection") as https, \
                patch.object(cloud_ocr.subprocess, "run") as command:
            response = https.return_value.getresponse.return_value.__enter__.return_value
            response.status = 200
            response.headers.get_content_type.return_value = "image/jpeg"
            response.read.return_value = b"example"
            command.return_value.stdout = "Разобрать\nWingate FF130XH\nBeluga Tagara II 6000".encode()
            self.assertEqual(cloud_ocr.read_screen(image("a")), KIT)
            command.return_value.stdout += "\nTagara II 8000".encode()
            self.assertIsNone(cloud_ocr.read_screen(image("a")))
            command.return_value.stdout = "Разобрать\nWingate FF130XH\nSnake Invisible 7LB EMD 100m".encode()
            self.assertEqual(cloud_ocr.read_screen(image("a")), {"name": KIT["name"], "line": FULL["line"]})

    def test_select_whole_photo_and_keep_it_after_reordering(self):
        first = {"name": "Kama Comfort FD360", "hook": "APX Reactive WG #4"}
        p = post(media=[image("a"), image("b"), image("c")], rod=first)
        cache = {"b" * 64: first, "c" * 64: FULL}
        read = Mock()
        stats = cloud_ocr.enrich([p], cache, {}, read=read)
        self.assertEqual(stats["matched"], 1)
        self.assertEqual(p["rod"], {**FULL, "photo": 2, "photoHash": "c" * 64})
        read.assert_not_called()
        p["media"].reverse()
        cloud_ocr.enrich([p], cache, {}, read=read)
        self.assertEqual(p["rod"]["photoHash"], "c" * 64)
        read.assert_not_called()

    def test_partial_kit_survives_limit_without_rescanning_its_photo(self):
        p = post(media=[image("a"), image("b")])
        partial = {"name": KIT["name"], "line": FULL["line"]}
        read = Mock(return_value=partial)
        cloud_ocr.enrich([p], {}, {}, read=read, limit=1)
        self.assertEqual(p["rod"], {**partial, "photo": 1, "photoHash": "b" * 64})
        read = Mock(return_value=None)
        cloud_ocr.enrich([p], {}, {}, read=read)
        read.assert_called_once_with(image("a"))
        self.assertEqual(p["rod"]["photo"], 1)

    def test_pair_without_line_wins_and_stops_downloads(self):
        partial = {"name": KIT["name"], "line": FULL["line"], "hook": "S4", "bait": "Мотыль"}
        p = post(media=[image("a"), image("b")], rod=partial)
        read = Mock(return_value=KIT)
        cloud_ocr.enrich([p], {}, {}, read=read)
        self.assertEqual(p["rod"], {**KIT, "photo": 1, "photoHash": "b" * 64})
        cloud_ocr.enrich([p], {}, {}, read=read)
        read.assert_called_once_with(image("b"))

    def test_pole_without_reel_does_not_hide_a_pair_on_another_photo(self):
        pole = {"type": "Маховое", "name": "Soul Pole 7", "line": FULL["line"], "hook": "S4"}
        p = post(media=[image("a"), image("b")], rod=pole)
        read = Mock(return_value=KIT)
        cloud_ocr.enrich([p], {}, {}, read=read)
        read.assert_called_once_with(image("b"))
        self.assertEqual(p["rod"], {**KIT, "photo": 1, "photoHash": "b" * 64})

    def test_new_rig_publishes_without_new_post_and_does_not_repeat(self):
        with tempfile.TemporaryDirectory() as work, \
                patch.dict(os.environ, GITHUB_REPOSITORY="Ruha24/FishPoint", GITHUB_ACTIONS="true"), \
                patch.object(autopublish, "DATA", Path(work)), \
                patch.object(cloud_publish.updater, "SPOTS", Path(work) / "spots.json") as file, \
                patch.object(cloud_ocr, "CACHE", Path(work) / "cache.json"), \
                patch.object(cloud_ocr, "ocr_available", return_value=False), \
                patch.object(cloud_ocr, "RIGS", Path(work) / "rigs.json") as bundled, \
                patch.object(cloud_publish.updater, "remote_manifest", return_value={"generatedAt": "1"}), \
                patch.object(cloud_publish.scraper, "main") as scrape, \
                patch.object(cloud_publish.publish, "publish") as publish:
            data = {"generatedAt": "1", "spots": [{"id": "water:1-1", "posts": [post()]}]}
            file.write_text(json.dumps(data))
            bundled.write_text(json.dumps({"p1": KIT}))

            def refresh(_):
                db = json.loads(file.read_bytes())
                db["generatedAt"] = str(int(db["generatedAt"]) + 1)
                file.write_text(json.dumps(db))

            scrape.side_effect = refresh
            cloud_publish.run()
            self.assertEqual(json.loads(file.read_bytes())["spots"][0]["posts"][0]["rod"], KIT)
            cloud_publish.run()
            publish.assert_called_once()
