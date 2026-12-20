"""Локальные снимки из просмотренных постов. До трёх новых снимков одновременно во всех окнах."""

import contextlib
import hashlib
import http.client
import sqlite3
import threading
import time
import uuid

from rig_photo import MAX_BYTES

SOURCE_BUDGET = 128 * 1024 * 1024
MAX_DOWNLOADS = 3
_FALLBACK = threading.BoundedSemaphore(MAX_DOWNLOADS)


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
        self.lock = threading.RLock()
        self.next_request = 0
        self.misses = {}
        self.queue = path.with_name("transfers.sqlite")
        self.owner = uuid.uuid4().hex
        self.touch_lock = threading.Lock()
        self.touched = {}
        self.touch_timer = None
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            with contextlib.closing(sqlite3.connect(path)) as db:
                db.execute("""CREATE TABLE IF NOT EXISTS photos (
                    digest TEXT PRIMARY KEY, used REAL, kind TEXT, checksum BLOB, body BLOB)""")
                db.execute("CREATE TABLE IF NOT EXISTS cooldown (id INTEGER PRIMARY KEY, until REAL)")
                db.execute("CREATE TABLE IF NOT EXISTS misses (digest TEXT PRIMARY KEY, until REAL)")
            with contextlib.closing(sqlite3.connect(self.queue)) as db:
                db.execute("CREATE TABLE IF NOT EXISTS active (digest TEXT PRIMARY KEY, owner TEXT, expires REAL)")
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

    def close(self):
        self.flush()
        # При закрытии успеваем освободить места даже у фоновых потоков,
        # которые завершатся вместе с EXE до получения сетевого ответа.
        if self.path:
            with contextlib.suppress(sqlite3.Error), contextlib.closing(sqlite3.connect(self.queue, timeout=1)) as db:
                db.execute("DELETE FROM active WHERE owner=?", (self.owner,))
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

    @contextlib.contextmanager
    def _slot(self, key, stop):
        # Одна короткая транзакция на резервирование. Во время сетевой
        # загрузки даже у другого окна есть доступ к остальным фотографиям.
        if not self.path:
            with self.lock, _FALLBACK:
                yield not stop.is_set()
            return
        with contextlib.closing(sqlite3.connect(self.queue, timeout=3)) as queue:
            deadline = time.monotonic() + 30
            while not stop.is_set() and time.monotonic() < deadline:
                with queue:
                    queue.execute("BEGIN IMMEDIATE")
                    now = time.time()
                    active = {r[0] for r in queue.execute("SELECT digest FROM active WHERE expires>?", (now,))}
                    if key not in active and len(active) < MAX_DOWNLOADS:
                        # Снимаем зависшие записи даже после аварийного завершения окна.
                        expires = now + 90
                        queue.execute("DELETE FROM active WHERE expires<=?", (now,))
                        queue.execute("INSERT INTO active VALUES(?, ?, ?)", (key, self.owner, expires))
                        break
                stop.wait(0.025)
            else:
                yield False
                return
            try:
                yield True
            finally:
                with queue:
                    queue.execute("DELETE FROM active WHERE digest=? AND owner=? AND expires=?", (key, self.owner, expires))

    def _blocked(self, db, key, stop):
        if db:
            if db.execute("SELECT 1 FROM misses WHERE digest=? AND until>?", (key, time.time())).fetchone():
                return True
            row = db.execute("SELECT until FROM cooldown WHERE id=1").fetchone()
            if row:
                with self.lock:
                    self.next_request = max(self.next_request, time.monotonic() + row[0] - time.time())
        elif self.misses.get(key, 0) > time.monotonic():
            return True
        # При коротком сетевом сбое подождём, чтобы остальные карточки
        # не остались без фото. Часовое ограничение сразу останавливает очередь.
        delay = self.next_request - time.monotonic()
        return delay > 2.1 or (delay > 0 and (stop is None or stop.wait(delay)))

    def get(self, key, fetch, stop):
        image = None
        try:
            with contextlib.ExitStack() as stack:
                db = None
                if self.path:
                    db = stack.enter_context(contextlib.closing(sqlite3.connect(self.path, timeout=5)))
                    image = self._read(db, key)
                    if image or self._blocked(db, key, stop):
                        return image
                if not stack.enter_context(self._slot(key, stop)):
                    return None
                # Пока ждали, тот же снимок мог сохраниться в соседнем окне.
                if db:
                    image = self._read(db, key)
                if image or stop.is_set() or self._blocked(db, key, None):
                    return image
                pause = 0
                try:
                    image = fetch()
                except PermissionError:
                    pause = 3600
                except (OSError, http.client.HTTPException):
                    pause = 2
                if pause:
                    with self.lock:
                        self.next_request = max(self.next_request, time.monotonic() + pause)
                if not db:
                    if not image:
                        self.misses[key] = time.monotonic() + 60
                    return image
                # Блокировку от 401/403/429 не сокращает другой, уже начатый запрос.
                with db:
                    db.execute("BEGIN IMMEDIATE")
                    if pause:
                        db.execute("INSERT INTO cooldown VALUES (1, ?) ON CONFLICT(id) DO UPDATE "
                                   "SET until=max(until, excluded.until)", (time.time() + pause,))
                    if image:
                        self._write_touches(db)
                        self._store(db, key, *image)
                    else:
                        db.execute("DELETE FROM misses WHERE until<=?", (time.time(),))
                        db.execute("INSERT OR REPLACE INTO misses VALUES (?, ?)", (key, time.time() + 60))
        except sqlite3.Error:
            # При занятом диске или ошибке записи запрос не повторяем.
            pass
        return image
