import hashlib
import json
import tempfile
import threading
import unittest
import urllib.error
from concurrent.futures import ThreadPoolExecutor
from email.message import Message
from http.client import HTTPConnection
from pathlib import Path
from unittest.mock import Mock, patch

import image_cache
from server import FishPointServer, Handler


MAP = "maps/map-vyunok.webp"
FISH = "fish/recovered_ruffe_m.png"


class ImageCacheTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.cache = image_cache.ImageCache(self.root)
        self.raw = (image_cache.APP / "web/waterbodies/vyunok.webp").read_bytes()

    def server(self, cache):
        srv = FishPointServer(("127.0.0.1", 0), Handler)
        srv.assets = cache
        self.addCleanup(srv.server_close)
        threading.Thread(target=srv.serve_forever, args=(.02,), daemon=True).start()
        self.addCleanup(srv.shutdown)

        def get(path, headers=None):
            conn = HTTPConnection(*srv.server_address, timeout=3)
            try:
                conn.request("GET", path, headers=headers or {})
                with conn.getresponse() as r:
                    return r.status, r.getheader("Content-Type"), r.read()
            finally:
                conn.close()
        return get

    def test_map_cached_between_ports(self):
        get = self.server(self.cache)
        self.cache._download = Mock(return_value=self.raw)
        self.assertEqual(get("/assets/" + MAP), (200, "image/webp", self.raw))
        get("/assets/" + MAP)
        self.cache._download.assert_called_once_with(MAP)
        again = image_cache.ImageCache(self.root)
        again._download = Mock(side_effect=OSError("offline"))
        get = self.server(again)
        self.assertEqual(get("/assets/" + MAP)[2], self.raw)
        again._download.assert_not_called()
        status = json.loads(get("/api/assets")[2])
        self.assertEqual(status["maps"], 1)
        self.assertEqual(status["totalMaps"], 18)
        self.assertEqual(status["bytes"], len(self.raw))

    def test_only_catalog_paths(self):
        get = self.server(self.cache)
        self.cache._download = Mock()
        for key in ("../user.json", "maps/map-unknown.webp", "https://example.com/",
                    "gear/" + "0" * 64 + ".webp", FISH + "?query"):
            self.assertEqual(get("/assets/" + key)[0], 404)
        self.assertEqual(get("/assets/" + MAP, {"Sec-Fetch-Site": "cross-site"})[0], 403)
        self.cache._download.assert_not_called()
        self.assertIn(FISH, self.cache.assets)
        self.assertTrue(any(key.startswith("gear/") for key in self.cache.assets))

    def test_every_fish_in_bundled_catalog_is_allowed(self):
        names = json.loads((image_cache.APP / "web/cafe-fish.json").read_bytes())
        self.assertEqual(names["Карась золотой"], "recovered_c.carp_m.png")
        self.assertEqual(names["Плотва обыкновенная"], "recovered_c.roach_m.png")
        for file in set(names.values()):
            with self.subTest(file=file):
                self.assertEqual(self.cache.assets.get("fish/" + file),
                                 "https://rr4farmtrof.com/cafe_img/static/fish_render/" + file)

    def test_stats_reflect_other_windows_without_restart(self):
        second = image_cache.ImageCache(self.root)
        key = "fish/recovered_c.roach_m.png"
        second._save(key, b"example")
        self.assertEqual(self.cache.info()["fish"], 1)
        self.assertEqual(self.cache.info()["bytes"], 7)
        (self.root / key).unlink()
        self.assertEqual(self.cache.info()["fish"], 0)

    def test_dots_allowed_only_inside_fish_names(self):
        allowed = "recovered_c.carp_m.png"
        invalid = ["../fish.png", r"..\fish.png", "/fish.png", "a..b.png", ".hidden.png",
                   "dir/fish.png", "image.png?x=1", "image.svg", "https://example.org/fish.png"]
        (self.root / "cafe-fish.json").write_text(
            json.dumps(dict(enumerate([allowed, *invalid]))), encoding="utf-8")
        keys = image_cache.catalog(self.root)
        self.assertEqual([k for k in keys if k.startswith("fish/")], ["fish/" + allowed])

    def test_recover_partial_file_and_keep_it_during_outage(self):
        target = self.root / MAP
        target.parent.mkdir()
        target.write_bytes(self.raw[:-2])
        self.cache._download = Mock(side_effect=[self.raw, OSError("offline")])
        self.assertEqual(self.cache.get(MAP), self.raw)
        self.assertIsNone(self.cache.get(MAP, refresh=True))
        self.assertIsNone(self.cache.get(image_cache.MAPS[1]))
        self.assertEqual(self.cache.get(MAP), self.raw)
        self.assertEqual(self.cache._download.call_count, 2)

    def test_failed_fish_pauses_host_and_keeps_other_sites_available(self):
        error = urllib.error.HTTPError("", 429, "Wait", {}, None)
        self.cache._download = Mock(side_effect=[error, self.raw])
        fish = [name for name in self.cache.assets if name.startswith("fish/")]
        self.assertIsNone(self.cache.get(fish[0]))
        self.assertIsNone(self.cache.get(fish[1]))
        self.assertEqual(self.cache.get(MAP), self.raw)
        self.assertEqual(self.cache._download.call_count, 2)

    def test_parallel_requests_share_one_download(self):
        release = threading.Event()
        self.cache._download = Mock(side_effect=lambda key: release.wait(2) and self.raw)
        with ThreadPoolExecutor(4) as pool:
            tasks = [pool.submit(self.cache.get, MAP) for _ in range(4)]
            release.set()
            self.assertTrue(all(future.result(timeout=3) == self.raw for future in tasks))
        self.cache._download.assert_called_once()

    def test_file_type_length_and_digest(self):
        self.assertTrue(image_cache.valid(MAP, self.raw))
        self.assertFalse(image_cache.valid(FISH, self.raw))
        digest = hashlib.sha256(self.raw).hexdigest()
        self.assertTrue(image_cache.valid(f"gear/{digest}.webp", self.raw))
        self.assertFalse(image_cache.valid("gear/wrong.webp", self.raw))
        self.cache.opener = Mock()
        response = Mock(status=200, headers=Message())
        response.headers["Content-Type"] = "image/webp"
        response.headers["Content-Length"] = str(image_cache.MAP_LIMIT + 10)
        response.__enter__ = Mock(return_value=response)
        response.__exit__ = Mock(return_value=False)
        self.cache.opener.open.return_value = response
        self.assertIsNone(self.cache.get(MAP))
        response.read.assert_not_called()
        self.assertFalse((self.root / MAP).exists())

    def test_icon_budget_protects_maps(self):
        icons = [key for key in self.cache.assets if key.startswith("gear/")][:2]
        with patch.object(image_cache, "ICON_BUDGET", int(1.5 * len(self.raw))):
            self.cache._save(MAP, self.raw)
            for key in icons:
                self.cache._save(key, self.raw)
        self.assertEqual(self.cache.info()["gear"], 1)
        self.assertEqual(self.cache.get(MAP), self.raw)
