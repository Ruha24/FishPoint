"""Локальный снимок карточек из окна кафе ФармТрофа."""
import json
import threading
import time

import updater
from paths import DATA

FILE = DATA / "cafe.json"
SHARED = DATA / "cafe-shared.json"
_next_check = 0
_lock = threading.Lock()
status = {"running": False, "error": None}


def _read(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {"at": 0, "groups": []}


def _download():
    try:
        raw = updater._get(updater.base_url() + "cafe.json", timeout=20)
        db = json.loads(raw)
        if not db["groups"] or db["at"] <= _read(SHARED)["at"]:
            return
        for g in db["groups"]:
            if not isinstance(g["name"], str) or g["at"] != db["at"]:
                return
            for o in g["orders"]:
                if not isinstance(o["expires"], int) or not all(
                        isinstance(o[k], str) for k in ("fish", "details", "price")):
                    return
        SHARED.parent.mkdir(parents=True, exist_ok=True)
        tmp = SHARED.with_suffix(".tmp")
        tmp.write_bytes(raw)
        tmp.replace(SHARED)
    except (OSError, ValueError, KeyError, TypeError):
        return


def current():
    global _next_check
    with _lock:
        if time.monotonic() >= _next_check and updater.base_url():
            _next_check = time.monotonic() + 300
            threading.Thread(target=_download, daemon=True).start()
    shared = _read(SHARED)
    if not updater.is_collector():
        return {"groups": shared["groups"], "sharedAt": shared["at"]}
    local = snapshot()
    groups = {g["name"]: g for g in shared["groups"]}
    for group in local["groups"]:
        if group["at"] > shared["at"]:
            groups[group["name"]] = group
    return {**local, "groups": list(groups.values()), "sharedAt": shared["at"]}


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
