"""Удочка, катушка и тест со скриншотов снасти в постах ФармТрофа и RF4Map.

На скриншоте снасти из игры видно удилище (производитель и модель), его тип и тест,
катушку. В тексте поста этого нет, поэтому фото читаются встроенным в Windows
распознаванием текста (Windows.Media.Ocr, русский язык).

При ручном сборе результат копится в data/rods.json и попадает в посты через
merge.py. В приложении тот же движок читает только открытые снимки поста.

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
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Await($op, [Type]$t) { $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op)); $task.Wait(-1) | Out-Null; $task.Result }
[Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics, ContentType = WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime] | Out-Null
[Windows.Globalization.Language, Windows.Globalization, ContentType = WindowsRuntime] | Out-Null
$eng = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new('ru'))
if (!$eng) { throw 'Windows OCR ru' }
$latin = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new('en'))
while ($null -ne ($path = [Console]::In.ReadLine())) {
  $s = $bmp = $null
  try {
    $reader = $eng
    if ($path.StartsWith('en|')) {
      if (!$latin) { continue }
      $path = $path.Substring(3)
      $reader = $latin
    }
    $f = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
    $s = Await ($f.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
    $dec = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($s)) ([Windows.Graphics.Imaging.BitmapDecoder])
    if ($dec.PixelWidth -gt [Windows.Media.Ocr.OcrEngine]::MaxImageDimension -or $dec.PixelHeight -gt [Windows.Media.Ocr.OcrEngine]::MaxImageDimension) { throw 'Image dimensions' }
    $bmp = Await ($dec.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $r = Await ($reader.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
    foreach ($l in $r.Lines) { [Console]::Out.WriteLine($l.Text) }
  } catch { [Console]::Out.WriteLine('<<ERROR>> ' + $_.Exception.Message) }
  finally {
    if ($bmp) { $bmp.Dispose() }
    if ($s) { $s.Dispose() }
    [Console]::Out.WriteLine('<<END>>')
    [Console]::Out.Flush()
  }
}
"""


class Ocr:
    """Один процесс PowerShell на весь прогон: запуск Windows OCR дорогой, распознавание быстрое."""

    def __init__(self):
        powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
        self.p = subprocess.Popen(
            [str(powershell), "-NoProfile", "-NonInteractive", "-Command", OCR_PS],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            encoding="utf-8", errors="replace", bufsize=1,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))

    def read(self, path, latin=False):
        self.p.stdin.write(("en|" if latin else "") + str(path) + "\n")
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

    def scan(self, path):
        """Английский движок лучше читает латинские артикулы на том же снимке."""
        from rig_photo import read_rig
        text = self.read(path)
        if not is_rig_screen(text):
            return text, None
        try:
            latin = self.read(path, latin=True)
        except (OSError, RuntimeError):
            latin = ""
        return text, read_rig(text, latin)

    def close(self):
        try:
            self.p.stdin.close()
            self.p.wait(timeout=2)
        except (OSError, subprocess.TimeoutExpired):
            self.p.kill()
            self.p.wait()
        finally:
            self.p.stdout.close()


# ---------- разбор текста скриншота ----------

LAT = str.maketrans("АВЕКМНОРСТХаеорсухіІ", "ABEKMHOPCTXaeopcyxiI")
RIG_MARKS = ("Разобрать", "Сила фр", "Квивертип", "шпули", "Оснастка собрана", "Взять в руки")
RIG_SCREEN = re.compile("|".join(RIG_MARKS) +
                        r"|^\s*(?:оснастка\b|монтаж\b[^\n]*\s*измен|rig\b|disassemble\b)"
                        r"|\b(?:spool capacity|line capacity|max drag|фр\.?\s*тормоз|olta mak[iıl]neler[iıl])", re.I | re.M)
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
    return bool(RIG_SCREEN.search(text))


def reparse(state):
    """Повторный разбор сохранённых текстов без скачивания фото."""
    from rig_photo import read_rig

    n = 0
    for rec in state["posts"].values():
        if rec.get("rod"):
            continue
        for t in rec.get("texts", []):
            rod = read_rig(t)
            if rod:
                rec["rod"] = rod
                rec["done"] = True
                n += 1
                break
    return n

# В OCR буквы и цифры одинаковой формы часто меняются местами. Ищем полное совпадение
# нормализованных названий. Если ключ общий для двух артикулов, не выбираем ни один.
_GLYPHS = str.maketrans({
    "0": "o", "i": "l", "1": "l", "5": "s", "2": "z", "8": "b",
    "в": "b", "к": "k", "м": "m", "н": "h", "т": "m", "ь": "b", "з": "3", "б": "6",
})


