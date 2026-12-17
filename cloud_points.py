"""Сбор новых точек ФармТрофа перед объединением общей базы."""
import json

import farmtrof_capture
import farmtrof_parse
from cloud_login import SITE, open_section


def collect(page):
    known = list(farmtrof_parse.base_ids())
    if not known:
        raise RuntimeError("Нет предыдущих постов ФармТрофа для сверки")
    print("Открываю страницу точек")
    open_section(page, "/pages/points.php")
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
