"""Чтение уже запрошенных галереей фото. Нет обхода постов или входа на сайты."""

import contextlib
import http.client
import json
import queue
import sqlite3
import tempfile
import threading
from pathlib import Path

import updater
from paths import DATA
from photo_cache import PhotoCache
from rig_photo import FT_IMAGE, RF_IMAGE, MAX_BYTES
from rodocr import Ocr

FARM_STORAGE = "s3.ru1.storage.beget.cloud"
FARM_BUCKET = "/3a1ef72e9665-farmtrof-photos"


def photo_index(db):
    """Только публичные изображения двух источников из загруженной базы."""
    photos = {}
    for spot in db["spots"]:
        for post in spot["posts"]:
            farm = post.get("source") == "farmtrof"
            if not farm and post.get("source") != "rf4map":
                continue
            for path in post.get("media") or []:
                match = (FT_IMAGE if farm else RF_IMAGE).fullmatch(path) if isinstance(path, str) else None
                if match:
                    if farm:
                        photos[match[1]] = ("rr4farmtrof.com", path.removeprefix("https://rr4farmtrof.com"))
                    else:
                        photos[match[1]] = ("rf4-map.ru", path)
    return photos


def download(host, path, context):
    # Только публичные запросы. ФармТроф перенаправляет на тот же файл в своём хранилище.
    client = http.client.HTTPSConnection(host, timeout=10, context=context)
    try:
        client.request("GET", path, headers={"User-Agent": "FishPoint"})
        with client.getresponse() as response:
            if host == "rr4farmtrof.com" and response.status == 302:
                if response.headers.get("Location") == "https://" + FARM_STORAGE + FARM_BUCKET + path:
                    return download(FARM_STORAGE, FARM_BUCKET + path, context)
                return None
            if response.status in (401, 403, 429):
                raise PermissionError
            kind = response.headers.get_content_type()
            if response.status != 200 or kind not in ("image/jpeg", "image/png", "image/webp"):
                return None
            raw = response.read(MAX_BYTES + 1)
            if raw and len(raw) <= MAX_BYTES:
                return kind, raw
    finally:
        client.close()


class PhotoReader:
    def __init__(self, directory=DATA):
        self.file = directory / "photo-rigs.sqlite"
        self.cache = {}
        self.index = {}
        self.stop = threading.Event()
        self.lock = threading.Lock()
        self.sources = {host: PhotoCache(directory / "photo-cache" / (host + ".sqlite"))
                        for host in ("rr4farmtrof.com", "rf4-map.ru")}
        self.context = None
        self.jobs = queue.Queue(maxsize=12)
        self.pending = set()
        self.worker = None
        self.disabled = False
        if self.file.exists():
            try:
                with contextlib.closing(sqlite3.connect(self.file)) as conn:
                    self.cache = {key: json.loads(data) for key, data in
                                  conn.execute("SELECT digest, kit FROM rigs")}
            except (sqlite3.Error, ValueError):
                pass

    def snapshot(self):
        with self.lock:
            return {"rigs": {k: v for k, v in self.cache.items() if v},
                    "pending": list(self.pending), "unavailable": self.disabled}

    def get(self, digest):
        target = self.index.get(digest)
        if not target:
            return None
        host, path = target

        def fetch():
            if not self.context:
                self.context = updater._ssl_context()
            return download(host, path, self.context)

        image = self.sources[host].get(digest, fetch, self.stop)
        if image:
            self.submit(digest, image[1])
        return image

    def submit(self, key, raw):
        with self.lock:
            if (self.stop.is_set() or self.disabled or key in self.cache or
                    key in self.pending or self.jobs.full()):
                return
            self.pending.add(key)
            self.jobs.put_nowait((key, raw))
            if not self.worker:
                self.worker = threading.Thread(target=self._work, daemon=True, name="photo-ocr")
                self.worker.start()

    def _save(self, key, kit):
        # В отдельном кэше только снасти и отметки о просмотренных фото.
        # Два окна приложения могут независимо добавлять результаты.
        with self.lock:
            self.cache[key] = kit
        with contextlib.closing(sqlite3.connect(self.file, timeout=2)) as conn:
            conn.execute("CREATE TABLE IF NOT EXISTS rigs (digest TEXT PRIMARY KEY, kit TEXT)")
            conn.execute("INSERT OR REPLACE INTO rigs VALUES (?, ?)", (key, json.dumps(kit, ensure_ascii=False)))
            conn.commit()

    def _work(self):
        engine = None
        try:
            while not self.stop.is_set():
                try:
                    task = self.jobs.get(timeout=4)
                    if task is None:
                        break
                    key, raw = task
                    del task
                except queue.Empty:
                    if engine:
                        engine.close()
                        engine = None
                    continue
                try:
                    if not engine:
                        engine = Ocr()
                    # Уникальная папка на время декодирования одного кадра Windows.
                    with tempfile.TemporaryDirectory(prefix="fp-photo-") as work:
                        filename = Path(work) / "photo.jpg"
                        filename.write_bytes(raw)
                        del raw
                        timer = threading.Timer(15, engine.p.kill)
                        timer.start()
                        try:
                            _, kit = engine.scan(filename)
                        finally:
                            timer.cancel()
                    self._save(key, kit)
                except (OSError, RuntimeError, ValueError, sqlite3.Error):
                    # Сетевые/системные ошибки не считаем отрицательным распознаванием.
                    if engine is None or engine.p.poll() is not None:
                        with self.lock:
                            self.disabled = True
                            self.pending.clear()
                        return
                finally:
                    with self.lock:
                        self.pending.discard(key)
        finally:
            if engine:
                engine.close()

    def close(self):
        self.stop.set()
        for source in self.sources.values():
            source.flush()
        if self.worker:
            with contextlib.suppress(queue.Full):
                self.jobs.put_nowait(None)
            self.worker.join(timeout=18)
