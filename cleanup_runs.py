"""Очистка истории сборщика FishPoint в GitHub Actions."""
import json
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


if __name__ == "__main__":
    ids = candidates()
    print(f"Старых запусков к удалению: {len(ids)}", flush=True)
    for run_id in ids:
        subprocess.run(["gh", "api", "--method", "DELETE", f"{API}/{run_id}"], check=True)
        time.sleep(1)
