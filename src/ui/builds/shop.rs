//! Цены отдельных компонентов RF4Map. Суммы хранятся в сотых долях серебра.
use super::{norm, text};
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

pub(super) const SLOTS: [(&str, &str); 6] = [
    ("rod", "Удилище"),
    ("reel", "Катушка"),
    ("line", "Леска"),
    ("leader", "Поводок"),
    ("leadcore", "Лидкор"),
    ("hook", "Крючок"),
];

pub(super) fn money(cents: u64) -> String {
    let integer = (cents / 100).to_string();
    let mut result = String::new();
    for (i, c) in integer.chars().enumerate() {
        if i != 0 && (integer.len() - i).is_multiple_of(3) {
            result.push('\u{a0}');
        }
        result.push(c);
    }
    if !cents.is_multiple_of(100) {
        result.push_str(&format!(",{:02}", cents % 100));
        if result.ends_with('0') {
            result.pop();
        }
    }
    result
}

pub(super) fn cents(price: &Value) -> u64 {
    (price.as_f64().unwrap_or_default() * 100.).round() as u64
}

pub(super) struct Item {
    pub name: String,
    pub price: u64,
    pub image: String,
    pub url: String,
    pub level: Option<u64>,
    pub rod_type: String,
    pub search: String,
    model: String,
}

pub(super) struct Shop {
    pub items: Vec<Item>,
    pub date: String,
    pub groups: HashMap<String, Vec<usize>>,
    // У одноимённых моделей с разными артикулами цена неопределённа.
    by_kind: HashMap<String, HashMap<String, Option<usize>>>,
}

pub(super) fn key(name: &str) -> String {
    let name = norm(name);
    let name = re!(r"\s*\(№\s*[\d/]+\)\s*$").replace(&name, "");
    re!(r"(\d),(\d)")
        .replace_all(&name, "$1.$2")
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '–'))
        .collect()
}

pub(super) static SHOP: LazyLock<Shop> = LazyLock::new(|| {
    let db: Value = serde_json::from_slice(crate::web("shop.json").expect("shop.json")).unwrap();
    let mut shop = Shop {
        items: Vec::new(),
        date: text(&db["date"])
            .split('-')
            .rev()
            .collect::<Vec<_>>()
            .join("."),
        groups: HashMap::new(),
        by_kind: HashMap::new(),
    };
    for series in db["series"].as_array().unwrap() {
        let (kind, slug, brand) = (text(&series[0]), text(&series[1]), text(&series[2]));
        let lookup = shop.by_kind.entry(kind.to_owned()).or_default();
        let choices = shop.groups.entry(kind.to_owned()).or_default();
        for (i, row) in series[3].as_array().unwrap().iter().enumerate() {
            let id = shop.items.len();
            let model = text(&row[0]);
            let name = format!("{brand} {model}");
            for label in [model, name.as_str()] {
                let entry = lookup.entry(key(label)).or_insert(Some(id));
                if *entry != Some(id) {
                    *entry = None;
                }
            }
            choices.push(id);
            shop.items.push(Item {
                search: norm(&name),
                name,
                price: cents(&row[1]),
                model: key(model),
                image: format!("/assets/gear/{}.webp", text(&row[2])),
                url: format!("https://rf4-map.ru/shops/fishing/{slug}"),
                level: db["levels"][slug][i].as_u64(),
                rod_type: text(&db["rodTypes"][slug]).into(),
            });
        }
    }
    shop
});

pub(super) fn lookup(kind: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let name = if kind == "line" {
        re!(r"(?i),\s*[\d.,]+\s*мм.*$").replace(name, "")
    } else {
        name.into()
    };
    let k = if kind == "hook" {
        let mut hooks = re!(r"\s+\+\s+").split(&name).map(key);
        let k = hooks.next()?;
        if hooks.any(|v| v != k) {
            return None;
        }
        k
    } else {
        key(&name)
    };
    SHOP.by_kind.get(kind)?.get(&k).copied().flatten()
}

pub(super) fn cheapest_line(name: &str) -> Option<usize> {
    let prefix = key(name);
    if !re!(r"\d+lb$").is_match(&prefix) {
        return None;
    }
    SHOP.groups["line"]
        .iter()
        .copied()
        .filter(|&i| SHOP.items[i].model.starts_with(&prefix))
        .min_by_key(|&i| SHOP.items[i].price)
}

pub(super) fn item(id: Option<usize>) -> Option<&'static Item> {
    id.and_then(|id| SHOP.items.get(id))
}
