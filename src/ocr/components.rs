//! Дополнительные компоненты одной уже опознанной оснастки.

use super::Kit;
use regex::RegexSet;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;

const RIGS: &[&str] = &[
    "Искусственная приманка",
    "Простая донная",
    "Классическая волосяная",
    "Глухая",
    "Классический Pop-up",
    "Пилкерная",
    "Матчевая",
    "Живцовая",
    "Сбирулино с приманкой",
    "Петлевая",
    "Скользящий поплавок",
    "Гигантский джиг с силиконом",
    "Джиговая",
    "Патерностер",
    "Инлайн",
    "Вэки",
    "Оснастка с джеркбейтом",
    "Болонская",
    "Обезьянка",
    "Джиг с приманкой",
    "Дропшот",
    "Отводной поводок",
    "Джиг с опушкой",
    "Донная морская с гремящим грузом",
    "Карповая волосяная",
    "Метод классический",
    "Донная с мёртвой рыбкой",
    "Гигантский джиг с рыбой",
    "Zig-Rig",
    "Джиг с филе",
    "Техасская",
    "Снеговик",
];

// Перечисляем допустимые форматы полностью, чтобы исключить ник и чат.
const MODELS: &[(&str, &str)] = &[
    (
        "bell",
        r"Express Fishing (?:Round Bell|Square Bell|Twin Bells?)\s*-\s*FA",
    ),
    ("bell", r"Westhill Horn\s?[BRGY]"),
    ("bell", r"Helen Van Zandt Twin Bell [BRGY]"),
    (
        "sinker",
        r"Helen Van Zandt (?:CL )?(?:Flat Pear|Square Pear|Pear|Rocket|Horizon|Trilob)\s*(?:Clay|Sand|Silt|Weed)\s*SW\s*\d{1,3}",
    ),
    (
        "sinker",
        r"(?:Westhill|Express Fishing|Simmons) (?:Frame|Pyramid|Pear|Shot)\s*Sinker(?: stick)?(?:\s*#\d{1,2})?",
    ),
    (
        "feeder",
        r"(?:Syberia Feeder [A-Z]{2,5}|Helen Van Zandt Helen Method M\d) \d{1,4}",
    ),
    (
        "float",
        r"Express Fishing Bob (?:(?:Lamp )?[A-Z]{2}|Original \dG(?: [A-Z]{2})?)",
    ),
    (
        "float",
        r"Syberia (?:RedWing|Invis|Styro(?: B\d)?) \d{1,2}(?:[.,]\d)?G",
    ),
    ("float", r"Simmons Classic Long \d(?:[.,]\d)?"),
    (
        "float",
        r"(?:Атаман (?:Лидер|Матч) -?\d{1,2}(?:[.,]\d)? LED|Поморь В[КС]-\d{1,2})",
    ),
    ("quivertip", r"[A-Z]{2,4} Quiver\s?tip \d[.,]\d"),
    (
        "bait",
        r"(?:Большое филе|Маленькое филе|Полоска филе)\s*-\s*(?:Сайда|Скумбрия|Сельдь|Треска)",
    ),
    (
        "extras",
        r"(?:WTA )?(?:Color Beads|Fire Tubes|Plastic Rattle) C-[A-Z]{3}",
    ),
    (
        "lure",
        r"(?:Ylin-Uistin Orig Popper|Blast Hopper|Handmade Balsa (?:Crank|Joined|Walker)) \d{1,3}[FS]?-[FS]?\d{3}",
    ),
    (
        "lure",
        r"(?:Zeiman Lurker|Zeiman Spiker|Sorvik Stor Fisk M|Kraken Jiggmeister DC|Jax Bond)\s?\d{2,3}(?:-\d{2,3})?",
    ),
    (
        "lure",
        r"(?:Texas Lures|Red Man Tackles|Heaven Creek|Kraken|Handmade|Blast|Kalmar Lures|Kiruuna) (?:[A-Za-z]{2,15} ){1,3}\d{1,3}(?:[.,/]\d+)?(?: ?oz|[FGS])?(?:\s*[- ]\s*\d{2,3})?",
    ),
    ("lure", r"(?:Handmade )?Поролоновая рыбка \d{3}"),
    ("lure", r"Red Man Tackles RealSquid\s*-\s*\d{2}\s*-\s*\d{2}"),
];

