"""Один сбор кафе в GitHub Actions через обычную форму входа."""
import json
import time
from pathlib import Path

import cafe_collect
from cloud_login import SITE, CollectionError, read_accounts, signed_in_page


def collect(page):
    print("Открываю страницу кафе")
    page.goto(SITE + "/pages/cafe.php", wait_until="domcontentloaded")
    page.locator("button.wb-item[data-wb] .wb-count").first.wait_for(state="attached")
    return page.evaluate(cafe_collect.COLLECT)


def export(result):
    if not result or result.get("error") or result.get("missed") or not result.get("groups"):
        raise SystemExit("Сбор неполный. Прежние заказы оставлены без изменений.")
    now = int(time.time() * 1000)
    groups = []
    for group in result["groups"]:
        orders = [{"fish": row["fish"], "details": row["details"], "price": row["price"],
                   "expires": int(row["expires"])} for row in group["orders"] if row["expires"] > now]
        groups.append({"name": group["name"], "at": now, "orders": orders})
    total = sum(len(g["orders"]) for g in groups)
    if not total:
        raise SystemExit("Нет активных заказов. Публикация отменена.")
    payload = json.dumps({"at": now, "groups": groups}, ensure_ascii=False)
    path = Path("dist/cafe.json")
    path.parent.mkdir(exist_ok=True)
    path.write_text(payload, encoding="utf-8")
    print(f"Водоёмов — {len(groups)}, заказов — {total}")


def main():
    from playwright.sync_api import sync_playwright
    accounts = read_accounts()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chrome")
        try:
            page = signed_in_page(browser, accounts, viewport={"width": 1440, "height": 960})
            result = collect(page)
        except CollectionError as exc:
            raise SystemExit(str(exc)) from None
        except Exception:
            raise SystemExit("Не удалось открыть страницу или прочитать заказы кафе.") from None
        finally:
            browser.close()
    export(result)


if __name__ == "__main__":
    main()
