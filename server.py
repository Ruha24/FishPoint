import json
import os
import select
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.request
import webbrowser
from email.utils import parsedate_to_datetime
from http.client import HTTPException
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import appupdate
import cafe
import updater

from image_cache import ImageCache
from paths import APP, DATA
from photo_reader import PhotoReader, photo_index

ROOT = APP
WEB = APP / "web"
PORT = 8765

state = {"running": False, "log": "", "ok": None}


_collector_lock = threading.Lock()


def _collect_public_points(max_pages):
    import cloud_points
    import farmtrof_parse
    status = farmtrof_capture.status

    def progress(pages, total):
        status.update(pages=pages, posts=total)

    try:
        result = cloud_points.collect(known=farmtrof_parse.known_ids(), max_pages=max_pages, progress=progress)
        cloud_points.save(result)
        status.update(merging=True, collecting=False)
        import merge
        status["merge"] = merge.build()
        status["result"] = {"pages": result["pages"], "total": result["total"]}
    except Exception:
        status["result"] = {"error": "Не удалось обновить точки. Сохранена прежняя база"}
    finally:
        status.update(collecting=False, merging=False)


COLLECTOR = updater.is_collector()
if COLLECTOR:
    import farmtrof_capture

FT_URL = "https://rr4farmtrof.com/pages/points.php"
FT_CAFE = "https://rr4farmtrof.com/pages/cafe.php"
FT_CLOCK = "https://rr4farmtrof.com/assets/js/original-clock.js"


def farmtrof_clock():
    # Время даёт заголовок Date. Код с сайта не загружаем и не исполняем.
    req = urllib.request.Request(FT_CLOCK, method="HEAD", headers={"Cache-Control": "no-cache"})
    try:
        with urllib.request.urlopen(req, timeout=5, context=updater._ssl_context()) as response:
            stamp = parsedate_to_datetime(response.headers["Date"])
            return {"utcMs": int(stamp.timestamp() * 1000)}
    except (OSError, HTTPException, ValueError, TypeError, OverflowError):
        return {"utcMs": None}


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


def open_farmtrof(page="points"):
    if page != "cafe":
        # Ручной просмотр отдельно от авторизованного окна. Сбору он не нужен.
        browser = find_browser()
        if not browser:
            return False
        subprocess.Popen([browser, f"--app={FT_URL}", "--guest", "--no-first-run",
                          "--no-default-browser-check", f"--user-data-dir={DATA / 'farmtrof-guest'}"])
        return True
    url = FT_CAFE
    saved = DATA / "farmtrof" / "window.json"
    try:
        old = json.loads(saved.read_text(encoding="utf-8"))["port"]
        urllib.request.urlopen(f"http://127.0.0.1:{old}/json/version", timeout=2).read()
        if not (farmtrof_capture.current and farmtrof_capture.current.port == old and farmtrof_capture.status["connected"]):
            farmtrof_capture.start(old)
        for _ in range(20):
            w = farmtrof_capture.current
            if w and farmtrof_capture.status.get("connected"):
                try:
                    w.call("Page.navigate", {"url": url})
                except Exception:
                    pass
                break
            time.sleep(0.25)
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
        browser, f"--app={url}", f"--user-data-dir={profile}",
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


_task_lock = threading.Lock()


def start_task(fn, *a):
    with _task_lock:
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


USER = DATA / "user.json"
USER_BACKUPS = DATA / "backup"
USER_MAX = 5 * 1024 * 1024
_user_lock = threading.RLock()
_user_writes = {}


def read_user():
    try:
        return json.loads(USER.read_text(encoding="utf-8"))
    except Exception:
        return None


def write_user(obj):
    """Избранное, заметки и настройки игрока. Раз в день старая версия уходит в backup/, хранится 14 копий."""
    if not isinstance(obj, dict):
        raise ValueError("ожидался объект")
    body = json.dumps(obj, ensure_ascii=False, indent=1)
    if len(body.encode("utf-8")) > USER_MAX:
        raise ValueError("слишком большой файл")
    with _user_lock:
        DATA.mkdir(parents=True, exist_ok=True)
        if USER.exists():
            from datetime import date
            USER_BACKUPS.mkdir(exist_ok=True)
            day = USER_BACKUPS / f"user-{date.today().isoformat()}.json"
            if not day.exists():
                shutil.copy2(USER, day)
                for old in sorted(USER_BACKUPS.glob("user-*.json"))[:-14]:
                    old.unlink(missing_ok=True)
        tmp = USER.with_suffix(".tmp")
        tmp.write_text(body, encoding="utf-8")
        os.replace(tmp, USER)


