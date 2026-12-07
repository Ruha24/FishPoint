import json
from pathlib import Path

from paths import DATA

RAW = DATA / "farmtrof" / "raw"


def identity(r):
    if r.get("site_post_id") is not None:
        return f"post:{r['site_post_id']}"
    if r.get("source_key"):
        return f"source:{r['source_key']}"
    if r.get("sample_key"):
        return f"sample:{r['sample_key']}"
    return None


def raw_posts():
    out = {}
    if not RAW.exists():
        return out
    for f in sorted(RAW.glob("*.json")):
        try:
            d = json.loads(f.read_text(encoding="utf-8"))
        except Exception:
            continue
        if "points-page-v1.json" not in d.get("url", "") and "favorites_api" not in d.get("url", ""):
            continue
        try:
            body = json.loads(d["body"])
        except Exception:
            continue
        for r in body.get("posts") or []:
            k = identity(r)
            if k:
                out[k] = r
    return out


def base_ids():
    try:
        db = json.loads((DATA / "spots.json").read_text(encoding="utf-8"))
    except Exception:
        return set()
    out = set()
    for s in db.get("spots", []):
        for p in s.get("posts", []):
            pid = str(p.get("id", ""))
            if p.get("source") == "farmtrof" and pid.startswith("ft-"):
                rest = pid[3:]
                out.add(rest if ":" in rest else "post:" + rest)
    return out


def known_ids():
    return list(set(raw_posts()) | base_ids())
