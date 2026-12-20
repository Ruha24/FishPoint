import contextlib
import json
import sqlite3
import tempfile
import threading
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from email.message import Message
from http.client import HTTPConnection
from pathlib import Path
from unittest.mock import MagicMock, patch

import merge
import photo_cache
import photo_reader
import server
from rig_photo import read_rig


PHOTO = "a" * 64
OTHER = "b" * 64
FT_PATH = f"/media/recovery/{PHOTO}.jpg"
FARM = "https://rr4farmtrof.com" + FT_PATH
RF4 = "/media/spots/submissions/final/bb/" + OTHER + ".jpg"
JPEG = ("image/jpeg", (Path(__file__).parents[1] / "web/day.jpg").read_bytes())
WEBP = ("image/webp", (Path(__file__).parents[1] / "web/waterbodies/komarinoe.webp").read_bytes())
BASE = "Разобрать\nWingate FF130XH\nBeluga Tagara II 6000\n"
SCREEN = BASE + """Оснастка
Простая донная
Тест: 40—160 г
WH QuiverTip 1.0
Solid Materials HiPower Braid 80LB MC 300m
Express Fishing Round beII - FA О
Не1еп Van Zandt CL FIat Реаг CIay SW 70 О
Аноним Плетёный шнур 6,8 кг О
Тип: фидерный
Длина: 60 см
Zenith Etalon Mugga S1
Nature Каша перловая О
Nature Мотыль О
"""


def posts():
    return [{"posts": [
        {"id": "p1", "source": "farmtrof", "media": [FARM, FARM]},
        {"id": "p2", "source": "rf4map", "media": [RF4]},
    ]}]


class ComponentTests(unittest.TestCase):
    def test_second_reading_resolves_suffix_and_two_identical_hooks(self):
        screen = ("Разобрать\nSputnik Alfa Caster CF70UL Red\nSyberia T-Tech О\n"
                  "Сила фр. тормоза: 6,3 кг\nКрючок\nКрючок\n")
        latin = "Syberia T-Tech STT-HSR O\nUltra Treble F S4\nUltra Treble F S4"
        kit = read_rig(screen, latin)
        self.assertEqual(kit["reel"], "Syberia T-Tech STT-HSR")
        self.assertEqual(kit["hook"], "Berserk Hooks Ultra Treble F S4 + Berserk Hooks Ultra Treble F S4")
        self.assertIsNone(read_rig(screen, "Wingate FF130XH\n" + latin))
        self.assertEqual(read_rig(screen)["reel"], "Syberia T-Tech")

    def test_feeder(self):
        kit = read_rig(SCREEN)
        self.assertEqual(kit["bell"], "Express Fishing Round bell - FA")
        self.assertEqual(kit["rig"], "Простая донная")
        self.assertEqual(kit["test"], "40–160 г")
        self.assertEqual(kit["quivertip"], "WH QuiverTip 1.0")
        self.assertEqual(kit["sinker"], "Helen Van Zandt CL Flat Pear Clay SW 70")
        self.assertEqual(kit["leader"], "Плетёный шнур 6,8 кг, 60 см")
        self.assertEqual(kit["bait"], "Nature Каша перловая + Nature Мотыль")
        self.assertNotIn("Аноним", str(kit))

    def test_lures_feeder_ingredients_and_unknown_slots(self):
        kit = read_rig(BASE + "YIin-Uistin 0rig Popper 4-F006 О\nFire Tubes C-WHT О")
        self.assertEqual(kit["lure"], "Ylin-Uistin Orig Popper 4-F006")
        self.assertEqual(kit["extras"], ["Fire Tubes C-WHT"])
        kit = read_rig(BASE + "Syberia Feeder SQR 0035 О\nCraft Baits Речной рак 14 О\n"
                       "Тип: Пеллетс\nMad Mayers Речной рак О\nТип: Дип")
        self.assertEqual(kit["dip"], "Mad Mayers Речной рак")
        self.assertEqual(kit["bait"], "Craft Baits Речной рак 14 (пеллетс)")
        self.assertEqual(kit["feeder"], "Syberia Feeder SQR 0035")
        self.assertEqual(read_rig(BASE + "Грузило\nМасса: 357 г\nНаживка\nНеобязательный компонент"), read_rig(BASE))
        self.assertIsNone(read_rig("Садок\nNature Каша перловая\nТест: 40–160 г"))

    def test_float_rod_without_a_readable_model(self):
        line = "Syberia Fine Fluorocarbon 5LB 100M"
        text = f"Оснастка собрана\n{line}\nBerserk Hooks Rage Series S2 S20\n"
        self.assertIsNone(read_rig(text))
        kit = read_rig(text + "Маховое\nSyberia Styro В2 2G О\nГрузило\nМасса: 1,28 г")
        self.assertEqual(kit["float"], "Syberia Styro B2 2G")
        self.assertEqual(kit["sinker"], "1,28 г")
        self.assertNotIn("name", kit)
        self.assertNotIn("reel", kit)

    def test_merge_preserves_distinct_models_and_drops_deleted_photo(self):
        spots = posts()
        old = posts()
        old[0]["posts"][1]["rod"] = {**read_rig(SCREEN), "photoHash": PHOTO}
        kit = {"reel": "Beluga Tagara II 6000", "line": "Snake Invisible 7LB EMD 100m",
               "lure": "Zeiman Lurker 100-03", "photoHash": PHOTO}
        with tempfile.TemporaryDirectory() as work, patch.object(merge, "previous", return_value={"spots": old}), \
                patch("rodocr.RODS", Path(work) / "rods.json") as file:
            file.write_text(json.dumps({"posts": {"p1": {"rod": kit}}}))
            self.assertEqual(merge.attach_rods(spots), 1)
        self.assertEqual(spots[0]["posts"][0]["rod"], kit)
        self.assertNotIn("rod", spots[0]["posts"][1])


class ReaderTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.folder = Path(work.name)
        self.reader = photo_reader.PhotoReader(self.folder)
        self.addCleanup(self.reader.close)
        self.reader.index = photo_reader.photo_index({"spots": posts()})
        self.reader.context = object()

    def test_get_only_registered_images(self):
        invalid = [{"source": "farmtrof", "media": [RF4, FARM + "?auth=1", FARM.replace(".com", ".com.evil")]},
                   {"source": "rf4map", "media": [FARM, RF4 + "/..", "https://rf4-map.ru" + RF4]}]
        self.assertEqual(photo_reader.photo_index({"spots": [{"posts": invalid}]}), {})
        self.assertEqual(self.reader.index[PHOTO], ("rr4farmtrof.com", FT_PATH))
        self.assertEqual(self.reader.index[OTHER], ("rf4-map.ru", RF4))
        with patch("photo_reader.download", side_effect=PermissionError) as get:
            self.assertIsNone(self.reader.get("c" * 64))
            self.assertIsNone(self.reader.get(PHOTO))
            self.assertIsNone(self.reader.get(PHOTO))
            get.assert_called_once()
            self.assertFalse(self.reader.cache)

    def new_reader(self):
        reader = photo_reader.PhotoReader(self.folder)
        self.addCleanup(reader.close)
        reader.index = self.reader.index.copy()
        reader.context = object()
        reader.disabled = True
        return reader

    @patch("photo_reader.download")
    def test_slow_farm_does_not_block_rf_or_cache_hits(self, fetch):
        reader = self.new_reader()
        another = "c" * 64
        reader.index[another] = ("rr4farmtrof.com", FT_PATH.replace(PHOTO, another))
        started, release = threading.Event(), threading.Event()
        def download(host, path, context):
            if another in path:
                started.set()
                release.wait(5)
            return JPEG if host == "rr4farmtrof.com" else WEBP
        fetch.side_effect = download
        self.assertEqual(reader.get(PHOTO), JPEG)
        with ThreadPoolExecutor(5) as pool:
            slow = pool.submit(reader.get, another)
            try:
                self.assertTrue(started.wait(2))
                duplicate = pool.submit(reader.get, another)
                self.assertEqual(pool.submit(reader.get, OTHER).result(2), WEBP)
                self.assertEqual(pool.submit(reader.get, PHOTO).result(2), JPEG)
                self.assertFalse(slow.done())
            finally:
                release.set()
            self.assertEqual(slow.result(2), JPEG)
            self.assertEqual(duplicate.result(2), JPEG)
        self.assertEqual(fetch.call_count, 3)

    @patch("photo_reader.download")
    def test_two_windows_share_farm_queue_and_cooldown(self, fetch):
        another = "c" * 64
        self.reader.index[another] = ("rr4farmtrof.com", FT_PATH.replace(PHOTO, another))
        first, second = self.new_reader(), self.new_reader()
        calls = []
        def download(host, path, context):
            calls.append((path, time.perf_counter()))
            time.sleep(.025)
            calls.append(("done", time.perf_counter()))
            return JPEG
        fetch.side_effect = download
        with ThreadPoolExecutor(4) as pool:
            jobs = [pool.submit(r.get, key) for key in [PHOTO, another] for r in [first, second]]
            self.assertTrue(all(j.result(4) == JPEG for j in jobs))
        self.assertEqual(fetch.call_count, 2)
        self.assertEqual(calls[1][0], "done")
        self.assertGreaterEqual(calls[2][1] - calls[1][1], .35)
        self.assertEqual(set(first.sources["rr4farmtrof.com"].keys()), {PHOTO, another})
        again = self.new_reader()
        self.assertEqual(again.get(PHOTO), JPEG)
        del again.index[PHOTO]
        self.assertIsNone(again.get(PHOTO))
        self.assertEqual(fetch.call_count, 2)

    @patch("photo_reader.http.client.HTTPSConnection")
    def test_storage_429_stops_farm_even_after_restart(self, connection):
        client, storage = MagicMock(), MagicMock()
        connection.side_effect = [client, storage]
        redirect = client.getresponse.return_value.__enter__.return_value
        redirect.status = 302
        redirect.headers = {"Location": "https://" + photo_reader.FARM_STORAGE + photo_reader.FARM_BUCKET + FT_PATH}
        storage.getresponse.return_value.__enter__.return_value.status = 429
        self.assertIsNone(self.reader.get(PHOTO))
        after = self.new_reader()
        another = "c" * 64
        after.index[another] = ("rr4farmtrof.com", FT_PATH.replace(PHOTO, another))
        self.assertIsNone(after.get(another))
        self.assertEqual(connection.call_count, 2)
        self.assertGreater(after.sources["rr4farmtrof.com"].next_request - time.perf_counter(), 3590)

    @patch("photo_cache.REQUEST_GAP", 0)
    @patch("photo_reader.download", return_value=WEBP)
    def test_budget_and_corrupt_entry(self, fetch):
        reader = self.new_reader()
        cache = reader.sources["rr4farmtrof.com"]
        keys = [char * 64 for char in "acd"]
        with patch("photo_cache.SOURCE_BUDGET", len(WEBP[1]) * 2 + 100):
            for key in keys:
                reader.index[key] = ("rr4farmtrof.com", FT_PATH.replace(PHOTO, key))
                self.assertEqual(reader.get(key), WEBP)
        self.assertNotIn(keys[0], cache.keys())
        self.assertIn(keys[2], cache.keys())
        with contextlib.closing(sqlite3.connect(cache.path)) as db:
            db.execute("UPDATE photos SET checksum=? WHERE digest=?", (b"bad", keys[2]))
            db.commit()
        self.assertEqual(reader.get(keys[2]), WEBP)
        self.assertEqual(reader.get(keys[2]), WEBP)
        self.assertEqual(fetch.call_count, 4)

    @patch("photo_reader.download", return_value=None)
    def test_missing_image_not_requested_twice(self, fetch):
        self.assertIsNone(self.reader.get(PHOTO))
        self.assertIsNone(self.reader.get(PHOTO))
        fetch.assert_called_once()
        self.assertFalse(photo_cache.valid("image/jpeg", JPEG[1][:-1]))
        self.assertFalse(photo_cache.valid("image/webp", WEBP[1][:-1]))
        self.assertFalse(photo_cache.valid("image/png", WEBP[1]))

    @patch("photo_reader.download", return_value=WEBP)
    def test_batch_access_times_before_eviction(self, fetch):
        reader = self.new_reader()
        cache = reader.sources["rr4farmtrof.com"]
        second, third = "c" * 64, "d" * 64
        reader.index[third] = ("rr4farmtrof.com", FT_PATH.replace(PHOTO, third))
        with contextlib.closing(sqlite3.connect(cache.path)) as db:
            for i, key in enumerate([PHOTO, second]):
                cache._store(db, key, *WEBP)
                db.execute("UPDATE photos SET used=? WHERE digest=?", (i + 1, key))
            db.commit()
        with patch("photo_cache.threading.Timer"), patch("photo_cache.SOURCE_BUDGET", len(WEBP[1]) * 2.5):
            self.assertEqual(reader.get(PHOTO), WEBP)
            self.assertEqual(reader.get(third), WEBP)
        self.assertEqual(set(cache.keys()), {PHOTO, third})
        self.assertEqual(reader.get(PHOTO), WEBP)
        fetch.assert_called_once()

    @patch("photo_reader.download", side_effect=AssertionError("network"))
    def test_old_hits_are_read_only_until_flush_and_keep_another_windows_newer_stamp(self, fetch):
        reader = self.new_reader()
        cache = reader.sources["rr4farmtrof.com"]
        second = "c" * 64
        reader.index[second] = ("rr4farmtrof.com", FT_PATH.replace(PHOTO, second))
        with contextlib.closing(sqlite3.connect(cache.path)) as db:
            for key in [PHOTO, second]:
                cache._store(db, key, *WEBP)
            db.execute("UPDATE photos SET used=1")
            db.commit()
            with patch("photo_cache.threading.Timer") as timer:
                for key in [PHOTO, second, PHOTO]:
                    self.assertEqual(reader.get(key), WEBP)
                timer.assert_called_once()
                self.assertEqual(db.execute("SELECT max(used) FROM photos").fetchone()[0], 1)
                newer = time.time() + 1
                db.execute("UPDATE photos SET used=? WHERE digest=?", (newer, second))
                db.commit()
                reader.close()
            stamps = dict(db.execute("SELECT digest, used FROM photos"))
            self.assertGreater(stamps[PHOTO], 1)
            self.assertEqual(stamps[second], newer)
            self.assertFalse(cache.touched)
        fetch.assert_not_called()

    @patch("photo_reader.http.client.HTTPSConnection")
    def test_only_the_same_photo_at_farm_storage(self, connection):
        first, second = MagicMock(), MagicMock()
        connection.side_effect = [first, second, first]
        redirect = first.getresponse.return_value.__enter__.return_value
        redirect.status = 302
        redirect.headers = {"Location": "https://" + photo_reader.FARM_STORAGE + photo_reader.FARM_BUCKET + FT_PATH}
        image = second.getresponse.return_value.__enter__.return_value
        image.status = 200
        image.headers = Message()
        image.headers["Content-Type"] = "image/jpeg"
        image.read.return_value = b"photo"
        self.assertEqual(photo_reader.download("rr4farmtrof.com", FT_PATH, None), ("image/jpeg", b"photo"))
        self.assertEqual(second.request.call_args.args[1], photo_reader.FARM_BUCKET + FT_PATH)
        redirect.headers["Location"] += "?other"
        self.assertIsNone(photo_reader.download("rr4farmtrof.com", FT_PATH, None))
        self.assertEqual(connection.call_count, 3)

    @patch("photo_reader.Ocr")
    @patch("photo_reader.download", return_value=WEBP)
    def test_gallery_and_ocr_use_one_download_and_cache_by_hash(self, fetch, engine):
        srv = server.FishPointServer(("127.0.0.1", 0), server.Handler)
        srv.photos = self.reader
        self.addCleanup(srv.server_close)
        threading.Thread(target=srv.serve_forever, args=(.02,), daemon=True).start()
        self.addCleanup(srv.shutdown)
        engine.return_value.scan.side_effect = [(SCREEN, read_rig(SCREEN)), ("Садок", None)]

        def get(path, site="same-origin", headers=None):
            with contextlib.closing(HTTPConnection(*srv.server_address, timeout=3)) as c:
                c.request("GET", path, headers={"Sec-Fetch-Site": site, **(headers or {})})
                with c.getresponse() as res:
                    return res.status, res.read()

        self.assertEqual(get("/photos/" + PHOTO, "cross-site")[0], 403)
        self.assertEqual(get("/photos/../user.json")[0], 404)
        self.assertEqual(get("/photos/" + PHOTO), (200, WEBP[1]))
        self.assertEqual(get("/photos/" + PHOTO), (200, WEBP[1]))
        report = json.loads(get("/api/rigs", headers={"X-FishPoint-Photo-Cache": "1"})[1])
        self.assertEqual(report["cached"], [PHOTO])
        self.assertNotIn("cached", json.loads(get("/api/rigs")[1]))
        self.reader.submit(PHOTO, b"duplicate")
        self.reader.submit(OTHER, b"negative")
        deadline = time.monotonic() + 4
        while self.reader.snapshot()["pending"] and time.monotonic() < deadline:
            time.sleep(.02)
        self.assertEqual(json.loads(get("/api/rigs")[1])["rigs"], {PHOTO: read_rig(SCREEN)})
        self.reader.close()
        fetch.assert_called_once()
        self.assertEqual(engine.return_value.scan.call_count, 2)
        again = photo_reader.PhotoReader(self.folder)
        self.addCleanup(again.close)
        again.submit(OTHER, b"never read")
        self.assertEqual(again.cache, {PHOTO: read_rig(SCREEN), OTHER: None})
        self.assertIsNone(again.worker)
        self.assertNotIn(WEBP[1][:32], again.file.read_bytes())
