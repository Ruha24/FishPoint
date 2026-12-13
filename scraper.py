import argparse
import html as htmllib
import json
import re
import sys
import time
import threading
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
from pathlib import Path

BASE = "https://rf4-map.ru"
UA = "Mozilla/5.0 (FishPoint personal viewer)"
from paths import DATA

OUT = DATA / "rf4map.json"

_lock = threading.Lock()
_last = [0.0]
MIN_INTERVAL = 0.35


def fetch(path, retries=3):
    url = path if path.startswith("http") else BASE + path
    for attempt in range(retries):
        with _lock:
            wait = _last[0] + MIN_INTERVAL - time.time()
            if wait > 0:
                time.sleep(wait)
            _last[0] = time.time()
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA, "Accept-Language": "ru"})
            with urllib.request.urlopen(req, timeout=40) as r:
                return r.read().decode("utf-8", "replace")
        except Exception as e:
            if attempt == retries - 1:
                print(f"  ! {url}: {e}", file=sys.stderr)
                return None
            time.sleep(2 * (attempt + 1))


def rsc_payload(page_html):
    chunks = re.findall(r'self\.__next_f\.push\(\[1,"(.*?)"\]\)</script>', page_html, re.S)
    out = []
    for c in chunks:
        try:
            out.append(json.loads('"' + c + '"'))
        except json.JSONDecodeError:
            pass
    return "".join(out)


def parse_waterbodies(page_html):
    wbs = {}
    for slug, inner in re.findall(r'href="/waterbodies/([a-z_]+)"[^>]*>(.*?)</a>', page_html, re.S):
        text = re.sub(r"<[^>]+>", "\n", inner)
        parts = [htmllib.unescape(p).strip() for p in text.split("\n") if p.strip()]
        if not parts:
            continue
        name = parts[0]
        level = None
        for p in parts[1:]:
            m = re.match(r"(\d+)\s*ур", p)
            if m:
                level = int(m.group(1))
        if slug not in wbs or (level and not wbs[slug].get("level")):
            wbs[slug] = {"slug": slug, "name": name, "level": level}
    return wbs


SPOT_HREF = re.compile(r'href="(/waterbodies/([a-z_]+)/((?:areas/)?[A-Za-z0-9_-]+))(?:\?[^"]*)?"')


def list_spot_paths(limit=None):
    paths, wbs = [], {}
    page = 1
    while True:
        h = fetch(f"/spots?period=all&page={page}")
        if not h:
            break
        if page == 1:
            wbs = parse_waterbodies(h)
        found = [m.group(1) for m in SPOT_HREF.finditer(h)]
        new = [p for p in dict.fromkeys(found) if p not in paths]
        if not new:
            break
        paths.extend(new)
        print(f"  страница {page}: +{len(new)} (всего {len(paths)})")
        if limit and len(paths) >= limit:
            return paths[:limit], wbs
        page += 1
    return paths, wbs


def extract_posts(rsc):
    i = rsc.find('"posts":[')
    if i < 0:
        return []
    try:
        posts, _ = json.JSONDecoder().raw_decode(rsc, i + len('"posts":'))
        return posts
    except json.JSONDecodeError:
        return []


MAP_CROP = re.compile(
    r'"height":(\d+),"src":"(/maps/map-[a-z0-9_-]+\.webp)","style":\{"height":"([\d.]+)cqh",'
    r'"left":"calc\(50% - ([\d.-]+)cqh\)","top":"calc\(50% - ([\d.-]+)cqh\)","width":"([\d.]+)cqh"\},'
    r'"unoptimized":true,"width":(\d+)'
)


def extract_map(rsc):
    m = MAP_CROP.search(rsc)
    if not m:
        return None
    ih, src, H, L, T, W, iw = m.groups()
    return {"img": src, "w": int(iw), "h": int(ih),
            "fx": round(float(L) / float(W), 5), "fy": round(float(T) / float(H), 5)}


