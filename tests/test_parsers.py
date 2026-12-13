"""Проверки разбора данных с rf4-map.ru и ФармТрофа.

Запуск: python -m unittest discover tests
Если сайт поменяет разметку, тесты на образцах ниже покажут, какой разбор сломался.
"""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import appupdate  # noqa: E402
import farmtrof_parse  # noqa: E402
import gametime  # noqa: E402
import merge  # noqa: E402
import scraper  # noqa: E402


class SpotLinks(unittest.TestCase):
    def test_strip_period_before_building_spot_urls(self):
        html = ('href="/waterbodies/sura/29-100?period=all" '
                'href="/waterbodies/sura/areas/A1?period=all&amp;page=2" '
                'href="/waterbodies/sura/30-101"')
        self.assertEqual([m[1] for m in scraper.SPOT_HREF.finditer(html)], [
            "/waterbodies/sura/29-100", "/waterbodies/sura/areas/A1", "/waterbodies/sura/30-101"])


WATERBODIES = [
    {"slug": "akhtuba", "name": "Ахтуба", "level": 14},
    {"slug": "ladoga", "name": "Ладожское озеро", "level": 26},
    {"slug": "ladoga_arch", "name": "Ладожский архипелаг", "level": 30},
    {"slug": "tunguska", "name": "Нижняя Тунгуска", "level": 22},
]


class TextFields(unittest.TestCase):
    def test_fields_and_comment(self):
        text = ("Глубина: 3.2 м\nНаживка: Кукуруза\nВремя поимки: 04:00–06:00\nНеизвестное поле: x\n"
                "Комментарий игрока:\nКлюёт под утро\nГлубина: это уже комментарий")
        fields, comment = merge.text_fields(text)
        self.assertEqual(fields, {"depth": "3.2 м", "bait": "Кукуруза", "catchtime": "04:00–06:00"})
        self.assertEqual(comment, "Клюёт под утро\nГлубина: это уже комментарий")

    def test_first_value_wins(self):
        fields, _ = merge.text_fields("Наживка: Червь\nПриманка: Блесна")
        self.assertEqual(fields["bait"], "Червь")


class LocationKey(unittest.TestCase):
    def test_coords(self):
        self.assertEqual(merge.location_key("60:112"), (60, 112, None))
        self.assertEqual(merge.location_key("коорд. 60;112 у коряги"), (60, 112, None))

    def test_square_cyrillic_to_latin(self):
        self.assertEqual(merge.location_key("С5"), (None, None, "C5"))
        self.assertEqual(merge.location_key("b-12"), (None, None, "B12"))

    def test_unknown(self):
        self.assertEqual(merge.location_key("у моста"), (None, None, None))
        self.assertEqual(merge.location_key(None), (None, None, None))


class WaterbodySlug(unittest.TestCase):
    def test_prefix_and_case(self):
        self.assertEqual(merge.wb_slug("река Ахтуба", WATERBODIES), "akhtuba")
        self.assertEqual(merge.wb_slug("НИЖНЯЯ ТУНГУСКА", WATERBODIES), "tunguska")

    def test_archipelago_not_lake(self):
        self.assertEqual(merge.wb_slug("Ладожский архипелаг", WATERBODIES), "ladoga_arch")
        self.assertEqual(merge.wb_slug("Ладожское озеро", WATERBODIES), "ladoga")

    def test_unknown(self):
        self.assertIsNone(merge.wb_slug("Янтарное", WATERBODIES))


FT_RAW = {
    "site_post_id": 4242,
    "post_date": "2026-11-30 21:15:00",
    "fish_list": [{"name": "САЗАН"}, {"name": "Карп зеркальный"}, {}],
    "cleaned_text": "Оснастка: Фидер\nВремя в игре: 06:37\nКомментарий игрока:\nНочью стабильно",
    "bait": "Бойл",
    "clip": "25 метров",
    "photos": ["/uploads/a.jpg", "https://cdn.example/b.jpg"],
    "country": "RU",
    "display_country": "🇷🇺 Россия",
    "location": "60:112",
    "waterbody_name": "Ахтуба",
}


