//! Прочность основной лески из графы «Леска». В РР4 одинаковый номинал LB
//! у разных серий может означать разные пределы в килограммах.
use super::Row;
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

static LOAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d+(?:[.,]\d+)?)\s*(кг|kg|г|g|lbs?)\b").unwrap());

fn key(name: &str) -> String {
    name.to_ascii_lowercase()
        .replace(',', ".")
        .replace([' ', '-', '–', '—'], "")
}

// RF4Map, поле «Прочность» всех 103 серий в web/shop.json. Варианты
// цвета и длины объединены только при одинаковой нагрузке в граммах.
static CATALOG: LazyLock<HashMap<String, u32>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for row in include_str!("line_strength.tsv").lines() {
        let (name, value) = row.split_once('\t').unwrap();
        let grams = value.parse().unwrap();
        map.insert(key(name), grams);
        for brand in [
            "Express Fishing ",
            "Syberia ",
            "Simmons ",
            "Snake ",
            "Solid Materials ",
        ] {
            if let Some(short) = name.strip_prefix(brand) {
                map.entry(key(short))
                    .and_modify(|g| {
                        if *g != grams {
                            *g = 0
                        }
                    })
                    .or_insert(grams);
            }
        }
    }
    map
});

pub(in crate::ui) fn grams(text: &str) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    let mut result = None;
    for caps in LOAD.captures_iter(text) {
        let scale = match caps[2].to_lowercase().as_str() {
            "kg" | "кг" => 1000.,
            "g" | "г" => 1.,
            _ => {
                let name = key(&text[..caps.get(0)?.end()]);
                if let Some(&known) = CATALOG.get(&name) {
                    if known == 0 || result.is_some_and(|g| g != known) {
                        return None;
                    }
                    result = Some(known);
                }
                continue;
            }
        };
        let mass = caps[1].replace(',', ".").parse::<f64>().ok()? * scale;
        if !(1.0..=1_000_000.0).contains(&mass) {
            return None;
        }
        let value = mass.round() as u32;
        if result.is_some_and(|g| g != value) {
            return None;
        }
        result = Some(value);
    }
    result
}

impl Row {
    pub fn line_at_most(&self, limit: u32) -> bool {
        let line = self.field(13).trim();
        if let Some(g) = grams(line) {
            return g <= limit;
        }
        // Если вручную введён только номинал LB, порог должны проходить
        // все серии с этой маркировкой. Точную прочность в окне не выдумываем.
        if !line.to_ascii_lowercase().ends_with("lb") {
            return false;
        }
        let rating = key(line);
        if rating
            .strip_suffix("lb")
            .is_none_or(|n| n.parse::<f64>().is_err())
        {
            return false;
        }
        let mut found = false;
        for (k, g) in CATALOG.iter() {
            if let Some(prefix) = k.strip_suffix(&rating)
                && prefix.ends_with(|c: char| c.is_alphabetic())
            {
                if *g == 0 || *g > limit {
                    return false;
                }
                found = true;
            }
        }
        found
    }
}

pub(super) fn label(text: &str) -> String {
    if let Some(g) = grams(text)
        && text.to_ascii_lowercase().contains("lb")
    {
        let kg = (g as f64 / 1000.).to_string().replace('.', ",");
        return format!("Леска · {text} · {kg} кг");
    }
    format!("Леска · {text}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn game_load_not_nominal_pounds() {
        assert_eq!(grams("Simmons ExtraSilk - 22LB HK XL"), Some(10200));
        assert_eq!(grams("Syberia Hybrid - 22LB 350M Green"), Some(10000));
        assert_eq!(grams("Super Line - 1.5lb"), Some(700));
        assert_eq!(grams("Express Fishing Super Line - 3lb"), Some(1500));
        assert_eq!(grams("Флюорокарбон 1,5 кг"), Some(1500));
        assert_eq!(grams("700 г"), Some(700));
        assert_eq!(grams("3 кг / 8 кг"), None);
        assert_eq!(grams("22LB"), None);
        assert_eq!(grams("0.12 мм"), None);
        let lines = include_str!("../../../tools/FishPointCatch/equipment.tsv")
            .lines()
            .filter_map(|s| s.strip_prefix("line\t"));
        for item in lines {
            assert!(grams(item).is_some(), "{item}");
        }
    }
}
