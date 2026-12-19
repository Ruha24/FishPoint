"""Локальные карты и просмотренные значки. Общий кэш сохраняется при смене порта."""

import hashlib
import json
import os
import re
import tempfile
import threading
import time
import urllib.error
import urllib.request
from http.client import HTTPException

import updater
from paths import APP, DATA


# Имена RF4Map отличаются от идентификаторов водоёмов. Скачиваем карты
# и при первом запуске, пока ещё загружается база точек.
MAPS = tuple(f"maps/map-{name}.webp" for name in (
    "vyunok", "komarinoe", "losinoe", "belaya", "ostrog", "kuori",
    "medvezhye", "volhov", "donets", "sura", "ladoga", "yantarnoe",
    "archipelag", "akhtuba", "mednoe", "tunguska", "yama", "norwegian-sea",
))
MAP_LIMIT = 8 * 1024 * 1024
ICON_LIMIT = 1024 * 1024
ICON_BUDGET = 96 * 1024 * 1024
MAP_TTL = 30 * 86400


def catalog(web):
    """Адреса берём только из встроенных справочников, никогда из URL запроса."""
    assets = {key: "https://rf4-map.ru/" + key for key in MAPS}

    def read(name):
        try:
            return json.loads((web / name).read_bytes())
        except (OSError, ValueError):
            return {}

    for file in read("cafe-fish.json").values():
        # В каталоге есть сокращения внутри имени, например recovered_c.carp_m.png.
        if re.fullmatch(r"[a-z0-9_-]+(?:\.[a-z0-9_-]+)*\.png", file):
            assets["fish/" + file] = "https://rr4farmtrof.com/cafe_img/static/fish_render/" + file
    hashes = {item[2] for series in read("shop.json").get("series", []) for item in series[3]}
    hashes.update(v[1] for items in read("ingredients.json").values() for v in items.values())
    for digest in hashes:
        if digest and re.fullmatch(r"[a-f0-9]{64}", digest):
            file = digest + ".webp"
            assets["gear/" + file] = f"https://rf4-map.ru/media/gear/images/{digest[:2]}/{file}"
    return assets


