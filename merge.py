import json
import re
from datetime import datetime, timezone
from pathlib import Path

import farmtrof_parse
import gametime
from scraper import fill_missing_map

from paths import DATA

RF4 = DATA / "rf4map.json"
OUT = DATA / "spots.json"
FT_BASE = "https://rr4farmtrof.com"

COUNTRY_NAMES = {"ru": "Россия", "cn": "Китай", "de": "Германия", "pl": "Польша", "us": "США",
                 "fr": "Франция", "kr": "Южная Корея", "jp": "Япония"}
COUNTRY_FLAGS = {"ru": "🇷🇺", "cn": "🇨🇳", "de": "🇩🇪", "pl": "🇵🇱", "us": "🇺🇸", "fr": "🇫🇷", "kr": "🇰🇷", "jp": "🇯🇵"}

TEXT_FIELDS = {
    "Глубина": "depth", "Скорость": "speed", "Наживка": "bait", "Приманка": "bait",
    "Сборка приманок": "lureset", "Дип": "dip", "Клёв": "bite", "Клев": "bite",
    "Вид ловли": "method", "Оснастка": "rig", "Поводок": "leader", "Шок-лидер": "shockleader",
    "Лидкор": "leadcore", "Лид-кор": "leadcore", "Леска": "line", "Основная леска": "line",
    "Удилище": "rod", "Катушка": "reel", "Шнур": "line",
    "Крючок": "hook", "Время поимки": "catchtime", "Время в игре": "gametime",
    "Температура воды": "watertemp", "Температура воздуха": "temperature", "Квадрат": "square",
    "Основа": "gbase", "Добавки": "gadd", "Ароматизатор": "gflavor",
    "Проводка": "retrieve", "Сила заброса": "cast", "Снасть": "method",
}
CYR2LAT = str.maketrans("АВСЕНКМОРТХ", "ABCEHKMOPTX")


def norm(s):
    return re.sub(r"\s+", " ", str(s or "").lower().replace("ё", "е")).strip()


def sentence_case(s):
    s = str(s or "").strip()
    return s[:1].upper() + s[1:].lower() if s.isupper() else s


def wb_slug(name, waterbodies):
    n = norm(name)
    n = re.sub(r"^(река|озеро|оз\.|р\.)\s+", "", n)
    for w in waterbodies:
        wn = norm(w["name"])
        if wn == n or wn.startswith(n) or n.startswith(wn) or wn.split()[0] == n.split()[0]:
            if ("архипелаг" in wn) != ("архипелаг" in n):
                continue
            return w["slug"]
    return None


def text_fields(text):
    out, comment, in_comment = {}, [], False
    for line in (text or "").splitlines():
        if in_comment:
            comment.append(line)
            continue
        if line.strip().startswith("Комментарий игрока"):
            in_comment = True
            continue
        m = re.match(r"\s*([А-ЯЁа-яё\- ]{3,30}):\s*(.+)$", line)
        if m and m.group(1).strip() in TEXT_FIELDS:
            out.setdefault(TEXT_FIELDS[m.group(1).strip()], m.group(2).strip())
    return out, "\n".join(comment).strip()


def ft_post(r):
    text = r.get("cleaned_text") or r.get("post_text") or ""
    fields, comment = text_fields(text)
    if r.get("bait"):
        fields["bait"] = r["bait"]
    clip = re.sub(r"\s*(метр\w*|м)\.?$", "", (r.get("clip") or "").strip())
    if clip:
        fields["clip"] = clip
    values = {k: {"text": v, "number": None} for k, v in fields.items() if v}
    code = (r.get("country") or "").lower() or None
    disp = re.sub(r"^[^\w]+", "", r.get("display_country") or "", flags=re.U).strip()
    date = None
    if r.get("post_date"):
        try:
            date = datetime.strptime(r["post_date"], "%Y-%m-%d %H:%M:%S").replace(
                tzinfo=timezone.utc).timestamp() - 3 * 3600
            date = datetime.fromtimestamp(date, timezone.utc).isoformat().replace("+00:00", "Z")
        except ValueError:
            date = None
    pid = r.get("site_post_id")
    return {
        "id": f"ft-{pid if pid is not None else farmtrof_parse.identity(r)}",
        "date": date or (r.get("date") + "T12:00:00Z" if r.get("date") else None),
        "species": [sentence_case(f.get("name")) for f in r.get("fish_list") or [] if f.get("name")],
        "flags": [],
        "comment": comment,
        "extra": [],
        "values": values,
        "media": [FT_BASE + p if p.startswith("/") else p for p in r.get("photos") or []],
        "x": None, "y": None,
        "href": f"{FT_BASE}/pages/points.php?post_id={pid}" if pid is not None else None,
        "source": "farmtrof",
        "country": code or ("other" if disp else None),
        "countryName": COUNTRY_NAMES.get(code, disp or "Остальные страны"),
        "countryFlag": COUNTRY_FLAGS.get(code, "🌍"),
        "location": r.get("location") or "",
        "_wb": r.get("waterbody_name") or r.get("display_lake"),
    }


