//! Распознавание одной фотографии из галереи. Снимки остаются в памяти.

use crate::winrt::{Apartment, wait};
use anyhow::{Result, ensure};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapDecoder, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    core::HSTRING,
};

macro_rules! re {
    ($pattern:literal) => {{
        static REGEX: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).unwrap());
        &*REGEX
    }};
}

mod catalog;
mod components;
#[cfg(test)]
mod tests;

pub struct Ocr {
    russian: OcrEngine,
    english: Option<OcrEngine>,
    _apartment: Apartment,
}

fn engine(language: &str) -> windows::core::Result<OcrEngine> {
    OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(language))?)
}

fn read(engine: &OcrEngine, bitmap: &SoftwareBitmap, deadline: Instant) -> Result<String> {
    let lines = wait(engine.RecognizeAsync(bitmap)?, deadline)?.Lines()?;
    let mut text = String::new();
    for i in 0..lines.Size()? {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(&lines.GetAt(i)?.Text()?.to_string_lossy());
    }
    Ok(text)
}

impl Ocr {
    pub fn new() -> Result<Self> {
        let apartment = Apartment::new()?;
        Ok(Self {
            russian: engine("ru")?,
            english: engine("en").ok(),
            _apartment: apartment,
        })
    }

    pub fn scan(&mut self, raw: &[u8]) -> Result<Option<Value>> {
        let deadline = Instant::now() + Duration::from_secs(15);
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(raw)?;
        ensure!(
            wait(writer.StoreAsync()?, deadline)? as usize == raw.len(),
            "Неполный снимок"
        );
        writer.DetachStream()?;
        stream.Seek(0)?;
        let decoder = wait(BitmapDecoder::CreateAsync(&stream)?, deadline)?;
        let max = OcrEngine::MaxImageDimension()?;
        ensure!(
            decoder.PixelWidth()? <= max && decoder.PixelHeight()? <= max,
            "Размер снимка превышает предел Windows OCR"
        );
        let bitmap = wait(decoder.GetSoftwareBitmapAsync()?, deadline)?;
        let text = read(&self.russian, &bitmap, deadline)?;
        if !is_rig_screen(&text) {
            return Ok(None);
        }
        // Артикулы из английского чтения относятся к тому же исходному кадру.
        let latin = self
            .english
            .as_ref()
            .and_then(|e| read(e, &bitmap, deadline).ok())
            .unwrap_or_default();
        Ok(read_rig(&text, &latin))
    }
}

fn is_rig_screen(text: &str) -> bool {
    re!(r"(?im)Разобрать|Сила фр|Квивертип|шпули|Оснастка собрана|Взять в руки|^\s*(?:оснастка\b|монтаж\b[^\n]*\s*измен|rig\b|disassemble\b)|\b(?:spool capacity|line capacity|max drag|фр\.?\s*тормоз|olta mak[iıl]neler[iıl])").is_match(text)
}

type Kit = Map<String, Value>;

fn read_rig(text: &str, latin: &str) -> Option<Value> {
    if !is_rig_screen(text) {
        return None;
    }
    let mut fields: HashMap<&str, Vec<String>> = HashMap::new();
    let mut double_hook = false;
    for reading in [text, latin] {
        let mut hooks = Vec::new();
        for (mut kind, name) in catalog::models(reading) {
            if kind == "leader" && catalog::is_shock(name) {
                kind = "shockleader";
            }
            if kind == "hook" {
                hooks.push(name);
            }
            let values = fields.entry(kind).or_default();
            if !values.iter().any(|v| v == name) {
                values.push(name.to_owned());
            }
        }
        if hooks.len() == 2
            && hooks[0] == hooks[1]
            && re!(r"(?im)^\s*(?:крючок|hook)\s*$").find_iter(text).count() >= 2
        {
            double_hook = true;
        }
    }
    // У T-Tech русский движок часто пропускает суффикс STT-R или STT-HSR.
    if let Some(reels) = fields.get_mut("reel")
        && reels.iter().any(|v| v.starts_with("Syberia T-Tech STT-"))
    {
        reels.retain(|v| v != "Syberia T-Tech");
    }
    if ["rod", "reel"]
        .iter()
        .any(|k| fields.get(k).is_some_and(|v| v.len() > 1))
    {
        return None;
    }
    for (kind, name) in catalog::leaders(text) {
        let values = fields.entry(kind).or_default();
        if !values.contains(&name) {
            values.push(name);
        }
    }
    let mut kit = Kit::new();
    for (kind, names) in fields {
        let value = match (kind, names.len()) {
            ("hook", 2) => names.join(" + "),
            ("hook", 1) if double_hook => format!("{0} + {0}", names[0]),
            (_, 1) => names.into_iter().next()?,
            _ => continue,
        };
        kit.insert(kind.to_owned(), Value::String(value));
    }
    let mut details = components::parse(text);
    if !latin.is_empty() {
        for (k, v) in components::parse(latin) {
            details.entry(k).or_insert(v);
        }
    }
    if let Some(rod) = kit.remove("rod") {
        if kit.is_empty()
            && !["bait", "lure", "feeder", "float", "sinker"]
                .iter()
                .any(|k| details.contains_key(*k))
        {
            return None;
        }
        if catalog::is_pole(rod.as_str()?) {
            if kit.contains_key("reel") {
                return None;
            }
            kit.insert("type".to_owned(), json!("Маховое"));
        }
        kit.insert("name".to_owned(), rod);
    } else if !kit.contains_key("reel")
        && kit.contains_key("line")
        && kit.contains_key("hook")
        && re!(r"(?im)^\s*Маховое\s*$").is_match(text)
    {
        kit.insert("type".to_owned(), json!("Маховое"));
    } else if !(kit.contains_key("reel") && kit.contains_key("line")) {
        return None;
    }
    kit.extend(details);
    Some(Value::Object(kit))
}
