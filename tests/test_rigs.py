import json
import unittest

from paths import APP
from rodocr import PHOTO_REELS, catalog, catalog_key, catalog_rig, reparse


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
        self.assertIsNone(catalog_rig("Разобрать\nSoul Pole 7\nTagara II 6000"))
        self.assertIsNone(catalog_rig("Разобрать\nWingate FF130XH\nWingate FF110H\nTagara II 6000"))

    def test_split_labels_and_ocr_glyphs(self):
        text = ("оснастка\nУдилище: WesthiII Wingate FF1 ЗОХН\nВе1ида Тадага П 6000 О\n"
                "Solid MateriaIs HiPower Braid\n80LB МС ЗООТ О\n"
                "Solid MateriaIs Сагр Leadcore Brown Сато 70LB О\nZenith Etalon Мидда S1 О\n"
                "Игрок Плетёный шнур 28,9 кг О\nТип: фидерный\nМатериал: Плетёный шнур\nДлина:\n60 см")
        self.assertEqual(catalog_rig(text), {
            "name": "Westhill Wingate FF130XH", "reel": "Beluga Tagara II 6000",
            "line": "Solid Materials HiPower Braid 80LB MC 300m",
            "leadcore": "Solid Materials Carp Leadcore Brown Camo 70LB",
            "hook": "Zenith Etalon Mugga S1", "leader": "Плетёный шнур 28,9 кг, 60 см",
        })

    def test_only_exact_article_and_decimal_weight(self):
        for weight in ("3,5", "35"):
            text = f"Разобрать\nWingate FF130XH\nSyberia Indiana - {weight}LB 100M Green"
            self.assertEqual(catalog_rig(text)["line"], f"Syberia Indiana - {weight.replace(',', '.')}LB 100M Green")
        self.assertIsNone(catalog_rig("Разобрать\nWingate FF130XH\nTagara II 6001"))
        self.assertIsNone(catalog_rig("Разобрать\nWingate FF130XH\nTagara II 6000 Unknown"))
        self.assertIsNone(catalog_rig("Wingate FF130XH\nTagara II 6000"))

    def test_cropped_photo(self):
        text = ("Comfort FD360\nSimmons Мопо 0riginaI - 15LB Gray О\nSyberia LeadcoreSB Brown 20LB О\n"
                "APXReactiveWG*4 О\nМонтаж\nИзменить..")
        self.assertEqual(catalog_rig(text), {
            "name": "Kama Comfort FD360", "line": "Simmons Mono Original - 15LB Gray",
            "hook": "APX Reactive WG #4", "leadcore": "Syberia Leadcore SB Brown 20LB",
        })
        pair = "Сила фр. тормоза:\nSyberia G01d 60s О\nSimmons DeviIBraid - 120LB 0rangeXXL О"
        self.assertEqual(catalog_rig(pair), {
            "reel": "Syberia Gold 60s", "line": "Simmons DevilBraid - 120LB Orange XXL",
        })

    def test_shock_leader_is_not_a_leader_or_a_lure(self):
        text = ("Разобрать\nWTA Poseidon меда Pirk 90340\nИгрок Нейлон 91 кг О\nТип: Шок-лидер\n"
                "Материал: Нейлон Длина: 2 м\nИгрок Флюорокарбон 6.4 кг О\nТип: Обыкновенный\n"
                "Материал: Флюорокарбон\nPopper\nТип: Топвотер Длина: 4 см\n"
                "Berserk Hooks Rage MR Series S 5/0 О\nCobra SW Aberdeen S 3/0 О")
        self.assertEqual(catalog_rig(text), {
            "name": "WTA Poseidon Mega Pirk 90340", "shockleader": "Нейлон 91 кг, 2 м",
            "leader": "Флюорокарбон 6,4 кг",
            "hook": "Berserk Hooks Rage MR Series S 5/0 + Cobra SW Aberdeen S 3/0",
        })
        kit = catalog_rig("Disassemble\nPoseidon Sensi 88-50190\nHiPower Shock Leader 130LB 2m")
        self.assertEqual(kit["shockleader"], "Solid Materials HiPower Shock Leader 130LB 2m")
        self.assertNotIn("leader", kit)

    def test_photo_reels_require_adjacent_specs_and_do_not_borrow_prices(self):
        for name in PHOTO_REELS:
            text = "Разобрать\nWingate FF130XH\n" + name
            self.assertIsNone(catalog_rig(text))
            self.assertEqual(catalog_rig(text + " О\nёмкость шпули:")["reel"], name)
            self.assertIsNone(catalog().get(catalog_key(name)))
        text = "Disassemble\nUltima CST-M100HH\nReef Electro Raptor 40\nDragon Edition\nLine capacity:"
        self.assertEqual(catalog_rig(text)["reel"], "Reef Electro Raptor 40 Dragon Edition")
        text = "Разобрать\nWingate FF130XH\nSyberia T-Tech\nSTT-R\nСила фр. тормоза:"
        self.assertEqual(catalog_rig(text)["reel"], "Syberia T-Tech STT-R")

    def test_both_sources_reparse_one_photo_at_a_time(self):
        for source in ("farmtrof", "rf4map"):
            rec = {"source": source, "texts": [
                "Разобрать\nWingate FF130XH", "Разобрать\nTagara II 6000",
                "Разобрать\nRedStick RS23\nГлухая\nSimmons Риге FIuorocarbon 17LB О",
            ]}
            self.assertEqual(reparse({"posts": {"id": rec}}), 1)
            self.assertEqual(rec["rod"], {
                "name": "Express Fishing RedStick RS23", "line": "Simmons Pure Fluorocarbon 17LB",
                "type": "Маховое", "rig": "Глухая",
            })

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
            if rig.get("name"):
                self.assertIn(("rod", rig["name"]), names)
            elif rig.get("type") == "Маховое":
                self.assertTrue(rig.get("line") and rig.get("hook"))
            else:
                self.assertTrue(rig.get("line") and rig.get("reel"))
            for kind in ("reel", "line", "hook", "leadcore"):
                if kind in rig:
                    if kind == "reel" and rig[kind] in PHOTO_REELS:
                        continue
                    for part in rig[kind].split(" + ") if kind == "hook" else [rig[kind]]:
                        self.assertIn((kind, part), names)