def fill_missing_map(spots, wbs):
    by_wb = {}
    for s in spots:
        by_wb.setdefault(s["waterbody"], []).append(s)
    for slug, group in by_wb.items():
        known = [s for s in group if s.get("map") and s["x"] is not None]
        any_map = next((s["map"] for s in group if s.get("map")), None)
        fit = None
        if len(known) >= 2:
            def lin(pairs):
                n = len(pairs)
                mx = sum(a for a, _ in pairs) / n
                my = sum(b for _, b in pairs) / n
                vx = sum((a - mx) ** 2 for a, _ in pairs)
                if vx == 0:
                    return None
                k = sum((a - mx) * (b - my) for a, b in pairs) / vx
                return k, my - k * mx
            fx = lin([(s["x"], s["map"]["fx"]) for s in known])
            fy = lin([(s["y"], s["map"]["fy"]) for s in known])
            if fx and fy:
                fit = {"kx": fx[0], "bx": fx[1], "ky": fy[0], "by": fy[1]}
        if any_map:
            wbs.setdefault(slug, {"slug": slug}).update(
                {"mapImg": any_map["img"], "mapW": any_map["w"], "mapH": any_map["h"]})
        if fit:
            wbs[slug]["mapFit"] = {k: round(v, 7) for k, v in fit.items()}
            for s in group:
                if not s.get("map") and s["x"] is not None and any_map:
                    s["map"] = {**{k: any_map[k] for k in ("img", "w", "h")},
                                "fx": round(fit["kx"] * s["x"] + fit["bx"], 5),
                                "fy": round(fit["ky"] * s["y"] + fit["by"], 5), "estimated": True}


def clean(v):
    if isinstance(v, str):
        if v == "$undefined":
            return None
        if v.startswith("$D"):
            return v[2:]
    return v


def norm_post(item):
    p = item.get("post", item)
    vals = p.get("values") or {}
    values = {}
    for k, v in vals.items():
        if isinstance(v, dict):
            values[k] = {"text": clean(v.get("text")), "number": clean(v.get("number"))}
    return {
        "id": p.get("id"),
        "date": clean(p.get("sourcePublishedAt")),
        "species": p.get("species") or [],
        "flags": p.get("flags") or [],
        "comment": clean(p.get("comment")) or "",
        "extra": p.get("extra") or [],
        "values": values,
        "media": [m.get("path") for m in (p.get("media") or []) if m.get("path")],
        "x": p.get("x"),
        "y": p.get("y"),
        "href": item.get("href"),
    }


def scrape_spot(path, wbs, max_pages=10):
    h = fetch(path + "?period=all")
    if not h:
        return None
    first_rsc = rsc_payload(h)
    posts = [norm_post(x) for x in extract_posts(first_rsc)]
    map_pos = extract_map(first_rsc)
    page, cur = 1, h
    while page < max_pages and f"period=all&amp;page={page + 1}" in cur:
        page += 1
        cur = fetch(f"{path}?period=all&page={page}")
        if not cur:
            break
        more = [norm_post(x) for x in extract_posts(rsc_payload(cur))]
        seen = {p["id"] for p in posts}
        more = [p for p in more if p["id"] not in seen]
        if not more:
            break
        posts.extend(more)
    m = re.match(r"/waterbodies/([a-z_]+)/(.+)", path)
    wb_slug, key = m.group(1), m.group(2)
    title = re.search(r"<title>(.*?)</title>", h, re.S)
    title = htmllib.unescape(title.group(1)) if title else ""
    wb_name = (wbs.get(wb_slug) or {}).get("name")
    if not wb_name:
        parts = [t.strip() for t in title.split("·")]
        wb_name = parts[1] if len(parts) > 1 else wb_slug

    is_area = key.startswith("areas/")
    if is_area:
        label = key.split("/", 1)[1]
        coord, x, y = None, None, None
    else:
        mm = re.match(r"(\d+)-(\d+)$", key)
        x, y = (int(mm.group(1)), int(mm.group(2))) if mm else (None, None)
        coord = f"{x}:{y}" if mm else key
        label = coord

    def most_common(field):
        cnt = {}
        for p in posts:
            v = (p["values"].get(field) or {}).get("text")
            if v:
                cnt[v] = cnt.get(v, 0) + 1
        return max(cnt, key=cnt.get) if cnt else None

    return {
        "id": f"{wb_slug}:{key}",
        "waterbody": wb_slug,
        "waterbodyName": wb_name,
        "label": label,
        "coord": coord,
        "x": x,
        "y": y,
        "isArea": is_area,
        "url": BASE + path,
        "square": most_common("square"),
        "clip": most_common("clip"),
        "depth": most_common("depth"),
        "map": map_pos,
        "posts": posts,
    }