def catalog_key(value):
    value = fix_name(value).translate(LAT).lower()
    # В русской локали латинские слова нередко распознаются кириллицей.
    value = re.sub(r"be(?:[л!']ид|юд)a", "beluga", value)
    value = re.sub(r"[тt]aдaгa", "tagara", value)
    value = re.sub(r"[мm]eдa", "mega", value)
    value = value.replace("oпeдa rods", "onega rods").replace("ka тa ", "kama ")
    value = value.replace("maдтa", "magma").replace("bjade", "blade").replace("1-eдacy", "legacy")
    value = value.replace("caтp", "carp").replace("caгp", "carp").replace("mecтa", "mechta")
    value = value.replace("mиддa", "mugga").replace("pигe", "pure").replace("moпo", "mono")
    value = value.replace("model oпe", "model one").replace("vvingate", "wingate").replace("ипe", "line")
    value = value.replace("syberia gdd", "syberia gold").replace("fishing ubra", "fishing libra")
    value = value.replace("orig'nal", "original").replace("wh'te", "white")
    value = value.replace("0ragon", "dragon").replace("pro [p", "pro lp")
    value = re.sub(r"(?<=[o0][o0])t\b", "m", value)
    value = re.sub(r"(tagara|venga|bestia)\s*[пи](?=\s*\d)", r"\1ii", value)
    # Не смешиваем 3.5 и 35 LB, а также крючки 1/0 и 10.
    key = "".join(re.findall(r"[a-zа-я0-9/]|(?<=[0-9o])\.(?=[0-9o])", value.replace(",", ".")))
    return key.translate(_GLYPHS)


@lru_cache(maxsize=1)
def _shop():
    path = APP / "web" / "shop.json"
    return json.loads(path.read_bytes()) if path.exists() else {"series": []}


@lru_cache(maxsize=1)
def catalog():
    result = {}
    for kind, _, brand, models in _shop()["series"]:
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


@lru_cache(maxsize=1)
def _poles():
    types = _shop().get("rodTypes", {})
    return {brand + " " + model for kind, slug, brand, models in _shop()["series"]
            if kind == "rod" and types.get(slug) == "Маховое" for model, *_ in models}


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


_LABEL = re.compile(r"^(?:удилище|катушка|леска|лидкор|поводок|крючок|rod|reel|line|leader|hook)\s*:\s*", re.I)
_MATERIAL = re.compile(
    r"(плет[её]ный\s+шнур|нейлон|флюорокарбон|braided [il]ine|ny[il]on|fluorocarbon)"
    r"\s*([\dЗз]{1,3}(?:[.,]\s*\d{1,2})?)\s*(?:кг|kg|Кд)\b", re.I)
_SHOCK = re.compile(r"\b(?:шок|shock)[\s‑–-]*(?:лидер|leader)\b", re.I)
_LENGTH = re.compile(r"(?:длина|length)\s*[:.]\s*(\d{1,3}(?:[.,]\d+)?)\s*(см|cm|ст|м|m)\b", re.I)

# Подписи без цены в shop.json. Например, на фото «Syberia T-Tech» без
# суффикса: нельзя по названию серии выбрать между STT-R и STT-HSR.
PHOTO_REELS = (
    "Syberia T-Tech", "Trident 2 TPC-R", "Trident 2 TPC-R-HS", "Trident Horizon 1000S",
    "Trident Mayor 3000S 9 Years", "Beluga Tagara 6000", "Beluga Venga 10000",
    "Reef Electro Raptor 20 Dragon Edition", "Reef Electro Raptor 40 Dragon Edition",
    "Beluga Chronica II 6000 LE-B", "Beluga Chronica II 6000 LE-G",
    "Sputnik Alfa Pro LP Acid", "Sputnik Alfa Pro LP Orange", "Sputnik Alfa Pro LP Red",
    "Sputnik Alfa Pro LP White", "Zeiman Minister CS SG60 Purple",
)
_PHOTO_KEYS = {catalog_key(name): name for name in PHOTO_REELS}
_REEL_INFO = re.compile(r"шпул|фр\.?\s*(?:тормоз|[:\d])|сила фр|spool capacity|line capacity|max\s*drag"
                        r"|size:\s*\d+[^/]{0,20}/\s*\d+\s*[mт]\b", re.I)


def _models(text):
    """OCR иногда разбивает название на несколько строк. Не ищем подстроки моделей:
    иначе, например, длинную леску или вариант XL можно перепутать с базовым."""
    lookup = catalog()
    lines = [line.strip() for line in re.split(r"[\nⓘ©|]", text) if line.strip()]
    keys = [catalog_key(_LABEL.sub("", line)) for line in lines]
    i = 0
    while i < len(keys):
        for end in range(min(i + 3, len(keys)), i, -1):
            key = "".join(keys[i:end])
            item = lookup.get(key)
            if item:
                yield item
                i = end
                break
            if key in _PHOTO_KEYS:
                # Указано и название, и характеристики катушки. Не приписываем
                # варианту Dragon Edition цену базовой катушки на соседней строке.
                if _REEL_INFO.search(" ".join(lines[end:end + 3])):
                    yield "reel", _PHOTO_KEYS[key]
                i = end
                break
        else:
            i += 1


