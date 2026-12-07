"""Собирает FishPoint.exe и выкладывает его новым релизом на GitHub.

Перед запуском поднимите VERSION в version.py. У игроков приложение
само скачает новую версию и предложит перезапуститься.

    python release.py "Что нового в этой версии"
"""
import hashlib
import json
import subprocess
import sys

import publish
import updater
from version import VERSION

ROOT = publish.ROOT
EXE = ROOT / "dist" / "FishPoint.exe"


def main():
    notes = sys.argv[1] if len(sys.argv) > 1 else f"FishPoint {VERSION}"
    repo = updater.config().get("repo", "")
    tag = f"v{VERSION}"
    gh = publish.gh()
    if publish.run(gh, "release", "view", tag, "-R", repo, check=False).returncode == 0:
        raise RuntimeError(f"Релиз {tag} уже есть. Поднимите VERSION в version.py")

    print(f"Собираю FishPoint.exe {VERSION}…")
    if subprocess.run(["cmd", "/c", str(ROOT / "build.bat")], cwd=ROOT).returncode or not EXE.exists():
        raise RuntimeError("Сборка не удалась")

    data = EXE.read_bytes()
    info = {"version": VERSION, "file": "FishPoint.exe",
            "sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}
    (ROOT / "dist" / "version.json").write_text(json.dumps(info, indent=1), encoding="utf-8")

    print(f"Публикую релиз {tag} ({len(data) // 1024 // 1024} МБ)…")
    publish.run(gh, "release", "create", tag, str(EXE), str(ROOT / "dist" / "version.json"),
                "-R", repo, "--title", f"FishPoint {VERSION}", "--notes", notes, "--latest")
    print(f"Готово: https://github.com/{repo}/releases/tag/{tag}")


if __name__ == "__main__":
    try:
        main()
    except Exception as e:
        print("Ошибка:", e)
        sys.exit(1)
