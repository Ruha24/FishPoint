"""Очистка истории сборщика FishPoint в GitHub Actions."""
import http.client
import json
import os
import subprocess
import time
from datetime import datetime

API = "repos/Ruha24/FishPoint/actions/runs"
PATHS = {".github/workflows/cafe.yml", ".github/workflows/spots.yml"}


def obsolete(runs, now):
    completed = {r["id"]: r for r in runs if r["path"] in PATHS
                 and r["head_branch"] == "main" and r["status"] == "completed"}
    ordered = sorted(completed.values(), key=lambda r: (r["created_at"], r["id"]), reverse=True)
    # Планировщик проверяет время попыток сбора за последний час, включая перезапуски.
    return [r["id"] for r in reversed(ordered[10:])
            if datetime.fromisoformat(r["updated_at"]).timestamp() < now - 3600]


def candidates():
    pages = json.loads(subprocess.check_output(
        ["gh", "api", "--paginate", "--slurp", API + "?per_page=100"]))
    return obsolete((r for page in pages for r in page["workflow_runs"]), time.time())


def cleanup():
    ids = candidates()
    print(f"Старых запусков к удалению: {len(ids)}", flush=True)
    headers = {"Authorization": "Bearer " + os.environ["GH_TOKEN"], "User-Agent": "FishPoint"}
    conn = http.client.HTTPSConnection("api.github.com", timeout=15)
    try:
        for index, run_id in enumerate(ids, 1):
            for attempt in range(3):
                try:
                    conn.request("DELETE", f"/{API}/{run_id}", headers=headers)
                    response = conn.getresponse()
                    response.read()
                    if response.status in (204, 404):
                        break
                    if response.status < 500:
                        raise RuntimeError(f"GitHub HTTP {response.status}, run {run_id}")
                    raise ConnectionError(f"GitHub HTTP {response.status}")
                except (OSError, http.client.HTTPException):
                    conn.close()
                    if attempt == 2:
                        raise
                    time.sleep(2 ** attempt)
            if index % 50 == 0:
                print(f"Обработано {index} из {len(ids)}", flush=True)
            time.sleep(1)
    finally:
        conn.close()


if __name__ == "__main__":
    cleanup()
