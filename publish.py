import gzip
import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import updater

ROOT = Path(__file__).resolve().parent
DIST = ROOT / "dist"


def gh():
    exe = shutil.which("gh")
    for c in [r"C:\Program Files\GitHub CLI\gh.exe", r"C:\Program Files (x86)\GitHub CLI\gh.exe"]:
        if not exe and Path(c).is_file():
            exe = c
    if not exe:
        raise RuntimeError("Не найден GitHub CLI (gh). Установите: winget install GitHub.cli")
    return exe


def git_token():
    p = subprocess.run(["git", "credential", "fill"], input="protocol=https\nhost=github.com\n\n",
                       capture_output=True, text=True, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    for line in p.stdout.splitlines():
        if line.startswith("password="):
            return line[len("password="):]
    return None


def gh_env():
    env = dict(os.environ)
    if not env.get("GH_TOKEN"):
        token = git_token()
        if token:
            env["GH_TOKEN"] = token
    return env


def run(*args, check=True):
    p = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace", env=gh_env(),
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    if check and p.returncode:
        raise RuntimeError((p.stderr or p.stdout).strip())
    return p


def publish(log=print):
    c = updater.config()
    repo, tag = c.get("repo", ""), c.get("tag", "db")
    if not updater.base_url():
        raise RuntimeError("Укажите репозиторий в config.json")
    raw = updater.SPOTS.read_bytes()
    db = json.loads(raw)
    DIST.mkdir(exist_ok=True)
    gz = gzip.compress(raw, 9, mtime=0)
    (DIST / "spots.json.gz").write_bytes(gz)
    manifest = {
        "generatedAt": db["generatedAt"],
        "file": "spots.json.gz",
        "sha256": hashlib.sha256(gz).hexdigest(),
        "size": len(gz),
        "spots": len(db["spots"]),
    }
    (DIST / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=1), encoding="utf-8")
    exe = gh()
    if run(exe, "release", "view", tag, "-R", repo, check=False).returncode:
        log(f"Создаю релиз {tag}…")
        run(exe, "release", "create", tag, "-R", repo, "--title", "База точек FishPoint",
            "--notes", "Общая база точек. Приложение скачивает её само.", "--latest=false")
    log(f"Загружаю базу ({len(gz) // 1024} КБ)…")
    run(exe, "release", "upload", tag, str(DIST / "spots.json.gz"), "-R", repo, "--clobber")
    run(exe, "release", "upload", tag, str(DIST / "manifest.json"), "-R", repo, "--clobber")
    log(f"Опубликовано: {manifest['spots']} точек, версия {manifest['generatedAt']}")
    return manifest


if __name__ == "__main__":
    try:
        publish()
    except Exception as e:
        print("Ошибка:", e)
        sys.exit(1)
