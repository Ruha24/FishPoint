import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent
RAW = ROOT / "data" / "farmtrof" / "raw"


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


def known_ids():
    return list(raw_posts().keys())