def _leaders(text):
    """Самодельные поводки подписаны ником игрока, материалом и прочностью.
    Тип и длину читаем только из характеристик того же предмета."""
    for m in _MATERIAL.finditer(text):
        material = m[1].lower().replace("ё", "е")
        if material.startswith(("ней", "ny")):
            name = "Нейлон"
        elif material.startswith(("плет", "braid")):
            name = "Плетёный шнур"
        else:
            name = "Флюорокарбон"
        weight = re.sub(r"\s+", "", m[2]).replace(".", ",").replace("З", "3").replace("з", "3")
        if not float(weight.replace(",", ".")):
            continue
        name += f" {weight} кг"
        prefix = text[text.rfind("\n", 0, m.start()) + 1:m.start()]
        tail = text[m.end():m.end() + 120].lstrip(" \r\n\tОO0ⓘ©")
        # Строка с названием приманки прерывает блок, её длина относится к ней.
        details = re.match(r"(?:(?:тип|type|туре|материал|material|длина|length)\b[^\n]*\n?){0,3}"
                           r"(?:\s*\d{1,3}(?:[.,]\d+)?\s*(?:см|cm|ст|м|m)\b)?", tail, re.I)[0]
        shock = _SHOCK.search(prefix) or _SHOCK.search(details)
        length = _LENGTH.search(re.sub(r"(?<=\d)[ОO](?=\s*(?:см|cm)\b)", "0", details))
        if length:
            unit = "см" if len(length[2]) == 2 else "м"
            name += f", {length[1].replace('.', ',')} {unit}"
        yield "shockleader" if shock else "leader", name


def catalog_rig(text, *, details=None, latin=""):
    """Читаем одно фото. Не объединяем разные удилища, катушки или разные фото."""
    if not is_rig_screen(text):
        return None
    fields = {}
    double_hook = False
    for reading in (text, latin):
        hooks = []
        for kind, name in _models(reading):
            if kind == "leader" and _SHOCK.search(name):
                kind = "shockleader"
            if kind == "hook":
                hooks.append(name)
            fields.setdefault(kind, {})[name] = None
        if len(hooks) == 2 and hooks[0] == hooks[1] and len(re.findall(r"(?im)^\s*(?:крючок|hook)\s*$", text)) >= 2:
            double_hook = True
    # Русский движок иногда обрезает суффикс STT-R или STT-HSR у T-Tech.
    reels = fields.get("reel", {})
    if any(name.startswith("Syberia T-Tech STT-") for name in reels):
        reels.pop("Syberia T-Tech", None)
    if any(len(fields.get(key, ())) > 1 for key in ("rod", "reel")):
        return None
    for kind, name in _leaders(text):
        fields.setdefault(kind, {})[name] = None
    kit = {k: next(iter(names)) for k, names in fields.items() if len(names) == 1}
    if len(fields.get("hook", ())) == 2:
        # У морской оснастки есть второй крючок. Сохраняем обе модели в порядке на фото.
        kit["hook"] = " + ".join(fields["hook"])
    elif double_hook and "hook" in kit:
        kit["hook"] = " + ".join([kit["hook"]] * 2)
    if "rod" not in kit:
        if ("reel" not in kit and "line" in kit and "hook" in kit
                and re.search(r"^\s*Маховое\s*$", text, re.I | re.M)):
            return {**kit, "type": "Маховое"}
        # При прокрутке заголовок порой обрезан. Нужна хотя бы пара катушка + леска.
        return kit if "reel" in kit and "line" in kit else None
    if len(kit) < 2 and not any(k in (details or {}) for k in ("bait", "lure", "feeder", "float", "sinker")):
        return None
    kit["name"] = kit.pop("rod")
    if kit["name"] in _poles():
        if "reel" in kit:
            return None
        kit["type"] = "Маховое"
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
                    text, rod = ocr.scan(img)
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
                if not rod and is_rig_screen(text):
                    rec.setdefault("texts", []).append(text[:4000])   # перечитаем, когда разбор станет лучше
                time.sleep(PAUSE)
                if rod:
                    rod["photo"] = rec["checked"] - 1
                    match = re.search(r"/([0-9a-f]{64})\.(?:jpg|jpeg|png|webp)$", url)
                    if match:
                        rod["photoHash"] = match[1]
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