def valid(key, raw):
    if key.startswith("fish/"):
        return (raw.startswith(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
                and raw.endswith(b"\0\0\0\0IEND\xaeB`\x82"))
    if not (raw[:4] == b"RIFF" and raw[8:16] in (b"WEBPVP8X", b"WEBPVP8 ", b"WEBPVP8L")
            and int.from_bytes(raw[4:8], "little") == len(raw) - 8):
        return False
    return not key.startswith("gear/") or key == "gear/" + hashlib.sha256(raw).hexdigest() + ".webp"


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


class ImageCache:
    def __init__(self, directory=DATA / "image-cache", web=APP / "web"):
        self.root = directory
        self.assets = catalog(web)
        self.lock = threading.Lock()
        self.files = {}
        self.pending = {}
        self.pause = {}
        self.seats = {"rf4": threading.BoundedSemaphore(2), "fish": threading.BoundedSemaphore(1)}
        self.next_fish = 0
        self.stop = threading.Event()
        self.opener = None
        self._scan()

    def _scan(self):
        files = {}
        for kind in ("maps", "fish", "gear"):
            try:
                with os.scandir(self.root / kind) as entries:
                    for entry in entries:
                        key = kind + "/" + entry.name
                        if key not in self.assets:
                            continue
                        try:
                            if entry.is_file(follow_symlinks=False):
                                stat = entry.stat()
                                files[key] = (stat.st_mtime, stat.st_size)
                        except OSError:
                            continue
            except OSError:
                continue
        self.files = files

    def info(self):
        with self.lock:
            # У нескольких окон FishPoint общий каталог, но разные процессы.
            self._scan()
            result = {"totalMaps": len(MAPS), "bytes": 0, "maps": 0, "gear": 0, "fish": 0}
            for key, (_, size) in self.files.items():
                result[key.split("/")[0]] += 1
                result["bytes"] += size
            return result

    def start(self):
        threading.Thread(target=self._warm_maps, daemon=True, name="map-cache").start()

    def _warm_maps(self):
        # Один фоновый поток. При отсутствии сети не перебираем адреса заново
        # на каждый сбой. Обновление карты никогда не затирает рабочую копию.
        while not self.stop.is_set():
            retry = False
            for key in MAPS:
                if self.stop.wait(0.35):
                    return
                with self.lock:
                    stamp = self.files.get(key, (0, 0))[0]
                if stamp < time.time() - MAP_TTL or not self._read(key):
                    if not self.get(key, refresh=True):
                        retry = True
            if not retry or self.stop.wait(300):
                return

    def _read(self, key):
        path = self.root / key
        limit = MAP_LIMIT if key.startswith("maps/") else ICON_LIMIT
        previous = self.files.get(key)
        try:
            with path.open("rb") as f:
                raw = f.read(limit + 1)
            if len(raw) <= limit and valid(key, raw):
                return raw
        except OSError:
            pass
        with self.lock:
            if self.files.get(key) == previous:
                self.files.pop(key, None)
        return None

    def _save(self, key, raw):
        path = self.root / key
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = tempfile.NamedTemporaryFile(dir=path.parent, delete=False)
        try:
            with tmp:
                tmp.write(raw)
            with self.lock:
                os.replace(tmp.name, path)
                self.files[key] = (time.time(), len(raw))
                if not key.startswith("maps/"):
                    self._trim_icons()
        finally:
            if os.path.exists(tmp.name):
                os.unlink(tmp.name)

    def _trim_icons(self):
        icons = {k: v for k, v in self.files.items() if not k.startswith("maps/")}
        total = sum(v[1] for v in icons.values())
        if total <= ICON_BUDGET:
            return
        for key in sorted(icons, key=icons.get):
            try:
                (self.root / key).unlink(missing_ok=True)
            except OSError:
                continue
            total -= self.files.pop(key)[1]
            if total <= ICON_BUDGET * 0.9:
                break

    def _download(self, key):
        if self.opener is None:
            tls = urllib.request.HTTPSHandler(context=updater._ssl_context())
            self.opener = urllib.request.build_opener(NoRedirect, tls)
        mime = "image/png" if key.startswith("fish/") else "image/webp"
        request = urllib.request.Request(self.assets[key], headers={"User-Agent": "FishPoint", "Accept": mime})
        limit = MAP_LIMIT if key.startswith("maps/") else ICON_LIMIT
        with self.opener.open(request, timeout=7) as response:
            if response.status != 200 or response.headers.get_content_type() != mime:
                raise ValueError("Неверный формат изображения")
            if int(response.headers.get("Content-Length", 0)) > limit:
                raise ValueError("Слишком большой файл")
            raw = response.read(limit + 1)
            if len(raw) > limit or not valid(key, raw):
                raise ValueError("Неполное или повреждённое изображение")
            return raw

    def get(self, key, refresh=False):
        if key not in self.assets:
            return None
        if not refresh:
            raw = self._read(key)
            if raw:
                return raw
        host = "fish" if key.startswith("fish/") else "rf4"
        with self.lock:
            if max(self.pause.get(host, 0), self.pause.get(key, 0)) > time.monotonic():
                return None
            pending = self.pending.get(key)
            if not pending:
                self.pending[key] = threading.Event()
        if pending:
            return self._read(key) if pending.wait(10) else None
        try:
            with self.seats[host]:
                # Соседний запрос мог завершиться в промежутке между
                # первой проверкой файла и резервированием загрузки.
                if not refresh and key in self.files:
                    raw = self._read(key)
                    if raw:
                        return raw
                if self.stop.is_set() or self.pause.get(host, 0) > time.monotonic():
                    return None
                if host == "fish":
                    # Один статический PNG за раз, без входа, cookies и предзагрузки.
                    if self.stop.wait(max(0, self.next_fish - time.monotonic())):
                        return None
                    self.next_fish = time.monotonic() + 0.5
                try:
                    raw = self._download(key)
                except urllib.error.HTTPError as error:
                    error.close()
                    if error.code in (403, 429):
                        self.pause[host] = time.monotonic() + 3600
                    elif error.code >= 500:
                        self.pause[host] = time.monotonic() + 60
                    else:
                        self.pause[key] = time.monotonic() + 600
                    return None
                except (OSError, HTTPException, ValueError):
                    self.pause[host] = time.monotonic() + 60
                    return None
                try:
                    self._save(key, raw)
                except OSError:
                    # Отдаём картинку и при недоступности каталога кэша.
                    self.pause[key] = time.monotonic() + 60
                return raw
        finally:
            with self.lock:
                self.pending.pop(key).set()
