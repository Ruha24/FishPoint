"""Справочник цен RF4Map для сборок. python shop.py --refresh обновляет кэш."""
import json
import re
import sys
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone

import scraper
from paths import APP, DATA

CACHE = DATA / "shop" / "items"
OUTPUT = APP / "web" / "shop.json"
BASE = "/shops/fishing"
KINDS = {"Удилища": "rod", "Катушки": "reel", "Крючки": "hook", "Леска": "line"}


def refresh():
    CACHE.mkdir(parents=True, exist_ok=True)
    home = scraper.fetch(BASE)
    pages = max(map(int, re.findall(r'/shops/fishing\?page=(\d+)', home)))
    links = set()
    for n in range(1, pages + 1):
        html = home if n == 1 else scraper.fetch(f"{BASE}?page={n}")
        for slug in re.findall(r'href="/shops/fishing/([a-z0-9-]+)"', html):
            if n <= 13 or "leadcore" in slug or "leader" in slug:
                links.add(slug)

    def download(slug):
        html = scraper.fetch(f"{BASE}/{slug}")
        if html and '"series"' in scraper.rsc_payload(html):
            (CACHE / f"{slug}.html").write_text(html, encoding="utf-8")

    with ThreadPoolExecutor(3) as pool:
        list(pool.map(download, sorted(links)))


def rod_type(data):
    types = {prop["text"] for model in data["models"] for prop in model["properties"]
             if prop["label"] == "Тип"}
    if len(types) != 1:
        raise ValueError(f'Проверьте тип удилищ {data["brandName"]} {data["name"]}')
    return types.pop()


def build():
    series = []
    rod_types = {}
    levels = {}
    for path in sorted(CACHE.glob("*.html")):
        payload = scraper.rsc_payload(path.read_text(encoding="utf-8"))
        match = re.search(r'"placeholderKey":"([^"]+)","series":', payload)
        if not match:
            continue
        kind = KINDS.get(match[1])
        if match[1] == "Оснастка":
            kind = "leadcore" if "leadcore" in path.stem else "leader" if "leader" in path.stem else None
        if not kind:
            continue
        data, _ = json.JSONDecoder().raw_decode(payload, match.end())
        models = []
        minimums = []
        for item in data["models"]:
            price = item.get("silver")
            if price and item["availability"] == "priced":
                image = re.fullmatch(r"/media/gear/images/[a-f0-9]{2}/([a-f0-9]{64})\.webp", item.get("imagePath") or "")
                models.append([item["name"], price, image[1] if image else None])
                minimums.append(item.get("minimumLevel"))
        if models:
            series.append([kind, path.stem, data["brandName"], models])
            if kind == "rod":
                rod_types[path.stem] = rod_type(data)
            if kind in {"rod", "reel"}:
                # Позиция модели в серии не меняется между ценой и уровнем.
                levels[path.stem] = minimums
    if not set(KINDS.values()).union({"leader", "leadcore"}) <= {s[0] for s in series}:
        raise RuntimeError("Неполный каталог магазина")
    result = {"date": datetime.now(timezone(timedelta(hours=3))).date().isoformat(),
              "series": series, "rodTypes": rod_types, "levels": levels}
    tmp = OUTPUT.with_suffix(".tmp")
    tmp.write_text(json.dumps(result, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    tmp.replace(OUTPUT)
    print(len(series), sum(len(s[3]) for s in series))


if __name__ == "__main__":
    if "--refresh" in sys.argv:
        refresh()
    build()
