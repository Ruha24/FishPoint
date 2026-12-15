import os
import subprocess
import sys
import threading
import time
from http.client import HTTPConnection, HTTPException
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
os.environ.setdefault("PYTHONIOENCODING", "utf-8")

import appupdate
import server
from paths import DATA


def error(msg):
    try:
        import ctypes
        ctypes.windll.user32.MessageBoxW(None, msg, "FishPoint", 0x10)
    except Exception:
        print(msg, file=sys.stderr)


def main():
    if appupdate.apply_pending():
        return
    browser = server.find_browser()
    if not browser:
        error("Для запуска FishPoint нужен Microsoft Edge или Google Chrome.")
        return
    appupdate.start()
    try:
        with server.make_server(0) as srv:
            srv.window = server.WindowSession()
            threading.Thread(target=srv.serve_forever, daemon=True).start()
            try:
                run_window(browser, srv)
            finally:
                srv.shutdown()
    except (OSError, HTTPException) as exc:
        error(f"Не удалось запустить FishPoint.\n{exc}")
        return
    if appupdate.restart_requested.is_set():
        time.sleep(1.5)
        try:
            appupdate.swap()
        except OSError as e:
            error(f"Не удалось установить обновление: {e}")
        appupdate.relaunch()
    else:
        appupdate.apply_on_exit()


def run_window(browser, srv):
    host, port = srv.server_address
    url = f"http://{host}:{port}/"
    # Проверка именно локальной страницы, без системного прокси и внешней сети.
    probe = HTTPConnection(host, port, timeout=10)
    try:
        probe.request("HEAD", "/")
        if probe.getresponse().status != 200:
            raise OSError("Локальная страница FishPoint недоступна.")
    finally:
        probe.close()

    profile = DATA / "window-profile"
    profile.mkdir(parents=True, exist_ok=True)
    proc = subprocess.Popen([
        browser,
        f"--app={url}",
        f"--user-data-dir={profile}",
        "--window-size=1440,920",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-mode",
        "--disable-features=Translate",
    ])
    launched_at = time.monotonic()
    while not appupdate.restart_requested.wait(0.3):
        if proc.poll() is not None and not srv.window.keep_alive(launched_at):
            return
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(10)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    main()
