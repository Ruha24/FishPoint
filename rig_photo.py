"""Один снимок — одна сборка. Сохраняем только опознанные компоненты."""

import json
import re
from collections import defaultdict
from functools import lru_cache

from paths import APP
from rodocr import catalog_rig, is_rig_screen

RF_IMAGE = re.compile(r"/media/(?:spots/submissions/final|telegram)/[0-9a-f]{2}/([0-9a-f]{64})\.(?:jpg|jpeg|webp|png)")
FT_IMAGE = re.compile(r"https://rr4farmtrof\.com/media/recovery/([0-9a-f]{64})\.(?:jpg|webp)")
MAX_BYTES = 8 * 1024 * 1024

# Значения поля «Оснастка» в игре. Не принимаем подписи пустых слотов за предметы.
RIGS = (
    "Искусственная приманка", "Простая донная", "Классическая волосяная", "Глухая",
    "Классический Pop-up", "Пилкерная", "Матчевая", "Живцовая", "Сбирулино с приманкой",
    "Петлевая", "Скользящий поплавок", "Гигантский джиг с силиконом", "Джиговая",
    "Патерностер", "Инлайн", "Вэки", "Оснастка с джеркбейтом", "Болонская", "Обезьянка",
    "Джиг с приманкой", "Дропшот", "Отводной поводок", "Джиг с опушкой",
    "Донная морская с гремящим грузом", "Карповая волосяная", "Метод классический",
    "Донная с мёртвой рыбкой", "Гигантский джиг с рыбой", "Zig-Rig", "Джиг с филе",
    "Техасская", "Снеговик",
)


def _key(s):
    s = re.sub(r"\s+[ОO0оⓘ]$", "", s.strip()).lower().replace("ё", "е")
    s = re.sub(r"[^a-zа-я0-9]", "", s)
    return (s.replace("рорир", "popup").replace("popups", "popup")
            .replace("01dра1", "oldpal").replace("01dpai", "oldpal").replace("01dpal", "oldpal")
            .replace("не1епvanzandt", "helenvanzandt"))


_RIG_NAMES = {_key(s): s for s in RIGS}


@lru_cache(maxsize=1)
def _baits():
    products = json.loads((APP / "web/ingredients.json").read_bytes())
    lookup = defaultdict(list)
    for category in ("bait", "corn", "boilie", "pellet", "dip"):
        for name, (brand, _) in products[category].items():
            lookup[_key(brand + " " + name)].append((category, brand + " " + name))
    return lookup


def _bait(line, following):
    matches = _baits().get(_key(line), ())
    if not matches:
        return None
    category = next((k for k, pattern in (
        ("dip", r"\bдип\b"), ("corn", r"кукуруза"), ("boilie", r"бойл"), ("pellet", r"пеллет")
    ) if re.search(pattern, following, re.I)), None)
    if category:
        matches = [(k, v) for k, v in matches if k == category]
    if len(matches) == 1:
        kind, name = matches[0]
        suffix = {"corn": " (иск. кукуруза)", "boilie": " (бойл)", "pellet": " (пеллетс)"}
        return ("dip" if kind == "dip" else "bait", name + suffix.get(kind, ""))


# У компонентов без цен сохраняем серию и только явно прочитанный артикул.
# Разрешённые форматы не захватывают ник, чат или остальной текст экрана.
_MODELS = (
    ("bell", r"Express Fishing (?:Round Bell|Square Bell|Twin Bells?)\s*-\s*FA"),
    ("bell", r"Westhill Horn\s?[BRGY]"),
    ("bell", r"Helen Van Zandt Twin Bell [BRGY]"),
    ("sinker", r"Helen Van Zandt (?:CL )?(?:Flat Pear|Square Pear|Pear|Rocket|Horizon|Trilob)\s*(?:Clay|Sand|Silt|Weed)\s*SW\s*\d{1,3}"),
    ("sinker", r"(?:Westhill|Express Fishing|Simmons) (?:Frame|Pyramid|Pear|Shot)\s*Sinker(?: stick)?(?:\s*#\d{1,2})?"),
    ("feeder", r"(?:Syberia Feeder [A-Z]{2,5}|Helen Van Zandt Helen Method M\d) \d{1,4}"),
    ("float", r"Express Fishing Bob (?:(?:Lamp )?[A-Z]{2}|Original \dG(?: [A-Z]{2})?)"),
    ("float", r"Syberia (?:RedWing|Invis|Styro(?: B\d)?) \d{1,2}(?:[.,]\d)?G"),
    ("float", r"Simmons Classic Long \d(?:[.,]\d)?"),
    ("float", r"(?:Атаман (?:Лидер|Матч) -?\d{1,2}(?:[.,]\d)? LED|Поморь В[КС]-\d{1,2})"),
    ("quivertip", r"[A-Z]{2,4} Quiver\s?tip \d[.,]\d"),
    ("bait", r"(?:Большое филе|Маленькое филе|Полоска филе)\s*-\s*(?:Сайда|Скумбрия|Сельдь|Треска)"),
    ("extras", r"(?:WTA )?(?:Color Beads|Fire Tubes|Plastic Rattle) C-[A-Z]{3}"),
    ("lure", r"(?:Ylin-Uistin Orig Popper|Blast Hopper|Handmade Balsa (?:Crank|Joined|Walker)) \d{1,3}[FS]?-[FS]?\d{3}"),
    ("lure", r"(?:Zeiman Lurker|Zeiman Spiker|Sorvik Stor Fisk M|Kraken Jiggmeister DC|Jax Bond)\s?\d{2,3}(?:-\d{2,3})?"),
    ("lure", r"(?:Texas Lures|Red Man Tackles|Heaven Creek|Kraken|Handmade|Blast|Kalmar Lures|Kiruuna) (?:[A-Za-z]{2,15} ){1,3}\d{1,3}(?:[.,/]\d+)?(?: ?oz|[FGS])?(?:\s*[- ]\s*\d{2,3})?"),
    ("lure", r"(?:Handmade )?Поролоновая рыбка \d{3}"),
    ("lure", r"Red Man Tackles RealSquid\s*-\s*\d{2}\s*-\s*\d{2}"),
)


