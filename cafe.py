"""Общие заказы кафе и локальные данные сборщика."""
import json
import math
import threading
import time
from email.utils import parsedate_to_datetime
from http.client import HTTPException

import updater
from paths import DATA

FILE = DATA / "cafe.json"
SHARED = DATA / "cafe-shared.json"
# Расписание .github/workflows/cafe.yml и независимая проверка публикации.
SCHEDULE_INTERVAL = 60 * 60
FIRST_MINUTE = 2 * 60
POLL_INTERVAL = 15
_schedule = (0, 0, None)
status = {"running": False, "error": None}


def _read(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {"at": 0, "groups": []}


def _header_time(headers, name, fallback):
    try:
        return parsedate_to_datetime(headers.get(name)).timestamp()
    except (TypeError, ValueError, OverflowError, OSError):
        return fallback


def _download(etag=None):
    try:
        start = time.time()
        # У релиза постоянный адрес, но перенаправление ведёт на конкретную версию файла.
        url = updater.base_url() + "cafe.json?check=" + str(int(start // POLL_INTERVAL))
        raw, headers = updater._get_with_headers(url, timeout=10, etag=etag if SHARED.exists() else None)
        midpoint = (start + time.time()) / 2
        # HTTP Date имеет секундную точность. Сверяем время с сервером релиза.
        offset = _header_time(headers, "Date", midpoint - 0.5) + 0.5 - midpoint
        if raw is None:  # HTTP 304
            return offset, etag
        db = json.loads(raw)
        if not db["groups"] or not isinstance(db["at"], int):
            raise ValueError("Invalid cafe snapshot")
        for g in db["groups"]:
            if not isinstance(g["name"], str) or g["at"] != db["at"]:
                raise ValueError("Invalid cafe group")
            for o in g["orders"]:
                if not isinstance(o["expires"], int) or not all(
                        isinstance(o[k], str) for k in ("fish", "details", "price")):
                    raise ValueError("Invalid cafe order")
        cached = _read(SHARED)["at"]
        if db["at"] > cached:
            SHARED.parent.mkdir(parents=True, exist_ok=True)
            tmp = SHARED.with_suffix(".tmp")
            tmp.write_bytes(raw)
            tmp.replace(SHARED)
        return offset, headers.get("ETag") if db["at"] >= cached else None
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, HTTPException):
        return None


def _next_run(now):
    # Время запуска по UTC. Задержка публикации не меняет расписание.
    return now - (now - FIRST_MINUTE) % SCHEDULE_INTERVAL + SCHEDULE_INTERVAL


def _refresh_loop():
    global _schedule
    etag = None
    offset = 0
    while True:
        deadline = time.monotonic() + POLL_INTERVAL
        result = _download(etag)
        if result is None:
            error = "Не удалось обновить заказы кафе."
        else:
            measured, etag = result
            # Не дёргаем таймер из-за округления HTTP Date до целой секунды.
            if abs(measured - offset) >= 1:
                offset = measured
            error = None
        _schedule = (deadline, offset, error)
        time.sleep(max(0, deadline - time.monotonic()))


def start():
    if updater.base_url():
        threading.Thread(target=_refresh_loop, name="cafe-refresh", daemon=True).start()


def current():
    # Пока идёт загрузка, клиент может сразу показать сохранённые заказы.
    check, offset, error = _schedule
    now = time.time()
    remote = bool(updater.base_url())
    shared = _read(SHARED)
    # Старые публикации содержат только отметку завершения сбора.
    # Не переносим ожидание на следующий час, если публикация опоздала.
    start = shared.get("startedAt")
    if type(start) is not int or not 0 < start <= shared["at"]:
        start = None
    anchor = start or shared["at"]
    scheduled = (anchor / 1000 + SCHEDULE_INTERVAL if anchor else _next_run(now + offset)) - offset
    remaining = check - time.monotonic()
    poll = math.ceil(max(1, remaining))
    if scheduled > now:
        poll = min(poll, math.ceil(scheduled - now))
    info = {"sharedAt": shared["at"], "refreshIn": poll if remote else SCHEDULE_INTERVAL,
            "refreshAt": round(scheduled * 1000) if remote else None,
            "startedAt": start, "nextEstimate": not bool(start),
            "syncError": error}
    if not updater.is_collector():
        return {"groups": shared["groups"], **info}
    local = snapshot()
    groups = {g["name"]: g for g in shared["groups"]}
    for group in local["groups"]:
        if group["at"] > shared["at"]:
            groups[group["name"]] = group
    return {**local, "groups": list(groups.values()), **info}


def snapshot():
    db = _read(FILE)
    now = time.time() * 1000
    for group in db["groups"]:
        group["orders"] = [o for o in group["orders"] if o["expires"] > now]
    return {**db, **status}


def capture(body):
    """Сохраняем только данные заказов, включая пустой список водоёма."""
    try:
        data = json.loads(body)
        if not isinstance(data, dict) or data.get("success") is not True or not isinstance(data.get("orders"), list):
            return
        name = data["waterbody"]
        ts = int(data["ts"])
        if not isinstance(name, str) or not name or ts <= 0:
            return
        orders = []
        for row in data["orders"]:
            count = row.get("count_raw", "")
            if isinstance(count, int):
                count = f"{count} шт."
            details = " · ".join(str(x) for x in (count, row.get("mass_raw")) if x)
            orders.append({"fish": str(row["fish"]), "details": details, "price": str(row["cost_raw"]),
                           "expires": ts * 1000 + int(row["time_sec"]) * 2500})
        others = [g for g in snapshot()["groups"] if g["name"] != name]
        now = int(time.time() * 1000)
        store(others + [{"name": name, "orders": orders, "at": now}], now)
        status["error"] = None
    except (OSError, ValueError, TypeError, KeyError, AttributeError):
        status["error"] = "Не удалось прочитать данные кафе."


def store(groups, now):
    FILE.parent.mkdir(parents=True, exist_ok=True)
    tmp = FILE.with_suffix(".tmp")
    tmp.write_text(json.dumps({"at": now, "groups": groups}, ensure_ascii=False), encoding="utf-8")
    tmp.replace(FILE)


def finish(result):
    try:
        if not result or result.get("error") or not result.get("groups"):
            status["error"] = (result or {}).get("error") or "Сбор прерван. Проверьте окно кафе."
            return
        missed = set(result["missed"])
        groups = result["groups"]
        now = int(time.time() * 1000)
        for g in groups:
            g["at"] = now
        if missed:
            groups.extend(g for g in snapshot()["groups"] if g["name"] in missed)
            status["error"] = "Не обновились водоёмы — " + ", ".join(sorted(missed))
        store(groups, now)
    except (OSError, TypeError, KeyError, ValueError):
        status["error"] = "Не удалось сохранить заказы кафе."
    finally:
        status["running"] = False
