"""Сбор новых точек ФармТрофа перед объединением общей базы."""
import json
from urllib.parse import urlsplit

import farmtrof_capture
import farmtrof_parse
from cloud_login import SITE, CollectionError, read_accounts, signed_in_page


def collect(page):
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
    accounts = read_accounts()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chrome")
        try:
            page = signed_in_page(browser, accounts)
            result = collect(page)
        except CollectionError as exc:
            raise SystemExit(str(exc)) from None
        except Exception:
            raise SystemExit("Не удалось загрузить точки ФармТрофа") from None
        finally:
            browser.close()
    save(result)


if __name__ == "__main__":
    main()
