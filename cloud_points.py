"""Публичная лента ФармТрофа. Сборщик не принимает браузер или данные входа."""
import http.client
import json
import time
from urllib.parse import urlencode

import farmtrof_capture
import farmtrof_parse
import updater

HOST = "rr4farmtrof.com"
FEED = "/assets/data/points-page-v1.json"
PAGE_LIMIT = 400
MAX_BYTES = 8 * 1024 * 1024


def fetch_page(cursor):
    query = {"days": "0"}
    if cursor:
        query["cursor"] = cursor
    # У клиента нет хранилища cookie, авторизации, редиректов и повторов.
    client = http.client.HTTPSConnection(HOST, timeout=20, context=updater._ssl_context())
    try:
        client.request("GET", FEED + "?" + urlencode(query),
                       headers={"User-Agent": "FishPoint", "Accept": "application/json"})
        with client.getresponse() as response:
            if response.status != 200:
                raise RuntimeError(f"Публичная лента вернула HTTP {response.status}")
            if response.headers.get_content_type() != "application/json":
                raise ValueError("Вместо ленты получена другая страница")
            raw = response.read(MAX_BYTES + 1)
            if len(raw) > MAX_BYTES:
                raise ValueError("Слишком большой ответ ленты")
            return json.loads(raw)
    finally:
        client.close()


def collect(*, known=None, max_pages=PAGE_LIMIT, progress=None):
    known = farmtrof_parse.base_ids() if known is None else set(known)
    if not known:
        raise RuntimeError("Нет предыдущих постов ФармТрофа для сверки")
    print("Читаю публичную ленту точек без входа")
    cursor = None
    cursors = set()
    fresh = {}
    total = known_streak = 0
    for pages in range(1, min(max_pages, PAGE_LIMIT) + 1):
        if pages > 1:
            time.sleep(2.5)
        data = fetch_page(cursor)
        if not isinstance(data, dict) or data.get("ok") is not True:
            raise ValueError("Нет доступа к публичной ленте")
        posts, paging = data.get("posts"), data.get("paging")
        if (not isinstance(posts, list) or not isinstance(paging, dict)
                or not isinstance(paging.get("has_more"), bool) or (not posts and paging["has_more"])):
            raise ValueError("Неполная страница точек")
        has_new = False
        for post in posts:
            key = farmtrof_parse.identity(post) if isinstance(post, dict) else None
            if not key:
                raise ValueError("Нет номера поста")
            if key not in known:
                fresh.setdefault(key, post)
                has_new = True
        total += len(posts)
        if progress:
            progress(pages, total)
        known_streak = 0 if has_new else known_streak + 1
        if not paging["has_more"] or known_streak >= 2:
            return {"pages": pages, "total": total, "posts": list(fresh.values()),
                    "reason": "end" if not paging["has_more"] else "caught-up"}
        cursor = paging.get("next_cursor")
        if not isinstance(cursor, str) or not cursor or cursor in cursors:
            raise ValueError("Неверное продолжение ленты")
        cursors.add(cursor)
    raise RuntimeError("Достигнут предел страниц до конца сбора")


def save(result):
    if not result.get("total") or result.get("reason") not in ("caught-up", "end"):
        raise RuntimeError("Неполный сбор точек ФармТрофа")
    posts = result["posts"]
    if any(not farmtrof_parse.identity(post) for post in posts):
        raise RuntimeError("Не удалось определить номера постов")
    if posts:
        farmtrof_capture.save("https://" + HOST + FEED,
                              json.dumps({"posts": posts}, ensure_ascii=False))
    print(f"Проверено постов ФармТрофа: {result['total']}, новых: {len(posts)}")
