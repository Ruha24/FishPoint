"""Общий часовой интервал для кафе и точек, включая резервные запуски."""
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone

from cafe import SCHEDULE_INTERVAL

import publish
import updater

REPO = "Ruha24/FishPoint"
COLLECT_STEPS = {"Собрать заказы кафе", "Собрать кафе и точки ФармТрофа"}


def due(assets, now):
    for asset in assets:
        if asset["name"] == "cafe.json" and asset["state"].lower() == "uploaded":
            updated = datetime.fromisoformat(asset["updatedAt"].replace("Z", "+00:00"))
            return (now - updated).total_seconds() >= SCHEDULE_INTERVAL
    return True


def next_attempt(api, now, current_id, failed_login_run=""):
    """Учитываем фактический старт сбора, включая неудачи и внешние запуски."""
    runs = api("actions/workflows/cafe.yml/runs?branch=main&per_page=100")["workflow_runs"]
    last = 0
    for run in runs:
        if run["id"] == current_id or run["status"] != "completed":
            continue
        if datetime.fromisoformat(run["updated_at"]).timestamp() <= now - SCHEDULE_INTERVAL:
            continue
        # Повторный запуск может пропустить вход, хотя первая попытка уже его выполнила.
        for job in api(f"actions/runs/{run['id']}/jobs?filter=all&per_page=100")["jobs"]:
            # После смены пароля оператор может исключить одну неудачную попытку.
            # Если заказы публиковались или запуск повторяли, интервал сохраняется.
            if (str(run["id"]) == failed_login_run and run.get("run_attempt") == 1
                    and run.get("conclusion") == "failure" and job.get("conclusion") == "failure"
                    and any(s["name"] == "Обновить список заказов" and s["conclusion"] == "skipped"
                            for s in job.get("steps", []))):
                continue
            for step in job.get("steps", []):
                if step["name"] in COLLECT_STEPS and step["conclusion"] != "skipped" and step["started_at"]:
                    last = max(last, datetime.fromisoformat(step["started_at"]).timestamp())
    return last + SCHEDULE_INTERVAL


def check_interval():
    def api(path):
        return json.loads(subprocess.check_output(["gh", "api", f"repos/{REPO}/{path}"]))

    # При ошибке GitHub или повторном выполнении старого задания вход не выполняется.
    if int(os.environ["GITHUB_RUN_ATTEMPT"]) > 1:
        print("Для повторного сбора запустите новое задание.")
        return
    failed = ""
    if os.getenv("GITHUB_EVENT_NAME") == "workflow_dispatch":
        failed = os.environ.get("FAILED_LOGIN_RUN", "").strip()
    deadline = next_attempt(api, time.time(), int(os.environ["GITHUB_RUN_ID"]), failed)
    wait = deadline - time.time()
    # GitHub запускает задания с разной задержкой. Если до конца часа
    # осталось несколько минут, дождёмся его без обращений к ФармТрофу.
    if wait > 300:
        print("С предыдущей попытки ещё не прошёл час. Вход пропущен.")
        return
    if wait > 0:
        time.sleep(wait)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        print("due=true", file=out)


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
    if sys.argv[1:] == ["--interval"]:
        check_interval()
        sys.exit(0)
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
