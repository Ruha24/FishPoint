"""Игровые часы клёва из полей поста и текста комментария.

hours(values, comment) -> (список часов 0–23, откуда взято) или (None, None).
Порядок: поле «Время поимки», поле «Время в игре», комментарий игрока.
"""
import re

ALL = list(range(24))
PARTS = {
    "night": [22, 23, 0, 1, 2, 3],
    "morning": [4, 5, 6, 7, 8, 9],
    "day": [10, 11, 12, 13, 14, 15, 16],
    "evening": [17, 18, 19, 20, 21],
}

# слова в структурированном поле: там «день» и «ночь» почти всегда про время суток
FIELD_WORDS = [
    (r"круглосуточ|весь день|любое время|всегда", ALL),
    (r"рассвет|утр", PARTS["morning"]),
    (r"ноч", PARTS["night"]),
    (r"вечер|закат", PARTS["evening"]),
    (r"дн[её]м|день|днев|обед", PARTS["day"]),
]
# в комментариях «за одну ночь», «первым днём» — про сроки, поэтому только наречия
COMMENT_WORDS = [
    (r"круглосуточно", ALL),
    (r"под утро|утром|на рассвете|по утрам|утренн", PARTS["morning"]),
    (r"ночью|по ночам|ночной|ночная|ночное|ночного|ночную", PARTS["night"]),
    (r"вечером|по вечерам|ближе к вечеру|вечерн", PARTS["evening"]),
    (r"дн[её]м\b|в обед|днев", PARTS["day"]),
]

SUFFIX = r"(утра|вечера|ночи|дня)"
TIME = r"(\d{1,2})(?:[:.](\d{2}))?"
NOT_UNIT = r"(?!\s*(?:кг|гр?\b|м\b|см|мм|шт|%|раз|минут|мин\b|час|сек|звезд|поклев|заброс|ур))"
RANGE = re.compile(r"(?:^|\s)с\s*" + TIME + r"\s*" + SUFFIX + r"?\s*(?:до|-|–|—)\s*" + TIME + r"\s*" + SUFFIX + r"?" + NOT_UNIT, re.I)
AT_CLOCK = re.compile(r"(?:^|\s)(?:в|к|около|после|с)\s*(\d{1,2}):(\d{2})\b", re.I)
AT_WORD = re.compile(r"(?:^|\s)(?:в|к|около|после|с|до)\s*(\d{1,2})\s*" + SUFFIX + r"\b", re.I)
CLOCK = re.compile(r"(\d{1,2})[:.](\d{2})")


def _hour(h, suffix=None):
    h = int(h)
    s = (suffix or "").lower()
    if s in ("вечера", "дня") and h < 12:
        h += 12
    elif s == "ночи" and h == 12:
        h = 0
    if h == 24:
        h = 0
    return h if 0 <= h <= 23 else None


def span(a, a_min, b, b_min):
    """Часы от a до b, с переходом через полночь. Конец ровно в hh:00 не входит."""
    if a is None or b is None:
        return None
    if a == b and not a_min and not b_min:
        return ALL
    end = b if b_min else (b - 1) % 24
    out, h = [], a
    while True:
        out.append(h)
        if h == end or len(out) > 24:
            break
        h = (h + 1) % 24
    return out


def _words(text, table):
    t = text.lower().replace("ё", "е")
    out = set()
    for pat, hrs in table:
        if re.search(pat.replace("ё", "е"), t):
            out.update(hrs)
    return out


def from_field(text):
    text = str(text or "").strip()
    if not text:
        return None
    times = [(int(h), int(m)) for h, m in CLOCK.findall(text) if int(h) <= 24 and int(m) < 60]
    if len(times) >= 2 and re.search(r"\d\s*[-–—]\s*\d|\bдо\b", text):
        out = set()
        for (a, am), (b, bm) in zip(times[::2], times[1::2]):
            out.update(span(_hour(a), am, _hour(b), bm) or [])
        if out:
            return sorted(out)
    if times:
        return sorted({_hour(h) for h, _ in times} - {None})
    words = _words(text, FIELD_WORDS)
    return sorted(words) or None


def from_comment(text):
    text = str(text or "")
    if not text.strip():
        return None
    out = set()
    rest = text
    for m in RANGE.finditer(text):
        a, am, asx, b, bm, bsx = m.groups()
        if int(a) > 24 or int(b) > 24:
            continue
        out.update(span(_hour(a, asx), int(am or 0), _hour(b, bsx), int(bm or 0)) or [])
        rest = rest.replace(m.group(0), " ")
    for m in AT_CLOCK.finditer(rest):
        h, mm = int(m.group(1)), int(m.group(2))
        if h <= 24 and mm < 60:
            out.add(_hour(h))
    for m in AT_WORD.finditer(rest):
        h = _hour(m.group(1), m.group(2))
        if h is not None:
            out.add(h)
    out |= _words(rest, COMMENT_WORDS)
    out.discard(None)
    return sorted(out) or None


def hours(values, comment):
    values = values or {}
    for key in ("catchtime", "gametime"):
        h = from_field((values.get(key) or {}).get("text"))
        if h:
            return h, key
    h = from_comment(comment)
    return (h, "comment") if h else (None, None)
