import json
import os
import shutil
import socket
import subprocess
import sys
import threading
import urllib.request
import webbrowser
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import appupdate
import farmtrof_capture
import updater

from paths import APP, DATA

ROOT = APP
WEB = APP / "web"
PORT = 8765

state = {"running": False, "log": "", "ok": None}


def _merge_after_collect():
    farmtrof_capture.status["merging"] = True
    try:
        import merge
        farmtrof_capture.status["merge"] = merge.build()
    except Exception as e:
        farmtrof_capture.status["merge"] = {"error": str(e)}
    finally:
        farmtrof_capture.status["merging"] = False


farmtrof_capture.on_collect_done = _merge_after_collect

FT_URL = "https://rr4farmtrof.com/pages/points.php"


def find_browser():
    for c in [
        os.path.expandvars(r"%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe"),
        os.path.expandvars(r"%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"),
        os.path.expandvars(r"%LocalAppData%\Microsoft\Edge\Application\msedge.exe"),
        os.path.expandvars(r"%ProgramFiles%\Google\Chrome\Application\chrome.exe"),
        os.path.expandvars(r"%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe"),
        os.path.expandvars(r"%LocalAppData%\Google\Chrome\Application\chrome.exe"),
    ]:
        if os.path.isfile(c):
            return c
    return shutil.which("msedge") or shutil.which("chrome")


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def open_farmtrof():
    saved = DATA / "farmtrof" / "window.json"
    try:
        old = json.loads(saved.read_text(encoding="utf-8"))["port"]
        urllib.request.urlopen(f"http://127.0.0.1:{old}/json/version", timeout=2).read()
        if not (farmtrof_capture.current and farmtrof_capture.current.port == old and farmtrof_capture.status["connected"]):
            farmtrof_capture.start(old)
        return True
    except Exception:
        pass
    browser = find_browser()
    if not browser:
        return False
    profile = DATA / "farmtrof-window"
    profile.mkdir(parents=True, exist_ok=True)
    port = free_port()
    saved.parent.mkdir(parents=True, exist_ok=True)
    saved.write_text(json.dumps({"port": port}), encoding="utf-8")
    subprocess.Popen([
        browser, f"--app={FT_URL}", f"--user-data-dir={profile}",
        f"--remote-debugging-port={port}", "--remote-allow-origins=http://127.0.0.1",
        "--window-size=1400,920", "--no-first-run", "--no-default-browser-check",
    ])
    farmtrof_capture.start(port)
    return True


def run_task(fn, *a):
    state.update(running=True, log="", ok=None)

    def log(line):
        state["log"] = (state["log"] + line + "\n")[-4000:]
    try:
        state["result"] = fn(*a, log=log)
        state["ok"] = True
    except Exception as e:
        log(f"Ошибка: {e}")
        state["ok"] = False
    finally:
        state["running"] = False


def start_task(fn, *a):
    if state["running"]:
        return False
    state["running"] = True
    threading.Thread(target=run_task, args=(fn, *a), daemon=True).start()
    return True


class _LogWriter:
    def __init__(self, log):
        self.log, self.buf = log, ""

    def write(self, text):
        self.buf += text
        while "\n" in self.buf:
            line, self.buf = self.buf.split("\n", 1)
            if line.strip():
                self.log(line)

    def flush(self):
        pass


def scrape(log):
    import contextlib
    import scraper
    w = _LogWriter(log)
    try:
        with contextlib.redirect_stdout(w), contextlib.redirect_stderr(w):
            scraper.main([])
    except SystemExit as e:
        raise RuntimeError(f"сбор прерван ({e.code})")
    return "updated"


def local_update(log):
    try:
        updater.update(log=log)
    except Exception as e:
        log(f"Общая база недоступна: {e}")
    log("Собираю свежие точки с rf4-map.ru, это займёт 5–10 минут…")
    return scrape(log)


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=str(WEB), **kw)

    def log_message(self, *a):
        pass

    def send_json(self, obj, code=200):
        body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path.startswith("/data/spots.json"):
            f = DATA / "spots.json"
            if not f.exists():
                return self.send_json({"error": "no data"}, 404)
            body = f.read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path.startswith("/api/config"):
            return self.send_json({"collector": updater.is_collector(), "remote": bool(updater.base_url())})
        if self.path.startswith("/api/status"):
            return self.send_json(state)
        if self.path.startswith("/api/app"):
            return self.send_json(appupdate.status)
        if self.path.startswith("/api/farmtrof/status"):
            return self.send_json({"captured": farmtrof_capture.count(), **farmtrof_capture.status})
        return super().do_GET()

    def do_POST(self):
        if self.path.startswith("/api/app/restart"):
            if appupdate.status["state"] != "ready":
                return self.send_json({"ok": False}, 409)
            appupdate.restart_requested.set()
            return self.send_json({"ok": True})
        if self.path.startswith("/api/farmtrof/collect"):
            from urllib.parse import parse_qs, urlparse
            q = parse_qs(urlparse(self.path).query)
            w = farmtrof_capture.current
            if not w or not farmtrof_capture.status.get("connected"):
                return self.send_json({"ok": False, "error": "Сначала откройте окно ФармТрофа"}, 409)
            try:
                import farmtrof_parse
                known = farmtrof_parse.known_ids()
            except Exception:
                known = []
            ok = w.collect(max_pages=int(q.get("max_pages", ["400"])[0]), known_ids=known)
            return self.send_json({"ok": ok})
        if self.path.startswith("/api/farmtrof/open"):
            ok = open_farmtrof()
            return self.send_json({"ok": ok}, 200 if ok else 500)
        if self.path.startswith("/api/refresh"):
            start_task(scrape if updater.is_collector() else local_update)
            return self.send_json({"started": True})
        if self.path.startswith("/api/publish"):
            if not updater.is_collector():
                return self.send_json({"ok": False}, 403)
            import publish
            start_task(publish.publish)
            return self.send_json({"started": True})
        self.send_error(404)


def make_server(port=PORT):
    srv = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    if not updater.is_collector() and updater.base_url():
        start_task(lambda log: updater.update(log=log))
    return srv


def main():
    srv = make_server()
    url = f"http://localhost:{PORT}"
    print(f"FishPoint: {url}  (Ctrl+C — выход)")
    if "--no-browser" not in sys.argv:
        threading.Timer(0.6, lambda: webbrowser.open(url)).start()
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
