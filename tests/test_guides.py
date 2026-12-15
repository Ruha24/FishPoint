import json
import unittest
from unittest.mock import patch

import nerest


class GuideTests(unittest.TestCase):
    def test_all_waters_have_distinct_priced_kits(self):
        data = json.loads(nerest.OUTPUT.read_text(encoding="utf-8"))
        waters = {p.stem for p in (nerest.OUTPUT.parent / "waterbodies").glob("*.webp")}
        self.assertEqual(set(data["waters"]), waters)
        used = set()
        for slug, tips in data["waters"].items():
            self.assertEqual(len(tips), 4, slug)
            self.assertEqual(len(dict(tips)), len(tips), slug)
            self.assertEqual(dict(tips), nerest.WATERS[slug])
            for key, reason in tips:
                used.add(key)
                kit = data["kits"][key]
                self.assertGreater(kit["price"], 0)
                self.assertIn(kit["stage"], nerest.STAGES.values())
                self.assertTrue(kit["rod"] and kit["line"])
                self.assertEqual(kit["reel"] is None, kit["title"] == "Маховая ловля")
                self.assertTrue(reason is None or reason.strip())
        self.assertEqual(used, set(data["kits"]))

    @patch.object(nerest, "WATERS", {"sample": {"001": "Лещ"}})
    def test_local_number_format_and_missing_reel(self):
        row = dict(num="001", cat="МАХОВАЯ", name="Начальная", desc="с 12 уровня", rodName="A",
                   reelName="НЕ СТАВИТСЯ", lineName="B", priceText="ЦЕНА СБОРКИ: 1 270,5")
        kit = nerest.build("window.BUILDS_DATA=" + json.dumps([row]) + ";")["kits"]["001"]
        self.assertIsNone(kit["reel"])
        self.assertEqual(kit["level"], 12)
        self.assertEqual(kit["stage"], "Начальный этап")
        self.assertEqual(kit["price"], 1270.5)

    def test_stage_uses_guide_name_and_checks_exceptions(self):
        for key, name, stage in [
            ("051", "Продвинутая минимальная", "Продвинутый этап"),
            ("084", "Профессиональная тяжёлая", "Для профи"),
            ("088", "Джиговая", "Продвинутый этап"),
            ("013", 'Бонусная "Медное"', "Продвинутый этап"),
        ]:
            self.assertEqual(nerest.guide_stage(dict(num=key, name=name)), stage)
        with self.assertRaises(ValueError):
            nerest.guide_stage(dict(num="099", name="Новая"))

    def test_incomplete_or_unexpected_response_is_rejected(self):
        for source in ("window.BUILDS_DATA=[];", "<html>Error</html>"):
            with self.assertRaises(ValueError):
                nerest.build(source)