class FarmtrofPost(unittest.TestCase):
    def test_post(self):
        p = merge.ft_post(dict(FT_RAW))
        self.assertEqual(p["id"], "ft-4242")
        self.assertEqual(p["date"], "2026-11-30T18:15:00Z")  # МСК -> UTC
        self.assertEqual(p["species"], ["Сазан", "Карп зеркальный"])
        self.assertEqual(p["values"]["clip"]["text"], "25")
        self.assertEqual(p["values"]["bait"]["text"], "Бойл")
        self.assertEqual(p["values"]["rig"]["text"], "Фидер")
        self.assertEqual(p["comment"], "Ночью стабильно")
        self.assertEqual(p["media"], ["https://rr4farmtrof.com/uploads/a.jpg", "https://cdn.example/b.jpg"])
        self.assertEqual(p["country"], "ru")
        self.assertEqual(p["_wb"], "Ахтуба")

    def test_bad_date_falls_back(self):
        p = merge.ft_post({**FT_RAW, "post_date": "вчера", "date": "2026-11-29"})
        self.assertEqual(p["date"], "2026-11-29T12:00:00Z")

    def test_identity(self):
        self.assertEqual(farmtrof_parse.identity({"site_post_id": 0}), "post:0")
        self.assertEqual(farmtrof_parse.identity({"source_key": "k"}), "source:k")
        self.assertIsNone(farmtrof_parse.identity({}))

    def test_raw_posts_reads_only_feed_responses(self):
        with tempfile.TemporaryDirectory() as d:
            raw = Path(d)
            body = json.dumps({"posts": [FT_RAW, {"source_key": "s1"}, {"nothing": 1}]})
            (raw / "1.json").write_text(json.dumps({"url": "https://x/api/points-page-v1.json?p=1", "body": body}), encoding="utf-8")
            (raw / "2.json").write_text(json.dumps({"url": "https://x/other.json", "body": body}), encoding="utf-8")
            (raw / "3.json").write_text("не json", encoding="utf-8")
            old = farmtrof_parse.RAW
            farmtrof_parse.RAW = raw
            try:
                self.assertEqual(sorted(farmtrof_parse.raw_posts()), ["post:4242", "source:s1"])
            finally:
                farmtrof_parse.RAW = old


def rsc_page(payload):
    """Страница Next.js: данные лежат в self.__next_f.push([1,"..."])."""
    return f'<html><script>self.__next_f.push([1,{json.dumps(payload)}])</script></html>'


RF4_POST = {
    "post": {
        "id": "p1", "sourcePublishedAt": "$D2026-12-01T10:00:00.000Z", "species": ["Лещ"], "flags": ["трофей"],
        "comment": "$undefined", "extra": [], "x": 60, "y": 112,
        "values": {"clip": {"text": "30", "number": 30}, "square": {"text": "C5", "number": "$undefined"}},
        "media": [{"path": "/media/1.webp"}, {"nopath": 1}],
    },
    "href": "https://rf4-map.ru/posts/p1",
}


class Rf4Map(unittest.TestCase):
    def test_rsc_and_posts(self):
        rsc = scraper.rsc_payload(rsc_page('{"x":1,"posts":' + json.dumps([RF4_POST]) + ',"y":2}'))
        posts = [scraper.norm_post(x) for x in scraper.extract_posts(rsc)]
        self.assertEqual(len(posts), 1)
        p = posts[0]
        self.assertEqual(p["date"], "2026-12-01T10:00:00.000Z")
        self.assertEqual(p["comment"], "")
        self.assertEqual(p["values"]["square"], {"text": "C5", "number": None})
        self.assertEqual(p["media"], ["/media/1.webp"])
        self.assertEqual(p["href"], "https://rf4-map.ru/posts/p1")

    def test_no_posts(self):
        self.assertEqual(scraper.extract_posts('{"other":1}'), [])

    def test_map_crop(self):
        rsc = ('"height":1000,"src":"/maps/map-akhtuba.webp","style":{"height":"200cqh",'
               '"left":"calc(50% - 50cqh)","top":"calc(50% - 100cqh)","width":"400cqh"},'
               '"unoptimized":true,"width":2000')
        self.assertEqual(scraper.extract_map(rsc),
                         {"img": "/maps/map-akhtuba.webp", "w": 2000, "h": 1000, "fx": 0.125, "fy": 0.5})

    def test_waterbodies(self):
        h = ('<a href="/waterbodies/akhtuba" class="x"><span>Ахтуба</span><span>14 ур.</span></a>'
             '<a href="/waterbodies/ladoga"><b>Ладожское озеро</b></a>')
        self.assertEqual(scraper.parse_waterbodies(h), {
            "akhtuba": {"slug": "akhtuba", "name": "Ахтуба", "level": 14},
            "ladoga": {"slug": "ladoga", "name": "Ладожское озеро", "level": None},
        })

    def test_spot_links(self):
        h = '<a href="/waterbodies/akhtuba/60-112"></a><a href="/waterbodies/akhtuba/areas/C5"></a>'
        self.assertEqual([m.group(1) for m in scraper.SPOT_HREF.finditer(h)],
                         ["/waterbodies/akhtuba/60-112", "/waterbodies/akhtuba/areas/C5"])


