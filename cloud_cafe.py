"""Один сбор кафе в GitHub Actions через обычную форму входа."""
import json
import os
import time
from pathlib import Path
from urllib.parse import urlsplit

import cafe_collect

SITE = "https://rr4farmtrof.com"


def login(page, email, password):
    page.set_default_timeout(25000)
    page.goto(SITE + "/pages/login.php", wait_until="domcontentloaded")
    for selector, value, button in (("#login-email", email, "#email-next"),
                                    ("#login-pass", password, "#login-btn")):
        page.locator(selector).wait_for(state="visible")
        url = urlsplit(page.url)
        if (url.scheme, url.netloc, url.path) != ("https", "rr4farmtrof.com", "/pages/login.php"):
            raise RuntimeError("Неожиданный адрес страницы входа")
        page.locator(selector).fill(value)
        page.locator(button).click()
    page.wait_for_function("location.pathname !== '/pages/login.php'")


def collect(page, email, password):
    login(page, email, password)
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
    email = os.environ.pop("FARMTROF_EMAIL", "")
    password = os.environ.pop("FARMTROF_PASSWORD", "")
    if not email or not password:
        raise SystemExit("Настройте оба секрета ФармТрофа.")
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chrome")
        try:
            page = browser.new_page(locale="ru-RU", viewport={"width": 1440, "height": 960})
            result = collect(page, email, password)
        except Exception:
            raise SystemExit("Не удалось войти или загрузить кафе. Проверьте аккаунт и доступность сайта. "
                             "При запросе ручной проверки автоматический сбор невозможен.") from None
        finally:
            browser.close()
    export(result)


if __name__ == "__main__":
    main()
