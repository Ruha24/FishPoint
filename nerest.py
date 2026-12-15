"""Обновление локального справочника сборок командой python nerest.py."""
import json
import re
from pathlib import Path

import scraper


SOURCE = "https://nerest-lab.com/tools/builds-data.js"
OUTPUT = Path(__file__).parent / "web" / "guides.json"

# Номера из справочника potryasov. None — автор прямо указывает водоём.
# Остальные привязки подобраны для FishPoint по целевой рыбе, удилищу
# из местного поста или применяемому на водоёме способу ловли.
WATERS = {
    "vyunok": {"060": None, "075": "Окунь", "031": "Голавль", "040": "Ёрш"},
    "komarinoe": {"001": "Ротан", "002": "Линь", "031": "Карась серебряный", "040": "Лещ"},
    "losinoe": {"075": "rod", "001": "method", "076": "method", "064": "rod"},
    "old_burg": {"031": "Лещ", "040": "Лещ", "032": "Амур белый", "100": "Щука обыкновенная"},
    "belaya": {"070": None, "076": "Форель ручьевая", "080": "Налим", "089": "Форель ручьевая"},
    "kuori": {"061": None, "068": None, "062": "Голец Куорский", "100": "Щука обыкновенная"},
    "bear": {"032": "Амур белый", "033": "Амур чёрный", "055": "Карп зеркальный", "051": "Карп голый"},
    "volkhov": {"031": "Угорь", "042": "Синец", "062": "Лосось ладожский", "080": "Судак"},
    "donets": {"010": "Тарань", "031": "Линь", "035": "Вырезуб", "055": "Амур белый"},
    "sura": {"021": "Толстолобик белый", "062": "Жерех", "080": "Судак", "069": "Сом"},
    "ladoga": {"072": None, "085": None, "092": None, "062": "Лосось ладожский"},
    "amber": {"050": None, "052": "Карп зеркальный", "055": "Карп голый", "051": "Карп рамчатый"},
    "archipelago": {"062": "Лосось атлантический", "080": "Судак", "081": "Палия обыкновенная", "086": "Налим"},
    "ahtuba": {"033": "Амур белый", "057": "Осётр русский", "069": "Сом", "084": "Сом"},
    "copper": {"013": None, "036": None, "037": None, "038": None},
    "tunguska": {"076": "Форель ручьевая", "089": "Горбуша", "084": "Таймень", "093": "Горбуша"},
    "yama": {"071": "Микижа", "090": "Кунджа", "067": "Кета", "094": "Нерка"},
    "norway": {"111": None, "110": None, "088": None, "115": "rod"},
}
TITLES = {
    "МАХОВАЯ": "Маховая ловля", "БОЛОНСКАЯ": "Болонская ловля", "МАТЧЕВАЯ": "Матчевая ловля",
    "ФИДЕРНАЯ": "Фидер", "ПИКЕРНАЯ": "Пикер", "КАРПОВАЯ": "Карповая ловля",
    "ДЖЕРКОВАЯ": "Джерковая ловля", "СПИННИНГОВАЯ": "Спиннинг",
    "КАСТИНГОВАЯ": "Кастинг", "МОРСКАЯ": "Пилкерная ловля",
}
STAGES = {
    "Минимальная": "Старт",
    "Начальная": "Начальный этап",
    "Комфортная": "Средний этап",
    "Продвинутая": "Продвинутый этап",
    "Профессиональная": "Для профи",
}


def guide_stage(row):
    name = row["name"].split()[0]
    if name in STAGES:
        return STAGES[name]
    # У этих двух трофейных сборок с 28–29 уровня в названии нет этапа.
    if (row["num"], name) in {("013", "Бонусная"), ("088", "Джиговая")}:
        return "Продвинутый этап"
    raise ValueError(f'Проверьте этап сборки {row["num"]} ({row["name"]})')


def build(source):
    # Читаем только массив JSON, без исполнения стороннего JavaScript.
    prefix, _, payload = source.partition("=")
    if prefix.strip() != "window.BUILDS_DATA":
        raise ValueError("Изменился формат справочника NEREST")
    rows = json.loads(payload.strip().removesuffix(";"))
    needed = {key for water in WATERS.values() for key in water}
    kits = {}
    for row in rows:
        key = row["num"]
        if key not in needed:
            continue
        if key in kits:
            raise ValueError(f"Повтор номера {key}")
        title = TITLES[row["cat"].split()[0]]
        if key in ("061", "068"):
            title = "Троллинг"
        level = re.search(r"с (\d+) уровня", row["desc"])
        price = re.fullmatch(r"ЦЕНА СБОРКИ:\s*([\d ]+(?:,\d+)?)", row["priceText"])
        if not price:
            raise ValueError(f"Проверьте цену сборки {key}")
        kit = {"title": title, "stage": guide_stage(row), "level": int(level[1]) if level else None}
        for field in ("rod", "reel", "line"):
            item = " ".join(row[field + "Name"].split())
            if not item:
                raise ValueError(f"Не указано {field} для {key}")
            kit[field] = None if item == "НЕ СТАВИТСЯ" else item
        amount = price[1].replace(" ", "").replace(",", ".")
        kit["price"] = float(amount) if "." in amount else int(amount)
        kits[key] = kit
    if needed - kits.keys():
        raise ValueError(f"В NEREST отсутствуют сборки {needed - kits.keys()}")
    # Массив сохраняет порядок, в том числе для номеров 100 и выше.
    waters = {slug: list(tips.items()) for slug, tips in WATERS.items()}
    return {"waters": waters, "kits": dict(sorted(kits.items()))}


if __name__ == "__main__":
    catalog = build(scraper.fetch(SOURCE) or "")
    tmp = OUTPUT.with_suffix(".tmp")
    tmp.write_text(json.dumps(catalog, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    tmp.replace(OUTPUT)
    print(len(WATERS), len(catalog["kits"]))