def previous_posts():
    try:
        old = json.loads(OUT.read_text(encoding="utf-8"))
        return sum(len(s.get("posts", [])) for s in old.get("spots", []))
    except Exception:
        return 0


def check_result(spots, n_paths, prev_posts=None):
    """Не даёт затереть базу, если сайт поменял разметку и парсер вернул пустоту."""
    posts = sum(len(s["posts"]) for s in spots)
    if n_paths and len(spots) < n_paths * 0.5:
        raise RuntimeError(f"rf4-map.ru: открылось только {len(spots)} из {n_paths} точек. Оставлена прежняя база")
    if spots and posts == 0:
        raise RuntimeError("rf4-map.ru: на страницах точек не нашлось постов, похоже, сайт изменил разметку. Оставлена прежняя база")
    prev_posts = previous_posts() if prev_posts is None else prev_posts
    if prev_posts >= 200 and posts < prev_posts * 0.5:
        raise RuntimeError(f"rf4-map.ru: собрано {posts} постов, а в прежней базе {prev_posts}. "
                           "Похоже, сайт изменил разметку. Оставлена прежняя база")


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--limit", type=int, default=None, help="максимум точек (для теста)")
    ap.add_argument("--workers", type=int, default=3)
    ap.add_argument("--max-pages", type=int, default=10, help="страниц постов на точку (12 постов/стр.)")
    args = ap.parse_args(argv)

    print("Собираю список точек…")
    paths, wbs = list_spot_paths(args.limit)
    if not paths:
        raise RuntimeError("rf4-map.ru не отдал список точек: сайт недоступен или изменил разметку. Оставлена прежняя база")
    print(f"Точек: {len(paths)}. Загружаю страницы точек…")

    done = [0]

    def job(p):
        r = scrape_spot(p, wbs, args.max_pages)
        done[0] += 1
        if done[0] % 25 == 0 or done[0] == len(paths):
            print(f"  {done[0]}/{len(paths)}")
        return r

    with ThreadPoolExecutor(max_workers=args.workers) as ex:
        spots = [s for s in ex.map(job, paths) if s]

    check_result(spots, len(paths), prev_posts=0 if args.limit else None)
    fill_missing_map(spots, wbs)
    for s in spots:
        wb = wbs.setdefault(s["waterbody"], {"slug": s["waterbody"], "name": s["waterbodyName"], "level": None})
        s["waterbodyName"] = wb["name"]
        s["level"] = wb.get("level")

    data = {
        "source": BASE + "/spots",
        "generatedAt": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "waterbodies": sorted(wbs.values(), key=lambda w: (w.get("level") or 0, w["name"])),
        "spots": spots,
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    tmp = OUT.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    tmp.replace(OUT)
    total_posts = sum(len(s["posts"]) for s in spots)
    print(f"Готово: {len(spots)} точек, {total_posts} постов -> {OUT}")
    import merge
    print("Общая база:", merge.build())


if __name__ == "__main__":
    main()
