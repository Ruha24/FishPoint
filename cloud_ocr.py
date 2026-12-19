"""Поиск комплектов на свежих общедоступных фотографиях RF4Map.

Фотографии и распознанный текст не записываются в базу или кэш Actions.
В кэше остаётся только результат сопоставления с каталогом по хешу фото.
"""
import http.client
import json
import os
import shutil
import subprocess
import time
from datetime import datetime

from paths import APP, DATA
from rig_photo import MAX_BYTES, RF_IMAGE as IMAGE, complete_kit, quality, read_rig


CACHE = DATA / "rf4-ocr.json"
RIGS = APP / "web" / "rigs.json"
MAX_IMAGES = 32
TIME_BUDGET = 180
RECENT_DAYS = 14


def read_screen(path):
    # Принимаем только пути из двух каталогов. Никаких cookies или редиректов.
    if not IMAGE.fullmatch(path):
        raise ValueError("Неизвестный путь изображения")
    client = http.client.HTTPSConnection("rf4-map.ru", timeout=10)
    try:
        client.request("GET", path, headers={"User-Agent": "FishPoint"})
        with client.getresponse() as response:
            if response.status in (403, 429, 401):
                raise PermissionError("Доступ к фото ограничен")
            if response.status in (404, 410):
                return None
            if response.status != 200 or response.headers.get_content_type() not in {
                    "image/jpeg", "image/png", "image/webp"}:
                raise OSError("Фото не получено")
            image = response.read(MAX_BYTES + 1)
    finally:
        client.close()
    if len(image) > MAX_BYTES:
        return None
    result = subprocess.run(
        ["tesseract", "stdin", "stdout", "-l", "rus+eng", "--psm", "11"],
        input=image, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True, timeout=15,
        env={"PATH": os.environ.get("PATH", ""), "OMP_THREAD_LIMIT": "1", "LANG": "C.UTF-8"})
    return read_rig(result.stdout.decode("utf-8", "replace"))


def enrich(posts, cache, bundled, read=read_screen, limit=MAX_IMAGES):
    cutoff = time.time() - RECENT_DAYS * 86400
    deadline = time.monotonic() + TIME_BUDGET
    queue = []
    stats = dict(images=0, matched=0, bundled=0, errors=0)
    for post in posts:
        if post.get("source") != "rf4map":
            continue
        media = [path for path in post.get("media", []) if isinstance(path, str) and IMAGE.fullmatch(path)]
        kit = bundled.get(post["id"])
        current = post.get("rod")
        if kit and (not kit.get("photoHash") or any(IMAGE.fullmatch(path)[1] == kit["photoHash"] for path in media)):
            if not current or quality(kit) > quality(current):
                post["rod"] = current = kit
                stats["bundled"] += 1
        if current and complete_kit(current):
            continue
        try:
            posted = datetime.fromisoformat(post.get("date") or "").timestamp()
        except (ValueError, TypeError, OverflowError, OSError):
            continue
        if posted < cutoff:
            continue
        if media:
            # Первым часто идёт скриншот улова. Начинаем со второго и третьего фото.
            queue.append((posted, post, media[1:4] + media[:1] + media[4:]))

    active = {IMAGE.fullmatch(path)[1] for _, _, media in queue for path in media}
    for key in list(cache):
        if key not in active:
            del cache[key]
    failures = 0
    for _, post, media in sorted(queue, key=lambda row: row[0], reverse=True):
        best = post.get("rod")
        initial = best
        for path in media:
            key = IMAGE.fullmatch(path)[1]
            if best and best.get("photoHash") == key:
                continue
            if key not in cache:
                if stats["images"] >= limit or time.monotonic() >= deadline:
                    continue
                if stats["images"]:
                    time.sleep(1)
                stats["images"] += 1
                try:
                    cache[key] = read(path)
                    failures = 0
                except PermissionError:
                    print("::warning::Доступ к фото RF4Map ограничен. Распознавание остановлено.")
                    stats["errors"] += 1
                    return stats
                except (OSError, http.client.HTTPException, subprocess.SubprocessError):
                    # Временные ошибки не сохраняем. Следующую попытку сделаем при новом сборе.
                    stats["errors"] += 1
                    failures += 1
                    if failures >= 3:
                        print("::warning::Три ошибки чтения фото RF4Map. Распознавание остановлено.")
                        return stats
                    continue
            if cache[key]:
                kit = {**cache[key], "photoHash": key, "photo": post["media"].index(path)}
                if not best or quality(kit) > quality(best):
                    if best is initial:
                        stats["matched"] += 1
                    post["rod"] = best = kit
                if complete_kit(best):
                    break
    return stats


def ocr_available():
    if not shutil.which("tesseract"):
        return False
    try:
        languages = subprocess.check_output(
            ["tesseract", "--list-langs"], timeout=8, stderr=subprocess.STDOUT)
        return {b"rus", b"eng"}.issubset(languages.splitlines())
    except (OSError, subprocess.SubprocessError):
        return False


def run(file):
    try:
        cache = json.loads(CACHE.read_bytes())
        if not isinstance(cache, dict):
            cache = {}
    except (OSError, ValueError):
        cache = {}
    db = json.loads(file.read_bytes())
    bundled = json.loads(RIGS.read_bytes())
    posts = (p for spot in db["spots"] for p in spot["posts"])
    available = ocr_available()
    if not available:
        print("::warning::Недоступен Tesseract с языками rus и eng. Использую уже распознанные снасти.")
    stats = enrich(posts, cache, bundled, limit=MAX_IMAGES if available else 0)
    print(f"RF4Map — проверено фото: {stats['images']}, распознано сборок: {stats['matched']}, "
          f"из справочника: {stats['bundled']}, ошибок: {stats['errors']}")
    if stats["matched"] or stats["bundled"]:
        tmp = file.with_suffix(".tmp")
        tmp.write_text(json.dumps(db, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
        tmp.replace(file)
    CACHE.write_text(json.dumps(cache, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    return stats
