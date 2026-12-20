//! Поиск полного артикула. Неоднозначные ключи остаются в таблице с None,
//! чтобы повторное добавление того же артикула не снимало неоднозначность.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const PHOTO_REELS: &[&str] = &[
    "Syberia T-Tech",
    "Trident 2 TPC-R",
    "Trident 2 TPC-R-HS",
    "Trident Horizon 1000S",
    "Trident Mayor 3000S 9 Years",
    "Beluga Tagara 6000",
    "Beluga Venga 10000",
    "Reef Electro Raptor 20 Dragon Edition",
    "Reef Electro Raptor 40 Dragon Edition",
    "Beluga Chronica II 6000 LE-B",
    "Beluga Chronica II 6000 LE-G",
    "Sputnik Alfa Pro LP Acid",
    "Sputnik Alfa Pro LP Orange",
    "Sputnik Alfa Pro LP Red",
    "Sputnik Alfa Pro LP White",
    "Zeiman Minister CS SG60 Purple",
];

#[derive(Default)]
struct Catalog {
    items: HashMap<String, Option<(String, String)>>,
    poles: HashSet<String>,
    photo_reels: HashMap<String, &'static str>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let shop: Value = serde_json::from_slice(crate::web("shop.json").expect("shop.json"))
        .expect("Встроенный каталог снастей");
    let mut catalog = Catalog::default();
    for row in shop["series"].as_array().unwrap() {
        let kind = row[0].as_str().unwrap();
        let slug = row[1].as_str().unwrap();
        let brand = row[2].as_str().unwrap();
        for variant in row[3].as_array().unwrap() {
            let model = variant[0].as_str().unwrap();
            let name = format!("{brand} {model}");
            if kind == "rod" && shop["rodTypes"][slug] == "Маховое" {
                catalog.poles.insert(name.clone());
            }
            for label in [name.as_str(), model] {
                let item = (kind.to_owned(), name.clone());
                let entry = catalog
                    .items
                    .entry(key(label))
                    .or_insert_with(|| Some(item.clone()));
                if entry.as_ref() != Some(&item) {
                    *entry = None;
                }
            }
        }
    }
    for &name in PHOTO_REELS {
        catalog.photo_reels.insert(key(name), name);
    }
    catalog
});

pub(super) fn is_pole(name: &str) -> bool {
    CATALOG.poles.contains(name)
}

fn latin(c: char) -> char {
    match c {
        'А' => 'A',
        'В' => 'B',
        'Е' => 'E',
        'К' => 'K',
        'М' => 'M',
        'Н' => 'H',
        'О' => 'O',
        'Р' => 'P',
        'С' => 'C',
        'Т' => 'T',
        'Х' => 'X',
        'а' => 'a',
        'е' => 'e',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'у' => 'y',
        'х' => 'x',
        'і' => 'i',
        'І' => 'I',
        _ => c,
    }
}

fn glyph(c: char) -> char {
    match c {
        '0' => 'o',
        'i' | '1' => 'l',
        '5' => 's',
        '2' => 'z',
        '8' | 'в' | 'ь' => 'b',
        'к' => 'k',
        'м' | 'т' => 'm',
        'н' => 'h',
        'з' => '3',
        'б' => '6',
        _ => c,
    }
}

// Смешанная запись символов вроде «WesthiII», «М 140МН» и «Ве1ида».
// O/0 и I/l/1 сравниваются одинаково после вызова glyph().
fn normalize(word: &str, has_latin: bool) -> String {
    if has_latin && re!(r"^[АВЕКМНОРСТХаеорсухЗA-Za-z\d.\-]+$").is_match(word) {
        return word
            .chars()
            .map(latin)
            .collect::<String>()
            .replace('З', "3");
    }
    if word.contains('1')
        && !word.chars().any(|c| c.is_ascii_alphabetic())
        && re!(r"[а-яА-Я]{2}").is_match(word)
    {
        return re!(r"([а-яА-Я])1([а-я])")
            .replace_all(word, "${1}л$2")
            .into_owned();
    }
    word.to_owned()
}

fn key(s: &str) -> String {
    let s = re!(r"\s+[ОO0о]$").replace(s.trim(), "");
    let s = s.trim_matches([' ', '\'', '"', '•', '.', ',']);
    let has_latin = s.chars().any(|c| c.is_ascii_alphabetic());
    let words: Vec<_> = s
        .split_whitespace()
        .map(|word| normalize(word, has_latin))
        .collect();
    let mut s = words.join(" ");
    if let Some(first) = s.chars().next() {
        s.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    }
    let s: String = s.chars().map(latin).flat_map(char::to_lowercase).collect();
    let s = re!(r"be(?:[л!']ид|юд)a").replace_all(&s, "beluga");
    let s = re!(r"[тt]aдaгa").replace_all(&s, "tagara");
    let mut s = re!(r"[мm]eдa").replace_all(&s, "mega").into_owned();
    for (from, to) in [
        ("oпeдa rods", "onega rods"),
        ("ka тa ", "kama "),
        ("maдтa", "magma"),
        ("bjade", "blade"),
        ("1-eдacy", "legacy"),
        ("caтp", "carp"),
        ("caгp", "carp"),
        ("mecтa", "mechta"),
        ("mиддa", "mugga"),
        ("pигe", "pure"),
        ("moпo", "mono"),
        ("model oпe", "model one"),
        ("vvingate", "wingate"),
        ("ипe", "line"),
        ("syberia gdd", "syberia gold"),
        ("fishing ubra", "fishing libra"),
        ("orig'nal", "original"),
        ("wh'te", "white"),
        ("0ragon", "dragon"),
        ("pro [p", "pro lp"),
    ] {
        if s.contains(from) {
            s = s.replace(from, to);
        }
    }
    let s = re!(r"([o0][o0])t\b").replace_all(&s, "${1}m");
    let s = re!(r"(tagara|venga|bestia)\s*[пи](\s*\d)").replace_all(&s, "${1}ii$2");
    // Сохраняем 3.5 и 1/0, иначе рядом окажутся 35 LB и крючок №10.
    let chars: Vec<char> = s.replace(',', ".").chars().collect();
    let mut result = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let decimal = c == '.'
            && i > 0
            && matches!(chars[i - 1], '0'..='9' | 'o')
            && matches!(chars.get(i + 1), Some('0'..='9' | 'o'));
        if decimal || matches!(c, 'a'..='z' | 'а'..='я' | '0'..='9' | '/') {
            result.push(glyph(c));
        }
    }
    result
}

