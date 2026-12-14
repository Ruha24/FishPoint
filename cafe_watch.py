"""Резервный запуск кафе с компьютера сборщика при пропуске расписания."""
import json
import os
from datetime import datetime, timezone

import publish
import updater

REPO = "Ruha24/FishPoint"


def due(assets, now):
    for asset in assets:
        if asset["name"] == "cafe.json" and asset["state"].lower() == "uploaded":
            updated = datetime.fromisoformat(asset["updatedAt"].replace("Z", "+00:00"))
            return (now - updated).total_seconds() >= 12 * 60
    return True


def check():
    if not updater.is_collector() or updater.config().get("repo") != REPO:
        raise RuntimeError("Нужен компьютер сборщика FishPoint")
    gh = publish.gh()

    def run(*args):
        return publish.run(gh, *args, "--repo", REPO).stdout

    assets = json.loads(run("release", "view", "db", "--json", "assets"))["assets"]
    if not due(assets, datetime.now(timezone.utc)):
        return "Заказы свежие"
    runs = json.loads(run("run", "list", "--workflow", "cafe.yml", "--branch", "main",
                          "--limit", "5", "--json", "status"))
    if any(r["status"] != "completed" for r in runs):
        return "Сбор уже запущен или в очереди"
    return "Запрошен сбор " + run("workflow", "run", "cafe.yml", "--ref", "main",
                                  "-f", "force=false").strip()


if __name__ == "__main__":
    os.chdir(publish.ROOT)
    log = updater.DATA / "cafe-watch.log"
    message = "Проверка прервана"
    try:
        message = check()
    except Exception as exc:
        message = "Ошибка проверки " + type(exc).__name__
        raise
    finally:
        with log.open("a", encoding="utf-8") as file:
            print(datetime.now().isoformat(timespec="seconds"), message, file=file)
