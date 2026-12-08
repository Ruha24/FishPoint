"""Самообновление FishPoint.exe из GitHub Releases.

В последнем релизе лежат FishPoint.exe и version.json ({"version", "file", "sha256", "size"}).
Новый exe скачивается рядом со старым как FishPoint.new.exe и подменяет старый при перезапуске
или закрытии приложения: Windows разрешает переименовать запущенный exe, но не удалить его.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

import updater
from paths import FROZEN
from version import VERSION

EXE = Path(sys.executable) if FROZEN else None
NEW = EXE.with_name(EXE.stem + ".new.exe") if EXE else None
OLD = EXE.with_name(EXE.stem + ".old.exe") if EXE else None
META = EXE.with_name(EXE.stem + ".new.json") if EXE else None

status = {"version": VERSION, "state": "idle" if FROZEN else "dev", "latest": None, "error": None}
restart_requested = threading.Event()


def vtuple(v):
    return tuple(int(x) for x in re.findall(r"\d+", str(v)))


def latest_url(name):
    repo = updater.config().get("repo", "")
    if not repo or "/" not in repo:
        return None
    return f"https://github.com/{repo}/releases/latest/download/{name}"


def _pending_version():
    try:
        return json.loads(META.read_text(encoding="utf-8"))["version"]
    except Exception:
        return None


def _drop_pending():
    for f in (NEW, META):
        try:
            f.unlink(missing_ok=True)
        except OSError:
            pass


def swap():
    """Ставит скачанный exe на место текущего. Текущий остаётся как FishPoint.old.exe."""
    try:
        OLD.unlink(missing_ok=True)
    except OSError:
        pass
    os.replace(EXE, OLD)
    try:
        os.replace(NEW, EXE)
    except OSError:
        os.replace(OLD, EXE)
        raise
    try:
        META.unlink(missing_ok=True)
    except OSError:
        pass


def relaunch():
    env = {k: v for k, v in os.environ.items() if not k.startswith(("_PYI", "_MEIPASS"))}
    env["PYINSTALLER_RESET_ENVIRONMENT"] = "1"
    flags = getattr(subprocess, "DETACHED_PROCESS", 0) | getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)
    subprocess.Popen([str(EXE)], env=env, close_fds=True, creationflags=flags, cwd=str(EXE.parent))


def apply_pending():
    """При запуске: если новая версия уже скачана, ставит её и перезапускается. True: этот процесс должен выйти."""
    if not FROZEN or not NEW.exists():
        return False
    v = _pending_version()
    if not v or vtuple(v) <= vtuple(VERSION):
        _drop_pending()
        return False
    try:
        swap()
    except OSError:
        return False
    relaunch()
    return True


def apply_on_exit():
    """При закрытии: тихо подменяет exe, чтобы следующий запуск был уже новой версией."""
    if FROZEN and status["state"] == "ready" and NEW.exists():
        try:
            swap()
        except OSError:
            pass


def check_download(info, data):
    """Обновление ставится только с контрольной суммой из version.json."""
    want = str(info.get("sha256") or "").lower()
    if not re.fullmatch(r"[0-9a-f]{64}", want):
        raise RuntimeError("в описании обновления нет контрольной суммы, обновление пропущено")
    if info.get("size") is not None and len(data) != int(info["size"]):
        raise RuntimeError("файл обновления скачался не полностью")
    if hashlib.sha256(data).hexdigest() != want:
        raise RuntimeError("файл обновления повреждён при загрузке")


def _download(log=lambda s: None):
    info_url = latest_url("version.json")
    if not info_url:
        status["state"] = "off"
        return
    status["state"] = "checking"
    info = json.loads(updater._get(info_url))
    latest = info["version"]
    status["latest"] = latest
    if vtuple(latest) <= vtuple(VERSION):
        status["state"] = "current"
        return
    if NEW.exists() and _pending_version() == latest:
        status["state"] = "ready"
        return
    status["state"] = "downloading"
    data = updater._get(latest_url(info.get("file", "FishPoint.exe")), timeout=600)
    check_download(info, data)
    part = NEW.with_suffix(".part")
    part.write_bytes(data)
    os.replace(part, NEW)
    META.write_text(json.dumps(info, ensure_ascii=False), encoding="utf-8")
    status["state"] = "ready"


def _worker():
    time.sleep(3)
    try:
        OLD.unlink(missing_ok=True)
    except OSError:
        pass
    try:
        _download()
    except PermissionError:
        status.update(state="error", error="нет прав на запись в папку с FishPoint.exe")
    except Exception as e:
        status.update(state="error", error=str(e))


def start():
    if FROZEN:
        threading.Thread(target=_worker, daemon=True).start()
