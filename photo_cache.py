"""Локальные снимки из просмотренных постов. У каждого сайта своя очередь."""

import contextlib
import hashlib
import http.client
import sqlite3
import threading
import time

from rig_photo import MAX_BYTES

SOURCE_BUDGET = 128 * 1024 * 1024
REQUEST_GAP = 0.35


def valid(kind, body):
    if not isinstance(body, bytes) or not 0 < len(body) <= MAX_BYTES:
        return False
    if kind == "image/jpeg":
        return body.startswith(b"\xff\xd8\xff") and body.endswith(b"\xff\xd9")
    if kind == "image/png":
        return body.startswith(b"\x89PNG\r\n\x1a\n") and body.endswith(b"IEND\xaeB`\x82")
    return (kind == "image/webp" and body[:4] == b"RIFF" and body[8:12] == b"WEBP"
            and int.from_bytes(body[4:8], "little") + 8 == len(body))


class PhotoCache:
    def __init__(self, path):
        self.path = path
        self.network = threading.Lock()
        self.next_request = 0
        self.misses = {}
        self.touch_lock = threading.Lock()
        self.touched = {}
        self.touch_timer = None
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            with contextlib.closing(sqlite3.connect(path)) as db:
                db.execute("""CREATE TABLE IF NOT EXISTS photos (
                    digest TEXT PRIMARY KEY, used REAL, kind TEXT, checksum BLOB, body BLOB)""")
                db.execute("CREATE TABLE IF NOT EXISTS cooldown (id INTEGER PRIMARY KEY, until REAL)")
        except (OSError, sqlite3.Error):
            self.path = None

    def keys(self):
        if self.path:
            try:
                with contextlib.closing(sqlite3.connect(self.path, timeout=0.1)) as db:
                    return [row[0] for row in db.execute("SELECT digest FROM photos")]
            except sqlite3.Error:
                pass
        return []

    def _touch(self, key):
        # Не задерживаем выдачу каждого снимка записью и синхронизацией
        # SQLite. Соседние просмотры попадут в одну транзакцию.
        with self.touch_lock:
            if len(self.touched) >= 512 and key not in self.touched:
                # Если база долго занята другим окном, ограничиваем список.
                self.touched.pop(next(iter(self.touched)))
            self.touched[key] = time.time()
            if self.touch_timer is None:
                self.touch_timer = threading.Timer(0.5, self.flush)
                self.touch_timer.daemon = True
                self.touch_timer.start()

    def _write_touches(self, db):
        with self.touch_lock:
            if not self.touched:
                return
            updates, self.touched = self.touched, {}
        db.executemany("UPDATE photos SET used=max(used, ?) WHERE digest=?",
                       ((stamp, key) for key, stamp in updates.items()))

    def flush(self):
        with self.touch_lock:
            if self.touch_timer:
                self.touch_timer.cancel()
                self.touch_timer = None
            if not self.touched:
                return
        # Если база занята загрузкой, отметки запишутся перед вытеснением
        # старых кадров. При закрытии окна не ждём чужой сетевой запрос.
        with contextlib.suppress(sqlite3.Error):
            with contextlib.closing(sqlite3.connect(self.path, timeout=0.1)) as db:
                db.execute("BEGIN IMMEDIATE")
                self._write_touches(db)
                db.commit()

    def _read(self, db, key):
        row = db.execute("SELECT kind, checksum, body, used FROM photos WHERE digest=? AND length(body)<=?",
                         (key, MAX_BYTES)).fetchone()
        if row:
            kind, checksum, body, used = row
            if valid(kind, body) and hashlib.sha256(body).digest() == checksum:
                if time.time() - used > 60:
                    self._touch(key)
                return kind, body

    @staticmethod
    def _store(db, key, kind, body):
        if not valid(kind, body):
            return
        db.execute("INSERT OR REPLACE INTO photos VALUES (?, ?, ?, ?, ?)",
                   (key, time.time(), kind, hashlib.sha256(body).digest(), body))
        total = db.execute("SELECT sum(length(body)) FROM photos").fetchone()[0]
        if total > SOURCE_BUDGET:
            for old, size in db.execute("SELECT digest, length(body) FROM photos ORDER BY used").fetchall():
                db.execute("DELETE FROM photos WHERE digest=?", (old,))
                total -= size
                if total <= SOURCE_BUDGET * 0.9:
                    break

    def get(self, key, fetch, stop):
        # Попадания не занимают сетевую очередь. При промахе резервируем
        # загрузку также для других окон FishPoint до завершения редиректа.
        image = None
        try:
            with contextlib.ExitStack() as stack:
                db = None
                if self.path:
                    db = stack.enter_context(contextlib.closing(sqlite3.connect(self.path, timeout=25)))
                    image = self._read(db, key)
                    if image:
                        return image
                stack.enter_context(self.network)
                if db:
                    db.execute("BEGIN IMMEDIATE")
                    image = self._read(db, key)
                    if image:
                        return image
                    row = db.execute("SELECT until FROM cooldown WHERE id=1").fetchone()
                    if row:
                        self.next_request = max(self.next_request, time.perf_counter() + (row[0] - time.time()))
                delay = self.next_request - time.perf_counter()
                if delay > 1 or self.misses.get(key, 0) > time.perf_counter():
                    return None
                while delay > 0 and not stop.wait(delay):
                    delay = self.next_request - time.perf_counter()
                if stop.is_set():
                    return None
                try:
                    image = fetch()
                    pause = REQUEST_GAP
                except PermissionError:
                    pause = 3600
                except (OSError, http.client.HTTPException):
                    pause = 2
                self.next_request = time.perf_counter() + pause
                if not image:
                    self.misses[key] = time.perf_counter() + 60
                if db:
                    # Округление системных часов Windows не должно сокращать паузу в другом окне.
                    until = time.time() + pause + time.get_clock_info("time").resolution
                    db.execute("INSERT OR REPLACE INTO cooldown VALUES (1, ?)", (until,))
                    if image:
                        self._write_touches(db)
                        self._store(db, key, *image)
                    db.commit()
        except sqlite3.Error:
            # Не повторяем запрос при занятом диске или ошибке записи.
            pass
        return image
