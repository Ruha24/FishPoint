"""Сбор rf4-map.ru, сборка базы и публикация в GitHub Releases без участия человека.

Для Планировщика Windows на компьютере сборщика (там, где есть data/collector):

    python autopublish.py                 один прогон сейчас
    python autopublish.py --install 06:00 каждый день в 06:00 (время можно другое)
    python autopublish.py --uninstall     убрать задание

Посты ФармТрофа сюда попадают из уже сохранённых ответов сайта: сам ФармТроф
требует открытого окна и иногда капчу, поэтому его по-прежнему собирают вручную.
Журнал пишется в data/autopublish.log.
"""
import contextlib
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
os.environ.setdefault("PYTHONIOENCODING", "utf-8")

from paths import DATA  # noqa: E402

TASK = "FishPoint-autopublish"
LOG = DATA / "autopublish.log"
LOCK = DATA / "autopublish.lock"
LOG_MAX = 512 * 1024


class Log:
    def __init__(self, path):
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.exists() and path.stat().st_size > LOG_MAX:
            old = path.read_text(encoding="utf-8", errors="replace")
            path.write_text(old[-LOG_MAX // 2:], encoding="utf-8")
        self.f = path.open("a", encoding="utf-8")
        self.buf = ""

    def __call__(self, line):
        self.f.write(f"{datetime.now():%Y-%m-%d %H:%M:%S} {line}\n")
        self.f.flush()

    def write(self, text):
        self.buf += text
        while "\n" in self.buf:
            line, self.buf = self.buf.split("\n", 1)
            if line.strip():
                self(line)

    def flush(self):
        pass


def content_hash():
    """Хэш точек без даты сборки: если на сайте ничего не поменялось, публиковать незачем."""
    try:
        db = json.loads((DATA / "spots.json").read_text(encoding="utf-8"))
    except Exception:
        return None
    # Тот же ID может получить новую снасть, уточнённые координаты или исправленный текст.
    # Даты самой сборки и порядок записи строк на результат не влияют.
    spots = sorted(db.get("spots", []), key=lambda s: s["id"])
    for spot in spots:
        spot["posts"].sort(key=lambda p: str(p.get("id")))
    waters = sorted(db.get("waterbodies", []), key=lambda w: w["slug"])
    content = json.dumps([waters, spots], sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return hashlib.sha256(content.encode("utf-8")).hexdigest()


@contextlib.contextmanager
def single_run():
    try:
        if LOCK.exists() and time.time() - LOCK.stat().st_mtime < 3 * 3600:
            raise RuntimeError("прошлый прогон ещё идёт (data/autopublish.lock)")
        LOCK.write_text(str(os.getpid()), encoding="utf-8")
        yield
    finally:
        if LOCK.exists() and LOCK.read_text(encoding="utf-8").strip() == str(os.getpid()):
            LOCK.unlink(missing_ok=True)


def run(log):
    import publish
    import scraper
    import updater

    if not updater.is_collector():
        raise RuntimeError("это не компьютер сборщика: нет data/collector")
    before = content_hash()
    log("Собираю rf4-map.ru…")
    with contextlib.redirect_stdout(log), contextlib.redirect_stderr(log):
        scraper.main([])
    if content_hash() == before:
        log("Новых постов нет, публикация не нужна")
        return "same"
    publish.publish(log=log)
    return "published"


def install(at):
    if not re.fullmatch(r"([01]\d|2[0-3]):[0-5]\d", at):
        raise SystemExit("Время в формате ЧЧ:ММ, например 06:00")
    pyw = Path(sys.executable).with_name("pythonw.exe")
    exe = pyw if pyw.exists() else Path(sys.executable)
    cmd = f'"{exe}" "{Path(__file__).resolve()}"'
    p = subprocess.run(["schtasks", "/Create", "/F", "/SC", "DAILY", "/ST", at, "/TN", TASK, "/TR", cmd],
                       capture_output=True, text=True, errors="replace")
    print(p.stdout.strip() or p.stderr.strip())
    if p.returncode:
        raise SystemExit(1)
    print(f"Задание «{TASK}»: каждый день в {at}. Журнал: {LOG}")


def uninstall():
    p = subprocess.run(["schtasks", "/Delete", "/F", "/TN", TASK], capture_output=True, text=True, errors="replace")
    print(p.stdout.strip() or p.stderr.strip())


def main(argv):
    if argv[:1] == ["--install"]:
        return install(argv[1] if len(argv) > 1 else "06:00")
    if argv[:1] == ["--uninstall"]:
        return uninstall()
    log = Log(LOG)
    try:
        with single_run():
            log(f"Итог: {run(log)}")
    except BaseException as e:
        msg = f"код {e.code}" if isinstance(e, SystemExit) else str(e)
        log(f"Ошибка: {msg}")
        sys.exit(1)


if __name__ == "__main__":
    main(sys.argv[1:])
