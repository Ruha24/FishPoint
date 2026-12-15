import json
import unittest

from paths import APP
from rodocr import catalog_rig, reparse


class RigTests(unittest.TestCase):
    def test_rf4map_gear_uses_catalog(self):
        text = "Разобрать\nRF4•MAP\nWingate FF130XH\nBeluga Tagara II 6000\nПлетёный шнур 6,8 кг"
        self.assertEqual(catalog_rig(text), {
            "name": "Westhill Wingate FF130XH",
            "reel": "Beluga Tagara II 6000",
            "leader": "Плетёный шнур 6,8 кг",
        })

    def test_ambiguous_snapshot_is_skipped(self):
        text = "Разобрать\nWingate FF130XH\nTagara II 6000\nTagara II 8000"
        self.assertIsNone(catalog_rig(text))
        record = {"source": "rf4map", "texts": [text]}
        self.assertEqual(reparse({"posts": {"id": record}}), 0)

    def test_incomplete_rod_and_float_rod(self):
        self.assertIsNone(catalog_rig("Разобрать\nWingate FF130XH"))
        rod = catalog_rig("Оснастка собрана\nМаховое\nSoul Pole 7\nSnake Invisible 7LB EMD 100m")
        self.assertEqual(rod["type"], "Маховое")
        self.assertNotIn("reel", rod)

    def test_bundled_rigs_match_catalog(self):
        shop = json.loads((APP / "web/shop.json").read_text(encoding="utf-8"))
        self.assertEqual(set(shop["rodTypes"]), {s[1] for s in shop["series"] if s[0] == "rod"})
        self.assertEqual(shop["rodTypes"]["westhill-wingate-feeder"], "Фидер")
        self.assertEqual(shop["rodTypes"]["segun-ultima-cst"], "Кастинговое")
        names = set()
        for kind, _, brand, models in shop["series"]:
            for model, price, image in models:
                self.assertGreater(price, 0)
                self.assertRegex(image, r"^[a-f0-9]{64}$")
                names.add((kind, brand + " " + model))
        rigs = json.loads((APP / "web/rigs.json").read_text(encoding="utf-8"))
        self.assertTrue(rigs)
        for rig in rigs.values():
            self.assertIn(("rod", rig["name"]), names)
            for kind in ("reel", "line", "hook", "leadcore"):
                if kind in rig:
                    self.assertIn((kind, rig[kind]), names)
