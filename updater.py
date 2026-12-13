import gzip
import hashlib
import json
import os
import urllib.request
from pathlib import Path

from paths import APP, DATA, FROZEN

SPOTS = DATA / "spots.json"
CONFIG = APP / "config.json"
UA = "FishPoint-updater"


def config():
    try:
        return json.loads(CONFIG.read_text(encoding="utf-8"))
    except Exception:
        return {}


def base_url():
    c = config()
    repo, tag = c.get("repo", ""), c.get("tag", "db")
    if not repo or "/" not in repo or repo.startswith("OWNER/"):
        return None
    return f"https://github.com/{repo}/releases/download/{tag}/"


def is_collector():
    return not FROZEN and (DATA / "collector").is_file()


def local_version():
    try:
        with SPOTS.open(encoding="utf-8") as f:
            return json.load(f).get("generatedAt", "")
    except Exception:
        return ""


def _get(url, timeout=30):
    req = urllib.request.Request(url, headers={"User-Agent": UA, "Cache-Control": "no-cache"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def remote_manifest():
    url = base_url()
    if not url:
        raise RuntimeError("В config.json не указан репозиторий с базой")
    return json.loads(_get(url + "manifest.json"))


def update(log=print, force=False):
    log("Проверяю обновления базы…")
    m = remote_manifest()
    local = local_version()
    if not force and local and m["generatedAt"] <= local:
        log("База актуальна")
        return "current"
    log(f"Скачиваю базу ({m.get('size', 0) // 1024} КБ)…")
    gz = _get(base_url() + m.get("file", "spots.json.gz"), timeout=120)
    if not m.get("sha256") or hashlib.sha256(gz).hexdigest() != m["sha256"]:
        raise RuntimeError("Файл базы повреждён при загрузке, попробуйте ещё раз")
    raw = gzip.decompress(gz)
    db = json.loads(raw)
    if not isinstance(db.get("spots"), list):
        raise RuntimeError("В релизе не база точек")
    DATA.mkdir(parents=True, exist_ok=True)
    if is_collector() and SPOTS.exists():
        import merge
        result = merge.build(remote=db)
        log(f"Общая база объединена с местными данными: {result['spots']} точек")
        return "updated"
    tmp = SPOTS.with_suffix(".json.tmp")
    tmp.write_bytes(raw)
    os.replace(tmp, SPOTS)
    log(f"База обновлена: {len(db['spots'])} точек")
    return "updated"


if __name__ == "__main__":
    import sys
    print(update(force="--force" in sys.argv))
