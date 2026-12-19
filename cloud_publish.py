"""Ежечасное обновление на чистом исполнителе GitHub Actions."""
import json
import os
import sys

import autopublish
import cloud_ocr
import publish
import scraper
import updater


def inventory():
    db = json.loads(updater.SPOTS.read_bytes())
    farm = set()
    rf4 = 0
    for spot in db["spots"]:
        for post in spot["posts"]:
            if post.get("source") == "farmtrof":
                farm.add(post["id"])
            else:
                rf4 += 1
    if not rf4:
        raise RuntimeError("В базе нет постов rf4-map.ru")
    return db["generatedAt"], rf4, farm


def run(prepare=False):
    repo = os.environ.get("GITHUB_REPOSITORY")
    if not repo or repo != updater.config()["repo"] or os.environ.get("GITHUB_ACTIONS") != "true":
        raise RuntimeError("Нужен чистый каталог GitHub Actions в репозитории FishPoint")
    if prepare:
        if updater.DATA.exists():
            raise RuntimeError("Каталог данных уже существует")
        updater.update(force=True)
        return
    version, count, farm = inventory()
    before = autopublish.content_hash()
    scraper.main([])
    new_version, new_count, new_farm = inventory()
    print(f"Постов ФармТрофа: {len(farm)} → {len(new_farm)}")
    if farm - new_farm or new_count < count * 0.9:
        raise RuntimeError(f"Неполный сбор: rf4-map {count} → {new_count}, "
                           f"потеряно постов ФармТрофа: {len(farm - new_farm)}")
    try:
        cloud_ocr.run(updater.SPOTS)
    except Exception as exc:
        # Сбой распознавания не должен препятствовать обновлению точек.
        print(f"::warning::Не удалось обновить снасти RF4Map ({type(exc).__name__}).")
    after = autopublish.content_hash()
    if not before or not after or new_version <= version:
        raise RuntimeError("Не удалось проверить новую версию базы")
    if before == after:
        print("Точки, посты и сборки не изменились")
        return
    if updater.remote_manifest()["generatedAt"] != version:
        raise RuntimeError("За время сбора уже вышла другая версия базы")
    publish.publish()


if __name__ == "__main__":
    run(prepare=sys.argv[1:] == ["--prepare"])