def location_key(loc):
    loc = (loc or "").strip()
    m = re.search(r"(\d{1,3})\s*[:;]\s*(\d{1,3})", loc)
    if m:
        return int(m.group(1)), int(m.group(2)), None
    m = re.fullmatch(r"([A-Za-zА-Яа-я])\s*-?\s*(\d{1,2})", loc)
    if m:
        return None, None, m.group(1).upper().translate(CYR2LAT) + m.group(2)
    return None, None, None


def most_common(posts, field):
    cnt = {}
    for p in posts:
        v = (p["values"].get(field) or {}).get("text")
        if v:
            cnt[v] = cnt.get(v, 0) + 1
    return max(cnt, key=cnt.get) if cnt else None


def carry_farmtrof(spots, wbs, prev=None):
    if prev is None:
        prev = previous()
    if not prev:
        return 0
    for w in prev.get("waterbodies", []):
        wbs.setdefault(w["slug"], w)
    have = {p["id"] for s in spots.values() for p in s["posts"]}
    carried = 0
    for old in prev.get("spots", []):
        for p in old.get("posts", []):
            if p.get("source") != "farmtrof" or p["id"] in have:
                continue
            spot = spots.get(old["id"])
            if not spot:
                spot = spots[old["id"]] = {**old, "posts": []}
            spot["posts"].append(p)
            have.add(p["id"])
            carried += 1
    return carried


def previous():
    try:
        return json.loads(OUT.read_text(encoding="utf-8"))
    except Exception:
        return None


def rf4_from_previous(prev):
    spots = []
    for s in prev.get("spots", []):
        posts = [p for p in s.get("posts", []) if p.get("source", "rf4map") != "farmtrof"]
        if posts:
            spots.append({**s, "posts": posts})
    return {"generatedAt": prev.get("rf4mapAt"), "waterbodies": prev.get("waterbodies", []), "spots": spots}


def attach_rods(spot_list):
    """Удочка со скриншота снасти (rodocr.py → rods.json) в посты обоих источников.

    Одна модель, прочитанная с разными ошибками, сводится к самому частому написанию."""
    import difflib
    import rodocr
    prev = {}   # у игроков нет rods.json: удочки берём из прошлой (скачанной) базы
    try:
        for s in json.loads(OUT.read_text(encoding="utf-8")).get("spots", []):
            for p in s.get("posts", []):
                if p.get("rod"):
                    prev[p["id"]] = p["rod"]
    except Exception:
        pass
    found = {}
    try:
        found = {k: v["rod"] for k, v in json.loads(rodocr.RODS.read_text(encoding="utf-8")).get("posts", {}).items()
                 if v.get("rod")}
    except Exception:
        pass
    if not found:
        n = 0
        for s in spot_list:
            for p in s["posts"]:
                if p["id"] in prev:
                    p["rod"] = prev[p["id"]]
                    n += 1
        return n
    canon = {}
    for field in ("name", "reel"):
        counts = {}
        for rod in found.values():
            if rod.get(field):
                k = rodocr.name_key(rod[field])
                counts.setdefault(k, {}).setdefault(rod[field], 0)
                counts[k][rod[field]] += 1
        keys = sorted(counts, key=lambda k: -sum(counts[k].values()))
        head = {}
        for k in keys:   # редкое написание с одной-двумя ошибками распознавания — к частому
            near = difflib.get_close_matches(k, list(head), n=1, cutoff=0.94)
            head[near[0] if near else k] = head.get(near[0] if near else k, []) + [k]
        for main, group in head.items():
            total = {}
            for k in group:
                for name, n in counts[k].items():
                    total[name] = total.get(name, 0) + n
            best = max(total, key=total.get)
            for k in group:
                canon[(field, k)] = best
    n = 0
    for s in spot_list:
        for p in s["posts"]:
            p.pop("rod", None)
            rod = found.get(p["id"])
            if not rod:
                if p["id"] in prev:
                    p["rod"] = prev[p["id"]]
                    n += 1
                continue
            if p.get("source") == "rf4map":
                # Точная модель из каталога, не объединяем похожие артикулы.
                p["rod"] = rod
                n += 1
                continue
            out = {"name": canon.get(("name", rodocr.name_key(rod["name"])), rod["name"])}
            for k in ("type", "test", "line", "leadcore", "leader", "hook"):
                if rod.get(k):
                    out[k] = rod[k]
            if rod.get("reel"):
                out["reel"] = canon.get(("reel", rodocr.name_key(rod["reel"])), rod["reel"])
            p["rod"] = out
            n += 1
    return n


