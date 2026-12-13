"""Ежедневное обновление на чистом исполнителе GitHub Actions."""
import json
import os

import autopublish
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


def run():
    repo = os.environ.get("GITHUB_REPOSITORY")
    if not repo or repo != updater.config()["repo"] or updater.DATA.exists():
        raise RuntimeError("Нужен чистый каталог GitHub Actions в репозитории FishPoint")
    updater.update(force=True)
    version, count, farm = inventory()
    before = autopublish.content_hash()
    scraper.main([])
    new_version, new_count, new_farm = inventory()
    if farm - new_farm or new_count < count * 0.9:
        raise RuntimeError(f"Неполный сбор: rf4-map {count} → {new_count}, "
                           f"потеряно постов ФармТрофа: {len(farm - new_farm)}")
    after = autopublish.content_hash()
    if not before or not after or new_version <= version:
        raise RuntimeError("Не удалось проверить новую версию базы")
    if before == after:
        print("Состав постов не изменился")
        return
    if updater.remote_manifest()["generatedAt"] != version:
        raise RuntimeError("За время сбора уже вышла другая версия базы")
    publish.publish()


if __name__ == "__main__":
    run()