def accept_user_write(obj, client, sequence, note_only=False):
    """Поздний запрос из того же окна не должен затереть новую запись."""
    with _user_lock:
        if client and sequence <= _user_writes.get(client, -1):
            return
        if note_only:
            sid, entry = obj["id"], obj["note"]
            saved = read_user()
            if saved is None and USER.exists():
                raise ValueError("не удалось прочесть настройки")
            obj = saved or {"v": 1}
            notes = obj.setdefault("notes", {})
            if entry is None:
                notes.pop(sid, None)
            else:
                notes[sid] = entry
        write_user(obj)
        if client:
            if len(_user_writes) >= 128 and client not in _user_writes:
                _user_writes.pop(next(iter(_user_writes)))
            _user_writes[client] = sequence


class WindowSession:
    """Edge может передать окно другому процессу и сразу завершить запускатель."""

    def __init__(self):
        self.lock = threading.Lock()
        self.pages = 0
        self.disconnected = None

    def keep_alive(self, launched_at):
        with self.lock:
            if self.pages:
                return True
            # Первой загрузке нужно больше времени, чем переподключению при F5.
            if self.disconnected is None:
                return time.monotonic() - launched_at < 15
            return time.monotonic() - self.disconnected < 5

    def stream(self, handler):
        with self.lock:
            self.pages += 1
        try:
            handler.send_response(200)
            handler.send_header("Content-Type", "text/event-stream")
            handler.send_header("Cache-Control", "no-store")
            handler.end_headers()
            handler.wfile.write(b"retry: 1000\n\n")
            # Закрытие страницы разрывает соединение даже при работающем в фоне Edge.
            while not select.select([handler.connection], [], [], 10)[0]:
                handler.wfile.write(b": keepalive\n\n")
        except OSError:
            pass
        finally:
            with self.lock:
                self.pages -= 1
                if not self.pages:
                    self.disconnected = time.monotonic()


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

    def send_image(self):
        cache = getattr(self.server, "assets", None)
        key = self.path[len("/assets/"):]
        if self.headers.get("Sec-Fetch-Site") not in (None, "none", "same-origin"):
            return self.send_json({"ok": False}, 403)
        if cache is None or key not in cache.assets:
            return self.send_json({"ok": False}, 404)
        body = cache.get(key)
        if not body:
            return self.send_json({"ok": False}, 503)
        self.send_response(200)
        self.send_header("Content-Type", "image/png" if key.startswith("fish/") else "image/webp")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Cache-Control", "private, max-age=86400")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass  # пользователь ушёл с карточки

    def do_GET(self):
        if self.path == "/api/rigs":
            reader = getattr(self.server, "photos", None)
            snapshot = reader.snapshot() if reader else {}
            if reader and self.headers.get("X-FishPoint-Photo-Cache") == "1":
                snapshot["cached"] = [key for cache in reader.sources.values() for key in cache.keys()]
            return self.send_json(snapshot)
        if self.path.startswith("/photos/"):
            if self.headers.get("Sec-Fetch-Site") not in (None, "same-origin"):
                return self.send_json({"ok": False}, 403)
            reader = getattr(self.server, "photos", None)
            image = reader and reader.get(self.path[len("/photos/"):])
            if not image:
                return self.send_json({"ok": False}, 404)
            kind, body = image
            self.send_response(200)
            self.send_header("Content-Type", kind)
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Cross-Origin-Resource-Policy", "same-origin")
            self.send_header("Cache-Control", "private, max-age=86400")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            try:
                self.wfile.write(body)
            except OSError:
                pass
            return
        if self.path.startswith("/assets/"):
            return self.send_image()
        if self.path == "/api/assets":
            return self.send_json(self.server.assets.info())
        if self.path == "/api/window":
            window = getattr(self.server, "window", None)
            if window is None:
                self.send_response(204)
                self.end_headers()
                return
            return window.stream(self)
        if self.path.startswith("/data/spots.json"):
            f = DATA / "spots.json"
            if not f.exists():
                return self.send_json({"error": "no data"}, 404)
            body = f.read_bytes()
            if getattr(self.server, "photos", None):
                self.server.photos.index = photo_index(json.loads(body))
            self.send_response(200)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path.startswith("/api/user/export"):
            from datetime import date
            body = json.dumps(read_user() or {}, ensure_ascii=False, indent=1).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Disposition", f'attachment; filename="fishpoint-data-{date.today().isoformat()}.json"')
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path.startswith("/api/user"):
            u = read_user()
            if USER.exists() and not isinstance(u, dict):
                return self.send_json({"readError": True}, 500)
            return self.send_json(u if u is not None else {"empty": True})
        if self.path.startswith("/api/config"):
            return self.send_json({"collector": COLLECTOR, "remote": bool(updater.base_url())})
        if self.path.startswith("/api/status"):
            return self.send_json({**state, **updater.changes()})
        if self.path.startswith("/api/app"):
            return self.send_json(appupdate.status)
        if self.path == "/api/clock":
            return self.send_json(farmtrof_clock())
        if self.path == "/api/cafe":
            return self.send_json(cafe.current())
        if self.path.startswith("/api/farmtrof/status"):
            if not COLLECTOR:
                return self.send_json({"ok": False}, 403)
            return self.send_json({"captured": farmtrof_capture.count(), **farmtrof_capture.status})
        return super().do_GET()

    def do_POST(self):
        if self.path.startswith(("/api/cafe/", "/api/farmtrof/", "/api/publish")) and not COLLECTOR:
            return self.send_json({"ok": False}, 403)
        if self.path.startswith(("/api/cafe/", "/api/farmtrof/", "/api/publish", "/api/refresh")):
            if self.headers.get("Origin") not in (f"http://127.0.0.1:{self.server.server_port}",
                                                   f"http://localhost:{self.server.server_port}"):
                return self.send_json({"ok": False}, 403)
        if self.path.startswith("/api/user"):
            if self.headers.get("Origin") not in (None, f"http://127.0.0.1:{self.server.server_address[1]}",
                                                   f"http://localhost:{self.server.server_address[1]}"):
                return self.send_json({"ok": False}, 403)
            try:
                n = int(self.headers.get("Content-Length") or 0)
                if n > USER_MAX:
                    raise ValueError("слишком большой файл")
                accept_user_write(json.loads(self.rfile.read(n).decode("utf-8")),
                                  self.headers.get("X-FishPoint-Window", "")[:64],
                                  int(self.headers.get("X-FishPoint-Write", "0")),
                                  self.path == "/api/user/note")
            except Exception as e:
                return self.send_json({"ok": False, "error": str(e)}, 400)
            return self.send_json({"ok": True})
        if self.path.startswith("/api/app/restart"):
            if appupdate.status["state"] != "ready":
                return self.send_json({"ok": False}, 409)
            appupdate.restart_requested.set()
            return self.send_json({"ok": True})
        if self.path == "/api/cafe/collect":
            with _collector_lock:
                w = farmtrof_capture.current
                ok = bool(w and farmtrof_capture.status["connected"] and w.collect_cafe())
            return self.send_json({"ok": ok}, 200 if ok else 409)
        if self.path.startswith("/api/farmtrof/collect"):
            from urllib.parse import parse_qs, urlparse
            q = parse_qs(urlparse(self.path).query)
            try:
                max_pages = int(q.get("max_pages", ["400"])[0])
            except ValueError:
                return self.send_json({"ok": False}, 400)
            with _collector_lock:
                status = farmtrof_capture.status
                if status["collecting"] or status.get("merging") or cafe.status["running"]:
                    return self.send_json({"ok": False, "error": "Сбор уже идёт"}, 409)
                status.update(collecting=True, pages=0, posts=0, result=None, merge=None)
                threading.Thread(target=_collect_public_points, args=(max_pages,), daemon=True).start()
            return self.send_json({"ok": True})
        if self.path.startswith("/api/farmtrof/open"):
            from urllib.parse import parse_qs, urlparse
            ok = open_farmtrof(parse_qs(urlparse(self.path).query).get("page", ["points"])[0])
            return self.send_json({"ok": ok}, 200 if ok else 500)
        if self.path == "/api/refresh/shared":
            return self.send_json({"started": start_task(updater.update)})
        if self.path.startswith("/api/refresh"):
            start_task(scrape if COLLECTOR else updater.update)
            return self.send_json({"started": True})
        if self.path.startswith("/api/publish"):
            import publish
            start_task(publish.publish)
            return self.send_json({"started": True})
        self.send_error(404)


class FishPointServer(ThreadingHTTPServer):
    def server_close(self):
        if getattr(self, "photos", None):
            self.photos.close()
        if hasattr(self, "assets"):
            self.assets.stop.set()
        super().server_close()


def make_server(port=PORT):
    srv = FishPointServer(("127.0.0.1", port), Handler)
    srv.photos = PhotoReader() if os.name == "nt" else None
    srv.assets = ImageCache()
    srv.assets.start()
    cafe.start()
    if updater.base_url():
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