def build(remote=None):
    base = json.loads(RF4.read_text(encoding="utf-8")) if RF4.exists() else None
    prev = previous()
    if prev and (base is None or (prev.get("rf4mapAt") or "") > (base.get("generatedAt") or "")):
        base = rf4_from_previous(prev)
    if remote and (base is None or (remote.get("rf4mapAt") or "") > (base.get("generatedAt") or "")):
        base = rf4_from_previous(remote)
    base = base or {"waterbodies": [], "spots": []}
    waterbodies = base["waterbodies"]
    wbs = {w["slug"]: w for w in waterbodies}
    spots = {s["id"]: s for s in base["spots"]}
    for s in spots.values():
        for p in s["posts"]:
            p.setdefault("source", "rf4map")
            p.setdefault("country", None)

    added = skipped = 0
    for r in farmtrof_parse.raw_posts().values():
        p = ft_post(r)
        wb_name = p.pop("_wb")
        slug = wb_slug(wb_name, waterbodies)
        if not slug:
            slug = re.sub(r"[^a-z0-9]+", "_", norm(wb_name).translate(str.maketrans(
                "абвгдежзийклмнопрстуфхцчшщъыьэюя", "abvgdezziiklmnoprstufhccss_y_eua"))).strip("_") or "other"
            wbs.setdefault(slug, {"slug": slug, "name": wb_name, "level": None})
        x, y, square = location_key(p["location"])
        if x is not None:
            key, label, coord = f"{x}-{y}", f"{x}:{y}", f"{x}:{y}"
        elif square:
            key, label, coord = f"areas/{square}", square, None
            p["values"].setdefault("square", {"text": square, "number": None})
        else:
            key, label, coord = "areas/unlocated", "unlocated", None
        sid = f"{slug}:{key}"
        spot = spots.get(sid)
        if not spot:
            spot = spots[sid] = {
                "id": sid, "waterbody": slug, "waterbodyName": wbs[slug]["name"], "label": label,
                "coord": coord, "x": x, "y": y, "isArea": x is None,
                "url": None, "square": None, "clip": None, "depth": None, "map": None, "posts": [],
            }
        if any(q["id"] == p["id"] for q in spot["posts"]):
            skipped += 1
            continue
        spot["posts"].append(p)
        added += 1

    carried = carry_farmtrof(spots, wbs, prev)
    if remote:
        carried += carry_farmtrof(spots, wbs, remote)

    spot_list = list(spots.values())
    for s in spot_list:
        for p in s["posts"]:
            hrs, src = gametime.hours(p.get("values"), p.get("comment"))
            p.pop("hours", None)
            p.pop("hoursFrom", None)
            if hrs:
                p["hours"], p["hoursFrom"] = hrs, src
        s["posts"].sort(key=lambda q: q.get("date") or "", reverse=True)
        s["square"] = s.get("square") or most_common(s["posts"], "square")
        s["clip"] = most_common(s["posts"], "clip")
        s["depth"] = most_common(s["posts"], "depth")
        s["level"] = wbs.get(s["waterbody"], {}).get("level")
        s["sources"] = sorted({q.get("source", "rf4map") for q in s["posts"]})
        if not s.get("url") and s["posts"] and s["posts"][0].get("href"):
            s["url"] = s["posts"][0]["href"]
    fill_missing_map(spot_list, wbs)
    rods = attach_rods(spot_list)

    data = {
        "sources": ["https://rf4-map.ru/spots", FT_BASE + "/pages/points.php"],
        "generatedAt": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "rf4mapAt": base.get("generatedAt"),
        "waterbodies": sorted(wbs.values(), key=lambda w: (w.get("level") or 0, w["name"])),
        "spots": spot_list,
    }
    tmp = OUT.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    tmp.replace(OUT)
    return {"spots": len(spot_list), "farmtrofPosts": added + carried,
            "posts": sum(len(s["posts"]) for s in spot_list), "rods": rods}


if __name__ == "__main__":
    print(build())