def _model(line):
    s = re.sub(r"\s+[ОO0оⓘ]$", "", line)
    s = re.sub(r"(?<=[a-z])I+|I(?=[a-z])", lambda m: "l" * len(m[0]), s)
    s = re.sub(r"(?i)^westh[il]{3}", "Westhill", s)
    for before, after in (
        ("Не1еп Van Zandt", "Helen Van Zandt"), ("Реаг", "Pear"), ("С1ау", "Clay"),
        ("ВоЬ", "Bob"), ("Вен", "Bell"), ("0rig", "Orig"), ("Не1еп Method М", "Helen Method M"),
        ("Мап", "Man"), ("Tack1es", "Tackles"), ("Helen Method М", "Helen Method M"),
        ("Fisk М", "Fisk M"), ("lnvis", "Invis"), ("-FOO ", "-F00"), ("Веll", "Bell"),
        ("HandmadeBalsa Crank", "Handmade Balsa Crank "), ("stor Fisk", "Stor Fisk"),
        ("Handmade Вака ", "Handmade Balsa "), ("Balsa walker", "Balsa Walker"), ("Styro В", "Styro B"),
        ("Balsa Joined 805-", "Balsa Joined 80S-"), ("Veikko 259-", "Veikko 25g-"),
    ):
        s = s.replace(before, after)
    s = re.sub(r"(?<=Horn )В$", "B", s)
    s = re.sub(r"(?i)(Round|Square|Twin) bells?\s*-\s*FA$", lambda m:
               m[1].title() + (" bells - FA" if m[1].lower() == "twin" else " bell - FA"), s)
    s = re.sub(r"филе\s*-\s*", "филе - ", s)
    s = re.sub(r"(?i)frame\s*sinker\s*#", "Frame sinker #", s)
    if re.search(r"(?i)Nasty Worm \d{2,}", s):
        return None
    for kind, pattern in _MODELS:
        if re.fullmatch(pattern, s, re.I):
            s = re.sub(r"(?i)^westhill horn *", "Westhill Horn ", s)
            return kind, s[0].upper() + s[1:]


def components(text):
    """Дополнительные слоты уже подтверждённого экрана снасти."""
    lines = [" ".join(s.split()) for s in text.splitlines() if s.strip()]
    found = defaultdict(list)
    for i, line in enumerate(lines):
        following = lines[i+1] if i+1 < len(lines) else ""
        rig = _RIG_NAMES.get(_key(line))
        if rig:
            found["rig"].append(rig)
        test = re.search(r"\bтест\s*[:.•-]?\s*(\d{1,3}(?:[,.]\d+)?)\s*(к?г)?\s*[-–—]\s*(\d{1,4}(?:[,.]\d+)?)\s*(к?г)\b", line, re.I)
        if test:
            low, unit, high, end = test.groups()
            start = low + (" " + unit if unit and unit != end else "")
            found["test"].append(f"{start}–{high} {end}")
        if line == "Грузило" and (m := re.match(r"Масса:\s*(\d+(?:[.,]\d+)?)\s*г\b", following)):
            # У автогрузила поплавка OCR порой пропускает запятую (3,57 → 357).
            if 0 < float(m[1].replace(",", ".")) <= 50:
                found["sinker"].append(m[1].replace(".", ",") + " г")
        if len(line) > 85:
            continue
        item = _bait(line, following) or _model(line)
        if item:
            kind, name = item
            found[kind].append(name)
    result = {}
    for kind, names in found.items():
        distinct = list(dict.fromkeys(names))
        if kind == "extras":
            result[kind] = distinct[:6]
        elif kind in ("bait", "lure"):
            result[kind] = " + ".join(names[:6])
        elif len(distinct) == 1:
            result[kind] = distinct[0]
    return result


def read_rig(text, latin=""):
    if not is_rig_screen(text):
        return None
    details = components(text)
    if latin:
        for kind, name in components(latin).items():
            details.setdefault(kind, name)
    kit = catalog_rig(text, details=details, latin=latin)
    if kit:
        kit.update(details)
    return kit


def complete_kit(kit):
    return bool(kit.get("name") and kit.get("reel"))


def quality(kit):
    """Не соединяем детали с разных снимков даже в одном посте."""
    parts = sum(bool(v) for k, v in kit.items() if k not in ("photo", "photoHash", "type", "test"))
    return complete_kit(kit), parts, bool(kit.get("photoHash"))
