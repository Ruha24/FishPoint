"""Заказы кафе в авторизованной сессии ФармТрофа."""
import json
import time
from pathlib import Path

import cafe_collect
from cloud_login import open_section


def collect(page):
    print("Открываю страницу кафе")
    open_section(page, "/pages/cafe.php")
    page.locator("button.wb-item[data-wb] .wb-count").first.wait_for(state="attached")
    return page.evaluate(cafe_collect.COLLECT)


def export(result, started=None):
    if not result or result.get("error") or result.get("missed") or not result.get("groups"):
        raise ValueError("Сбор неполный. Прежние заказы оставлены без изменений.")
    now = int(time.time() * 1000)
    groups = []
    for group in result["groups"]:
        orders = [{"fish": row["fish"], "details": row["details"], "price": row["price"],
                   "expires": int(row["expires"])} for row in group["orders"] if row["expires"] > now]
        groups.append({"name": group["name"], "at": now, "orders": orders})
    total = sum(len(g["orders"]) for g in groups)
    if not total:
        raise ValueError("Нет активных заказов. Публикация отменена.")
    payload = json.dumps({"at": now, "startedAt": started or now, "groups": groups}, ensure_ascii=False)
    path = Path("dist/cafe.json")
    path.parent.mkdir(exist_ok=True)
    tmp = path.with_suffix(".tmp")
    tmp.write_text(payload, encoding="utf-8")
    tmp.replace(path)
    print(f"Водоёмов — {len(groups)}, заказов — {total}")