static PATTERNS: LazyLock<RegexSet> =
    LazyLock::new(|| RegexSet::new(MODELS.iter().map(|(_, p)| format!("(?i)^{p}$"))).unwrap());

static RIG_NAMES: LazyLock<HashMap<String, &str>> =
    LazyLock::new(|| RIGS.iter().map(|&name| (key(name), name)).collect());

type Matches = HashMap<String, Vec<(&'static str, String)>>;
static BAITS: LazyLock<Matches> = LazyLock::new(|| {
    let products: Value =
        serde_json::from_slice(crate::web("ingredients.json").expect("ingredients.json"))
            .expect("Встроенный каталог наживок");
    let mut result = Matches::new();
    for kind in ["bait", "corn", "boilie", "pellet", "dip"] {
        for (name, variant) in products[kind].as_object().unwrap() {
            let name = format!("{} {name}", variant[0].as_str().unwrap());
            result.entry(key(&name)).or_default().push((kind, name));
        }
    }
    result
});

fn key(line: &str) -> String {
    let name = re!(r"\s+[ОO0оⓘ]$")
        .replace(line.trim(), "")
        .to_lowercase()
        .replace('ё', "е");
    re!(r"[^a-zа-я0-9]")
        .replace_all(&name, "")
        .replace("рорир", "popup")
        .replace("popups", "popup")
        .replace("01dра1", "oldpal")
        .replace("01dpai", "oldpal")
        .replace("01dpal", "oldpal")
        .replace("не1епvanzandt", "helenvanzandt")
}

fn bait(key: &str, following: &str) -> Option<(&'static str, String)> {
    let matches = BAITS.get(key)?;
    let kind = [
        ("dip", re!(r"(?i)\bдип\b")),
        ("corn", re!(r"(?i)кукуруза")),
        ("boilie", re!(r"(?i)бойл")),
        ("pellet", re!(r"(?i)пеллет")),
    ]
    .into_iter()
    .find(|(_, pattern)| pattern.is_match(following))
    .map(|(k, _)| k);
    let mut variants = matches.iter().filter(|(k, _)| kind.is_none_or(|v| v == *k));
    let (k, name) = variants.next()?;
    if variants.next().is_some() {
        return None;
    }
    let suffix = match *k {
        "corn" => " (иск. кукуруза)",
        "boilie" => " (бойл)",
        "pellet" => " (пеллетс)",
        _ => "",
    };
    Some((
        if *k == "dip" { "dip" } else { "bait" },
        format!("{name}{suffix}"),
    ))
}

fn model(line: &str) -> Option<(&'static str, String)> {
    let s = re!(r"\s+[ОO0оⓘ]$").replace(line, "");
    let s = re!(r"([a-z])(I+)").replace_all(&s, |m: &regex::Captures| {
        format!("{}{}", &m[1], "l".repeat(m[2].len()))
    });
    let s = re!(r"I([a-z])").replace_all(&s, "l$1");
    let mut s = re!(r"(?i)^westh[il]{3}")
        .replace(&s, "Westhill")
        .into_owned();
    for (before, after) in [
        ("Не1еп Van Zandt", "Helen Van Zandt"),
        ("Реаг", "Pear"),
        ("С1ау", "Clay"),
        ("ВоЬ", "Bob"),
        ("Вен", "Bell"),
        ("0rig", "Orig"),
        ("Не1еп Method М", "Helen Method M"),
        ("Мап", "Man"),
        ("Tack1es", "Tackles"),
        ("Helen Method М", "Helen Method M"),
        ("Fisk М", "Fisk M"),
        ("lnvis", "Invis"),
        ("-FOO ", "-F00"),
        ("Веll", "Bell"),
        ("HandmadeBalsa Crank", "Handmade Balsa Crank "),
        ("stor Fisk", "Stor Fisk"),
        ("Handmade Вака ", "Handmade Balsa "),
        ("Balsa walker", "Balsa Walker"),
        ("Styro В", "Styro B"),
        ("Balsa Joined 805-", "Balsa Joined 80S-"),
        ("Veikko 259-", "Veikko 25g-"),
    ] {
        if s.contains(before) {
            s = s.replace(before, after);
        }
    }
    let s = re!(r"Horn В$").replace(&s, "Horn B");
    let s =
        re!(r"(?i)(Round|Square|Twin) bells?\s*-\s*FA$").replace(&s, |m: &regex::Captures| match m
            [1]
        .to_lowercase()
        .as_str()
        {
            "twin" => "Twin bells - FA",
            "square" => "Square bell - FA",
            _ => "Round bell - FA",
        });
    let s = re!(r"филе\s*-\s*").replace_all(&s, "филе - ");
    let s = re!(r"(?i)frame\s*sinker\s*#").replace_all(&s, "Frame sinker #");
    if re!(r"(?i)Nasty Worm \d{2,}").is_match(&s) {
        return None;
    }
    let index = PATTERNS.matches(&s).iter().next()?;
    let mut s = re!(r"(?i)^westhill horn *")
        .replace(&s, "Westhill Horn ")
        .into_owned();
    let first = s.chars().next()?;
    s.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    Some((MODELS[index].0, s))
}

pub(super) fn parse(text: &str) -> Kit {
    let lines: Vec<_> = text
        .lines()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut found: HashMap<&str, Vec<String>> = HashMap::new();
    for (i, line) in lines.iter().enumerate() {
        let next = lines.get(i + 1).map_or("", String::as_str);
        let key = key(line);
        if let Some(&name) = RIG_NAMES.get(&key) {
            found.entry("rig").or_default().push(name.to_owned());
        }
        if let Some(m) = re!(r"(?i)\bтест\s*[:.•-]?\s*(\d{1,3}(?:[,.]\d+)?)\s*(к?г)?\s*[-–—]\s*(\d{1,4}(?:[,.]\d+)?)\s*(к?г)\b").captures(line) {
            let unit = m.get(2).filter(|v| v.as_str() != &m[4]).map(|v| format!(" {}", v.as_str())).unwrap_or_default();
            found.entry("test").or_default().push(format!("{}{unit}–{} {}", &m[1], &m[3], &m[4]));
        }
        if line == "Грузило"
            && let Some(m) = re!(r"^Масса:\s*(\d+(?:[.,]\d+)?)\s*г\b").captures(next)
        {
            // У автогрузила поплавка OCR порой пропускает запятую (3,57 → 357).
            let weight = m[1].replace(',', ".").parse::<f64>().unwrap_or_default();
            if weight > 0.0 && weight <= 50.0 {
                found
                    .entry("sinker")
                    .or_default()
                    .push(format!("{} г", m[1].replace('.', ",")));
            }
        }
        if line.chars().count() <= 85
            && let Some((kind, name)) = bait(&key, next).or_else(|| model(line))
        {
            found.entry(kind).or_default().push(name);
        }
    }
    let mut result = Kit::new();
    for (kind, names) in found {
        let value = match kind {
            "extras" => {
                let mut unique = Vec::new();
                for name in names {
                    if !unique.contains(&name) {
                        unique.push(name);
                    }
                    if unique.len() == 6 {
                        break;
                    }
                }
                json!(unique)
            }
            "bait" | "lure" => Value::String(names[..names.len().min(6)].join(" + ")),
            _ if names.iter().all(|v| v == &names[0]) => Value::String(names[0].clone()),
            _ => continue,
        };
        result.insert(kind.to_owned(), value);
    }
    result
}