class ScrapeGuard(unittest.TestCase):
    spot = {"posts": [{}]}

    def test_ok(self):
        scraper.check_result([self.spot] * 10, 10, prev_posts=10)

    def test_empty_layout(self):
        with self.assertRaises(RuntimeError):
            scraper.check_result([{"posts": []}] * 10, 10, prev_posts=0)

    def test_half_failed(self):
        with self.assertRaises(RuntimeError):
            scraper.check_result([self.spot] * 4, 10, prev_posts=0)

    def test_shrunk(self):
        with self.assertRaises(RuntimeError):
            scraper.check_result([self.spot] * 100, 100, prev_posts=1000)


NIGHT = sorted(gametime.PARTS["night"])


class GameHours(unittest.TestCase):
    def test_field_range_and_wrap(self):
        self.assertEqual(gametime.from_field("05:00–07:00"), [5, 6])
        self.assertEqual(gametime.from_field("20:00-02:00"), [0, 1, 20, 21, 22, 23])
        self.assertEqual(gametime.from_field("08:00–08:00"), list(range(24)))
        self.assertEqual(gametime.from_field("04:30–06:15"), [4, 5, 6])

    def test_field_single_and_words(self):
        self.assertEqual(gametime.from_field("24:00"), [0])
        self.assertEqual(gametime.from_field("18:52"), [18])
        self.assertEqual(gametime.from_field("круглосуточно"), list(range(24)))
        self.assertEqual(gametime.from_field("утром и вечером"), gametime.PARTS["morning"] + gametime.PARTS["evening"])
        self.assertIsNone(gametime.from_field(""))

    def test_comment(self):
        self.assertEqual(gametime.from_comment("Вечером самое оно с 21:00 до 07:00"),
                         sorted(set(range(21, 24)) | set(range(0, 7)) | set(gametime.PARTS["evening"])))
        self.assertEqual(gametime.from_comment("С 1 ночи до 7 утра идёт носарь"), [1, 2, 3, 4, 5, 6])
        self.assertEqual(gametime.from_comment("пришел к 8 утра"), [8])
        self.assertEqual(gametime.from_comment("с 11 вечера до часа"), [23])
        self.assertEqual(gametime.from_comment("Ловил ночью"), NIGHT)

    def test_comment_ignores_noise(self):
        for text in ["кидать в сторону 69:79", "закрыл за одну ночь", "поймал с 3 поклевки",
                     "Первые 30-40 минут", "с 2 до 3 кг", "Квалификация 5.3"]:
            self.assertIsNone(gametime.from_comment(text), text)

    def test_priority(self):
        values = {"catchtime": {"text": "04:00"}, "gametime": {"text": "13:10"}}
        self.assertEqual(gametime.hours(values, "ночью"), ([4], "catchtime"))
        self.assertEqual(gametime.hours({"gametime": {"text": "13:10"}}, "ночью"), ([13], "gametime"))
        self.assertEqual(gametime.hours({}, "ночью"), (NIGHT, "comment"))
        self.assertEqual(gametime.hours({}, ""), (None, None))


class AppUpdateCheck(unittest.TestCase):
    data = b"exe"
    good = "a3e0c4d1f3b6c1a3a6e64b8c2c2a7e8a2c4ddc1f1ebd2a1d3c1c1b2c9f0d8e7a"

    def info(self, **kw):
        import hashlib
        return {"sha256": hashlib.sha256(self.data).hexdigest(), "size": len(self.data), **kw}

    def test_ok(self):
        appupdate.check_download(self.info(), self.data)

    def test_missing_hash_rejected(self):
        with self.assertRaises(RuntimeError):
            appupdate.check_download(self.info(sha256=None), self.data)

    def test_wrong_hash_or_size(self):
        with self.assertRaises(RuntimeError):
            appupdate.check_download(self.info(sha256=self.good), self.data)
        with self.assertRaises(RuntimeError):
            appupdate.check_download(self.info(size=99), self.data)


if __name__ == "__main__":
    unittest.main()
