"""Удочка, катушка и тест со скриншотов снасти в постах ФармТрофа и RF4Map.

На скриншоте снасти из игры видно удилище (производитель и модель), его тип и тест,
катушку. В тексте поста этого нет, поэтому фото читаются встроенным в Windows
распознаванием текста (Windows.Media.Ocr, русский язык).

Запускается только на компьютере сборщика базы; результат копится в data/rods.json
и при сборке базы (merge.py) попадает в посты, так что игрокам ничего читать не нужно.

    python rodocr.py --minutes 10      читать фото 10 минут, потом остановиться
    python rodocr.py --parse FILE.txt  проверить разбор уже распознанного текста

Каждый пост читается один раз: по фото по порядку, пока не найдётся скриншот снасти.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

from paths import APP, DATA
from functools import lru_cache

SPOTS = DATA / "spots.json"
RODS = DATA / "rods.json"
VERSION = 1
PAUSE = 0.4          # пауза между скачиваниями фото, чтобы не нагружать ФармТроф
UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) FishPoint"

OCR_PS = r"""
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.Encoding]::UTF8
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select -First 1
function Await($op, [Type]$t) { $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op)); $task.Wait(-1) | Out-Null; $task.Result }
[Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics, ContentType = WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime] | Out-Null
[Windows.Globalization.Language, Windows.Globalization, ContentType = WindowsRuntime] | Out-Null
$eng = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new('ru'))
while ($null -ne ($path = [Console]::In.ReadLine())) {
  try {
    $f = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
    $s = Await ($f.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
    $dec = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($s)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $bmp = Await ($dec.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $r = Await ($eng.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
    $s.Dispose()
    foreach ($l in $r.Lines) { [Console]::Out.WriteLine($l.Text) }
  } catch { [Console]::Out.WriteLine('<<ERROR>> ' + $_.Exception.Message) }
  [Console]::Out.WriteLine('<<END>>')
  [Console]::Out.Flush()
}
"""


class Ocr:
    """Один процесс PowerShell на весь прогон: запуск Windows OCR дорогой, распознавание быстрое."""

    def __init__(self):
        self.script = Path(tempfile.gettempdir()) / "fishpoint_ocr.ps1"
        self.script.write_text(OCR_PS, encoding="utf-8-sig")
        self.p = subprocess.Popen(
            ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(self.script)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            encoding="utf-8", errors="replace", bufsize=1,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))

    def read(self, path):
        self.p.stdin.write(str(path) + "\n")
        self.p.stdin.flush()
        lines = []
        for line in self.p.stdout:
            line = line.rstrip("\r\n").lstrip("﻿")
            if line == "<<END>>":
                break
            lines.append(line)
        else:
            raise RuntimeError("распознавание текста остановилось")
        if lines and lines[0].startswith("<<ERROR>>"):
            raise RuntimeError(lines[0][10:])
        return "\n".join(lines)

    def close(self):
        try:
            self.p.stdin.close()
            self.p.wait(timeout=10)
        except Exception:
            self.p.kill()


# ---------- разбор текста скриншота ----------

LAT = str.maketrans("АВЕКМНОРСТХаеорсухіІ", "ABEKMHOPCTXaeopcyxiI")
RIG_MARKS = ("Разобрать", "Сила фр", "Квивертип", "шпули", "Оснастка собрана", "Взять в руки")
ROD_TYPES = [("фидер", "Фидер"), ("пикер", "Пикер"), ("спиннинг", "Спиннинг"), ("матч", "Матчевое"),
             ("болонск", "Болонское"), ("телескоп", "Телескоп"), ("карпов", "Карповое"),
             ("морск", "Морское"), ("донн", "Донное"), ("кастинг", "Кастинг"), ("нахлыст", "Нахлыст")]
MONEY = re.compile(r"^(?:[ВB8]\s?)?\d[\d\s]*[.,]\d\d$")
RANK = re.compile(r"ран[гr“\"'„]|мастер|новичок|любитель|профи", re.I)


def fix_name(s):
    """Чинит типичные ошибки распознавания в названиях снастей: «WesthiII» → «Westhill»."""
    s = re.sub(r"\s+[ОO0о]$", "", s.strip())          # значок ⓘ после названия
    s = re.sub(r"\s+", " ", s).strip(" '\"•.,")
    latin = bool(re.search(r"[A-Za-z]", s))
    s = " ".join(fix_word(w, latin) for w in s.split(" "))
    s = s[:1].upper() + s[1:]   # «kingfisher Legacy» → «Kingfisher Legacy»
    # «FM 140H» → «FM140H», «FM1 30H» → «FM130H»
    return re.sub(r"\b([A-Z]{1,3}\d{0,3}) (\d{1,4}[A-Z]{1,3})\b", r"\1\2", s)


def fix_word(w, latin=False):
    # в латинском названии слово только из «похожих» русских букв и цифр — тоже латиница («М 140МН»)
    if latin and re.fullmatch(r"[АВЕКМНОРСТХаеорсухЗA-Za-z\d.\-]+", w) and re.search(r"[А-Яа-я]", w):
        w = w.translate(LAT).replace("З", "3")
    if not re.search(r"[A-Za-z]", w):
        # русское слово: цифра внутри — это буква («Ве1ида» → «Велида»)
        return re.sub(r"(?<=[а-яА-Я])1(?=[а-я])", "л", w) if re.search(r"[а-яА-Я]{2}", w) else w
    w = w.translate(LAT)
    prev = None
    while prev != w:   # «P3OO» → «P300»: по одной букве за проход
        prev = w
        w = re.sub(r"(?<=\d)[OО]|[OО](?=\d)", "0", w)
    w = re.sub(r"(?<=\d)З|З(?=\d)", "3", w)
    prev = None
    while prev != w:
        prev = w
        w = re.sub(r"(?<=[a-z])I|I(?=[a-z])", "l", w)
    w = re.sub(r"(?<=[a-z])1(?=[a-z])", "l", w)
    return w


def name_key(s):
    return re.sub(r"[^0-9a-zа-я]", "", fix_name(s).lower().replace("ё", "е"))


def looks_brand(s):
    return 2 <= len(s) <= 24 and not re.search(r"\d", s) and re.search(r"[A-Za-zА-Яа-я]{2}", s) \
        and not re.search(r"ранг|мастер|ёмкость|продаж|параметр|садок|рынок|разобрать|взять", s, re.I)


def looks_model(s):
    return 3 <= len(s) <= 40 and re.search(r"[A-Za-z]", s) and not MONEY.match(s) \
        and not re.search(r"ёмкость|параметр|износ|модель|оснастка|разобрать|взять|строй", s, re.I)


def is_rig_screen(text):
    return sum(m in text for m in RIG_MARKS) >= 2


def reparse(state):
    """Повторный разбор сохранённых текстов после улучшения parse(): без скачивания фото."""
    n = 0
    for rec in state["posts"].values():
        if rec.get("rod"):
            continue
        for t in rec.get("texts", []):
            rod = catalog_rig(t) if rec.get("source") == "rf4map" else parse(t)
            if rod:
                rec["rod"] = rod
                rec["done"] = True
                n += 1
                break
    return n



def catalog_key(value):
    value = fix_name(value).translate(LAT).lower()
    value = value.replace("beлидa", "beluga").replace("ka тa ", "kama ").replace("kaтa ", "kama ").replace("lmpuls", "impuls")
    value = value.replace("oпeдa rods", "onega rods")
    value = value.replace("maдтa", "magma").replace("bjade", "blade").replace("meдa pirk", "mega pirk")
    value = value.replace("caтp", "carp").replace("caгp", "carp").replace("caтo", "camo")
    value = value.replace("b1ack", "black").replace("pигe fcarbon", "pure fcarbon")
    value = value.replace("lndiana", "indiana").replace("lnferno", "inferno")
    value = value.replace("m1 oohh", "m100hh")
    value = value.replace("model oпe", "model one").replace("vvingate", "wingate")
    value = value.replace("h00ks", "hooks").replace("b100dy", "bloody")
    value = re.sub(r"([зб])(?=[o0]{2}[тm]\b)", lambda m: "3" if m[1]=="з" else "6", value)
    value = re.sub(r"(\d)[o0]{2}[тm]\b", r"\g<1>00m", value)
    value = re.sub(r"(?<=\d)т\b", "m", value)
    return re.sub(r"[^a-zа-я0-9/]", "", value)


@lru_cache(maxsize=1)
def catalog():
    result = {}
    path = APP / "web" / "shop.json"
    if not path.exists():
        return result
    for kind, _, brand, models in json.loads(path.read_text(encoding="utf-8"))["series"]:
        for model, _price, *_ in models:
            name = brand + " " + model
            for label in (name, model):
                key = catalog_key(label)
                item = (kind, name)
                if key in result and result[key] != item:
                    result[key] = None
                else:
                    result[key] = item
    return result


def equipment(rod, lines):
    lookup = catalog()
    for field in ("name", "reel"):
        match = lookup.get(catalog_key(rod.get(field, "")))
        if match and match[0] == ("rod" if field == "name" else field):
            rod[field] = match[1]
    for line in lines:
        match = lookup.get(catalog_key(line))
        if match and match[0] in ("line", "leadcore", "leader", "hook", "reel"):
            rod.setdefault(*match)
    return rod


def catalog_rig(text):
    """Принимаем только однозначно опознанные снасти с одного снимка RF4Map."""
    if not any(mark in text for mark in RIG_MARKS):
        return None
    fields = {}
    for line in text.splitlines():
        match = catalog().get(catalog_key(line))
        if match:
            kind, name = match
            fields.setdefault(kind, set()).add(name)
    kit = {k: next(iter(names)) for k, names in fields.items() if len(names) == 1}
    if "rod" not in kit:
        return None
    kit["name"] = kit.pop("rod")
    if "reel" in fields and "reel" not in kit:
        return None
    if "reel" not in kit and "маховое" in text.lower():
        kit["type"] = "Маховое"
    if not any(k in kit for k in ("line", "reel", "hook", "leadcore", "leader")):
        return None
    if "leader" not in fields:
        leader = re.search(r"(плет[её]ный шнур|нейлон|флюорокарбон)\s+(\d+(?:[.,]\d+)?)\s*кг\b", text, re.I)
        if leader:
            kit["leader"] = leader[0].strip()
    return kit


def parse(text):
    """Удочка с текста скриншота снасти или None, если это другой экран."""
    lines = [ln.strip() for ln in text.splitlines() if ln.strip()]
    joined = " ".join(lines)
    if sum(m in joined for m in RIG_MARKS) < 1:
        return None
    brand = model = None
    # под названием удочки в окне снасти стоит её цена: «В 1 110,22»
    for i, ln in enumerate(lines[:14]):
        if MONEY.match(ln) and i >= 2 and looks_model(lines[i - 1]) and looks_brand(lines[i - 2]):
            brand, model = lines[i - 2], lines[i - 1]
            break
    if not model:
        for i, ln in enumerate(lines[:6]):
            if RANK.search(ln) and i + 2 < len(lines) \
                    and looks_brand(lines[i + 1]) and looks_model(lines[i + 2]):
                brand, model = lines[i + 1], lines[i + 2]
                break
    full = None
    if not model:
        # карточка удилища: «Blade Monster Match 440», а следующей строкой «Строй: Быстрый»
        for k, ln in enumerate(lines[1:], 1):
            if re.match(r"Стро\s?й", ln) and looks_model(lines[k - 1]) and " " in lines[k - 1]:
                full = fix_name(lines[k - 1])
                break
    if not model and not full:
        return None
    if full:
        rod = {"name": full}
    else:
        rod = {"brand": fix_name(brand), "model": fix_name(model)}
        rod["name"] = f"{rod['brand']} {rod['model']}"
    low = joined.lower()
    after = low[low.find("параметр"):] if "параметр" in low else ""
    for w, name in ROD_TYPES:
        if w in after:
            rod["type"] = name
            break
    m = re.search(r"(\d+(?:[.,]\d+)?)\s*[-–—]\s*(\d+(?:[.,]\d+)?)\s*(кг|г)\b", joined)
    if m:
        rod["test"] = f"{m.group(1)}–{m.group(2)} {m.group(3)}"
    # катушка: строка с ⓘ сразу перед «ёмкость шпули» / «Сила фр. тормоза»
    for i, ln in enumerate(lines):
        if re.search(r"шпул|тормоз", ln, re.I):
            for back in range(i - 1, max(-1, i - 4), -1):
                cand = lines[back]
                if re.search(r"\s[ОO0о]$", cand) and re.search(r"[A-Za-zА-Яа-я]{3}", cand):
                    rod["reel"] = fix_name(cand)
                    break
            break
    return equipment(rod, lines)


# ---------- прогон ----------

def load():
    if RODS.exists():
        try:
            d = json.loads(RODS.read_text(encoding="utf-8"))
            if d.get("v") == VERSION:
                return d
        except Exception:
            pass
    return {"v": VERSION, "posts": {}}


def save(d):
    tmp = RODS.with_suffix(".tmp")
    tmp.write_text(json.dumps(d, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    tmp.replace(RODS)


def queue(state):
    spots = json.loads(SPOTS.read_text(encoding="utf-8"))["spots"]
    posts = [p for s in spots for p in s["posts"] if p.get("source") in ("farmtrof", "rf4map") and p.get("media")]
    posts.sort(key=lambda p: p.get("date") or "", reverse=True)
    return [p for p in posts if not state["posts"].get(p["id"], {}).get("done")]


def run(minutes, log=print):
    state = load()
    again = reparse(state)
    if again:
        log(f"Перечитаны сохранённые скриншоты: найдено ещё {again}")
    todo = queue(state)
    log(f"Постов без разобранной удочки: {len(todo)}")
    deadline = time.time() + minutes * 60
    ocr = Ocr()
    found = read = errors = streak = 0
    tmpdir = Path(tempfile.mkdtemp(prefix="fishpoint_ocr_"))
    try:
        for p in todo:
            if time.time() > deadline:
                break
            rec = state["posts"].setdefault(p["id"], {"checked": 0})
            rec["source"] = p["source"]
            failed = False
            for url in p["media"][rec["checked"]:]:
                if time.time() > deadline:
                    break
                if p["source"] == "rf4map":
                    if not url.startswith("/media/"):
                        continue
                    url = "https://rf4-map.ru" + url
                # у каждого фото свой файл: распознавание может ещё держать прошлый
                img = tmpdir / f"{read}.jpg"
                try:
                    req = urllib.request.Request(url, headers={"User-Agent": UA})
                    img.write_bytes(urllib.request.urlopen(req, timeout=30).read())
                    text = ocr.read(img)
                except Exception as e:
                    # пост не помечаем проверенным: в следующий раз попробуем снова
                    log(f"  {p['id']}: {url.rsplit('/', 1)[-1][:16]}… ошибка ({str(e)[:80]})")
                    errors += 1
                    streak += 1
                    failed = True
                    if streak >= 5:
                        log("  Пять ошибок подряд: пауза 30 секунд")
                        time.sleep(30)
                        streak = 0
                    break
                finally:
                    try:
                        img.unlink(missing_ok=True)
                    except OSError:
                        pass
                streak = 0
                rec["checked"] += 1
                read += 1
                rod = catalog_rig(text) if p["source"] == "rf4map" else parse(text)
                if not rod and is_rig_screen(text):
                    rec.setdefault("texts", []).append(text[:4000])   # перечитаем, когда разбор станет лучше
                time.sleep(PAUSE)
                if rod:
                    rec["rod"] = rod
                    found += 1
                    break
            rec["done"] = bool(rec.get("rod")) or (not failed and rec["checked"] >= len(p["media"]))
            if read % 20 == 0:
                save(state)
    finally:
        ocr.close()
        save(state)
        import shutil
        shutil.rmtree(tmpdir, ignore_errors=True)
    done = sum(1 for r in state["posts"].values() if r.get("done"))
    with_rod = sum(1 for r in state["posts"].values() if r.get("rod"))
    log(f"Прочитано фото: {read}, ошибок: {errors}, найдено удочек: {found}. Всего разобрано постов: {done}, с удочкой: {with_rod}, "
        f"осталось: {len(todo) - sum(1 for p in todo if state['posts'].get(p['id'], {}).get('done'))}")
    return {"read": read, "found": found, "done": done, "withRod": with_rod}


if __name__ == "__main__":
    os.environ.setdefault("PYTHONIOENCODING", "utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--minutes", type=float, default=10)
    ap.add_argument("--parse", help="разобрать текстовый файл с уже распознанным скриншотом")
    a = ap.parse_args()
    if a.parse:
        print(json.dumps(parse(Path(a.parse).read_text(encoding="utf-8-sig")), ensure_ascii=False, indent=1))
    else:
        run(a.minutes)
