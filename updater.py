import gzip
import hashlib
import json
import os
import shutil
import ssl
import time
import urllib.error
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


def local_stats():
    try:
        with SPOTS.open(encoding="utf-8") as f:
            db = json.load(f)
            return db.get("generatedAt", ""), len(db["spots"])
    except Exception:
        return "", 0


def _ssl_context():
    context = ssl.create_default_context()
    try:
        import certifi
    except ImportError:
        pass  # Source installations can still use the system trust store.
    else:
        context.load_verify_locations(cafile=certifi.where())
    return context


def _get_with_headers(url, timeout=30, etag=None):
    req = urllib.request.Request(url, headers={"User-Agent": UA, "Cache-Control": "no-cache"})
    if etag:
        req.add_header("If-None-Match", etag)
    try:
        with urllib.request.urlopen(req, timeout=timeout, context=_ssl_context()) as r:
            return r.read(), r.headers
    except urllib.error.HTTPError as exc:
        if etag and exc.code == 304:
            exc.close()
            return None, exc.headers
        raise
    except urllib.error.URLError as exc:
        if isinstance(exc.reason, ssl.SSLCertVerificationError):
            raise RuntimeError("Не удалось проверить сертификат сервера. Проверьте дату и время Windows, установите обновления системы или попробуйте другую сеть.") from exc
        raise


def _get(url, timeout=30):
    return _get_with_headers(url, timeout)[0]


def remote_manifest():
    url = base_url()
    if not url:
        raise RuntimeError("В config.json не указан репозиторий с базой")
    return json.loads(_get(url + "manifest.json"))


_changes = {"checkedAt": None, "updatedAt": None, "newPosts": None}


def changes():
    return _changes.copy()


def _post_ids(db):
    return {str(p["id"]) for s in db["spots"] if s.get("waterbody") != "strafnoi_prud"
            for p in s["posts"] if p.get("id") is not None}


def update(log=print, force=False):
    log("Проверяю обновления базы…")
    m = remote_manifest()
    _changes["checkedAt"] = int(time.time() * 1000)
    local, count = local_stats()
    expected = m.get("spots", 0)
    # A partial snapshot can carry a later timestamp than the shared release.
    repair = bool(local and not is_collector() and count < expected * 0.9)
    if not force and not repair and local and m["generatedAt"] <= local:
        # Восстанавливаем сравнение с прошлой загрузкой при смене порта или перезапуске.
        try:
            last = json.loads((DATA / "last-update.json").read_bytes())
            if last["version"] == local and isinstance(last["updatedAt"], int):
                _changes.update(updatedAt=last["updatedAt"], newPosts=last["newPosts"])
        except (OSError, ValueError, TypeError, KeyError):
            pass
        log("База актуальна")
        return "current"
    log(f"Скачиваю базу ({m.get('size', 0) // 1024} КБ)…")
    gz = _get(base_url() + m.get("file", "spots.json.gz"), timeout=120)
    if not m.get("sha256") or hashlib.sha256(gz).hexdigest() != m["sha256"]:
        raise RuntimeError("Файл базы повреждён при загрузке, попробуйте ещё раз")
    raw = gzip.decompress(gz)
    db = json.loads(raw)
    if not isinstance(db.get("spots"), list) or not db["spots"]:
        raise RuntimeError("В релизе не база точек")
    if db.get("generatedAt") != m["generatedAt"] or (expected and len(db["spots"]) != expected):
        raise RuntimeError("База не совпадает с описанием релиза. Повторите обновление позже.")
    if not is_collector() and len(db["spots"]) < count * 0.9:
        raise RuntimeError("В новой базе слишком мало точек. Сохранена текущая база.")
    DATA.mkdir(parents=True, exist_ok=True)
    if is_collector() and SPOTS.exists():
        import merge
        result = merge.build(remote=db)
        log(f"Общая база объединена с местными данными: {result['spots']} точек")
        return "updated"
    if repair and local >= m["generatedAt"]:
        backup = SPOTS.with_name(f"spots-backup-{SPOTS.stat().st_mtime_ns}.json")
        shutil.copy2(SPOTS, backup)
        log(f"Восстанавливаю базу: {count} → {expected} точек. Копия: {backup.name}")
    # При первой загрузке нет предыдущей базы для сравнения.
    added = None
    if local and not repair:
        try:
            added = len(_post_ids(db) - _post_ids(json.loads(SPOTS.read_bytes())))
        except (OSError, ValueError, TypeError, KeyError, AttributeError):
            pass
    tmp = SPOTS.with_suffix(".json.tmp")
    tmp.write_bytes(raw)
    os.replace(tmp, SPOTS)
    _changes.update(updatedAt=int(time.time() * 1000), newPosts=added)
    if FROZEN:
        try:
            status = DATA / "last-update.json"
            tmp = status.with_suffix(".tmp")
            tmp.write_text(json.dumps({**_changes, "version": db["generatedAt"]}), encoding="utf-8")
            tmp.replace(status)
        except OSError:
            pass
    log(f"База обновлена: {len(db['spots'])} точек")
    return "updated"


if __name__ == "__main__":
    import sys
    print(update(force="--force" in sys.argv))
