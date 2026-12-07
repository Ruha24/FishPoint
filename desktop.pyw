import os
import subprocess
import sys
import threading
import time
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
    appupdate.start()
    srv = server.make_server(0)
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{port}/"

    browser = server.find_browser()
    if not browser:
        error("Не найден Microsoft Edge или Google Chrome.\nОткройте в браузере: " + url)
        return

    profile = DATA / "window-profile"
    profile.mkdir(parents=True, exist_ok=True)
    proc = subprocess.Popen([
        browser,
        f"--app={url}",
        f"--user-data-dir={profile}",
        "--window-size=1440,920",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-features=Translate",
    ])
    while proc.poll() is None and not appupdate.restart_requested.is_set():
        time.sleep(0.3)
    if appupdate.restart_requested.is_set():
        proc.terminate()
        try:
            proc.wait(10)
        except subprocess.TimeoutExpired:
            proc.kill()
        srv.shutdown()
        time.sleep(1.5)
        try:
            appupdate.swap()
        except OSError as e:
            error(f"Не удалось установить обновление: {e}")
        appupdate.relaunch()
        return
    srv.shutdown()
    appupdate.apply_on_exit()


if __name__ == "__main__":
    main()
