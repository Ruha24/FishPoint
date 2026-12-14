"""Сбор новых точек ФармТрофа перед объединением общей базы."""
import json
import os
from urllib.parse import urlsplit

import farmtrof_capture
import farmtrof_parse
from cloud_cafe import SITE, login


def collect(page, email, password):
    login(page, email, password)
    page.goto(SITE + "/pages/points.php", wait_until="domcontentloaded")
    url = urlsplit(page.url)
    if (url.scheme, url.netloc, url.path) != ("https", "rr4farmtrof.com", "/pages/points.php"):
        raise RuntimeError("Страница точек недоступна")
    known = list(farmtrof_parse.base_ids())
    return page.evaluate("ids => " + farmtrof_capture.COLLECT_JS + "(400, 2500, ids, true)", known)


def save(result):
    if not result.get("total") or result.get("reason") not in ("caught-up", "end"):
        raise RuntimeError("Неполный сбор точек ФармТрофа")
    posts = result["posts"]
    if any(not farmtrof_parse.identity(post) for post in posts):
        raise RuntimeError("Не удалось определить номера постов")
    if posts:
        farmtrof_capture.save(SITE + "/assets/data/points-page-v1.json",
                              json.dumps({"posts": posts}, ensure_ascii=False))
    print(f"Проверено постов ФармТрофа: {result['total']}, новых: {len(posts)}")


def main():
    from playwright.sync_api import sync_playwright
    email = os.environ.pop("FARMTROF_EMAIL", "")
    password = os.environ.pop("FARMTROF_PASSWORD", "")
    if not email or not password:
        raise SystemExit("Не настроен вход на ФармТроф")
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chrome")
        try:
            page = browser.new_page(locale="ru-RU")
            result = collect(page, email, password)
        except Exception:
            raise SystemExit("Не удалось войти или загрузить точки ФармТрофа") from None
        finally:
            browser.close()
    save(result)


if __name__ == "__main__":
    main()