pub(super) fn models(text: &str) -> Vec<(&'static str, &'static str)> {
    let lines: Vec<_> = text
        .split(['\n', 'ⓘ', '©', '|'])
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect();
    let label = re!(
        r"(?i)^(?:удилище|катушка|леска|лидкор|поводок|крючок|rod|reel|line|leader|hook)\s*:\s*"
    );
    let keys: Vec<_> = lines
        .iter()
        .map(|line| key(&label.replace(line, "")))
        .collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < keys.len() {
        let mut next = i + 1;
        // Берём самый длинный артикул из одной, двух или трёх строк.
        for end in (i + 1..=keys.len().min(i + 3)).rev() {
            let key = keys[i..end].concat();
            if let Some(Some((kind, name))) = CATALOG.items.get(&key) {
                found.push((kind.as_str(), name.as_str()));
                next = end;
                break;
            }
            if let Some(&reel) = CATALOG.photo_reels.get(&key) {
                // Серия без цены требует подтверждения характеристиками катушки.
                let specs = lines[end..lines.len().min(end + 3)].join(" ");
                if re!(r"(?i)шпул|фр\.?\s*(?:тормоз|[:\d])|сила фр|spool capacity|line capacity|max\s*drag|size:\s*\d+[^/]{0,20}/\s*\d+\s*[mт]\b").is_match(&specs) {
                    found.push(("reel", reel));
                }
                next = end;
                break;
            }
        }
        i = next;
    }
    found
}

pub(super) fn is_shock(s: &str) -> bool {
    re!(r"(?i)\b(?:шок|shock)[\s‑–-]*(?:лидер|leader)\b").is_match(s)
}

pub(super) fn leaders(text: &str) -> Vec<(&'static str, String)> {
    let material = re!(
        r"(?i)(плет[её]ный\s+шнур|нейлон|флюорокарбон|braided [il]ine|ny[il]on|fluorocarbon)\s*([\dЗз]{1,3}(?:[.,]\s*\d{1,2})?)\s*(?:кг|kg|Кд)\b"
    );
    let mut found = Vec::new();
    for m in material.captures_iter(text) {
        let description = m[1].to_lowercase();
        let kind = if description.starts_with("ней") || description.starts_with("ny") {
            "Нейлон"
        } else if description.starts_with("плет") || description.starts_with("braid") {
            "Плетёный шнур"
        } else {
            "Флюорокарбон"
        };
        let weight = m[2]
            .replace(char::is_whitespace, "")
            .replace('.', ",")
            .replace(['З', 'з'], "3");
        if weight.replace(',', ".").parse::<f64>().unwrap_or_default() == 0.0 {
            continue;
        }
        let mut name = format!("{kind} {weight} кг");
        let range = m.get(0).unwrap().range();
        let prefix = text[..range.start].rsplit('\n').next().unwrap_or_default();
        let tail = text[range.end..].chars().take(120).collect::<String>();
        let tail = tail.trim_start_matches([' ', '\r', '\n', '\t', 'О', 'O', '0', 'ⓘ', '©']);
        // Длина следующей приманки к поводку не относится.
        let details = re!(r"(?i)^(?:(?:тип|type|туре|материал|material|длина|length)\b[^\n]*\n?){0,3}(?:\s*\d{1,3}(?:[.,]\d+)?\s*(?:см|cm|ст|м|m)\b)?").find(tail).unwrap().as_str();
        let key = if is_shock(prefix) || is_shock(details) {
            "shockleader"
        } else {
            "leader"
        };
        let details = re!(r"(\d)[ОO](\s*(?:см|cm)\b)").replace_all(details, "${1}0$2");
        if let Some(length) =
            re!(r"(?i)(?:длина|length)\s*[:.]\s*(\d{1,3}(?:[.,]\d+)?)\s*(см|cm|ст|м|m)\b")
                .captures(&details)
        {
            let unit = if length[2].chars().count() == 2 {
                "см"
            } else {
                "м"
            };
            name.push_str(&format!(", {} {unit}", length[1].replace('.', ",")));
        }
        found.push((key, name));
    }
    found
}

#[cfg(test)]
#[test]
fn photo_reels_require_adjacent_specs() {
    for name in PHOTO_REELS {
        let text = format!("Разобрать\nWingate FF130XH\n{name}");
        assert!(super::read_rig(&text, "").is_none());
        assert_eq!(
            super::read_rig(&format!("{text} О\nёмкость шпули:"), "").unwrap()["reel"],
            *name
        );
    }
}
