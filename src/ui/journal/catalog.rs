//! Справочники работают без сети. Сохраняем название модели, чтобы обновления
//! ассортимента не меняли уже записанные сборки.
use super::{LazyLock, Value, norm, text};
use std::collections::BTreeMap;

type Catalog = BTreeMap<String, Vec<String>>;

pub(super) fn choices(kind: &str) -> &'static [String] {
    static CATALOG: LazyLock<Catalog> = LazyLock::new(build);
    CATALOG.get(kind).map(Vec::as_slice).unwrap_or_default()
}

fn build() -> Catalog {
    let mut list = Catalog::new();
    let mut add = |kind: &str, name: &str| {
        let name = name.trim();
        if !name.is_empty() {
            list.entry(kind.into()).or_default().push(name.into());
        }
    };
    let products: Value = serde_json::from_slice(crate::web("ingredients.json").unwrap()).unwrap();
    for (group, items) in products.as_object().unwrap() {
        for (name, row) in items.as_object().unwrap() {
            let kind = match group.as_str() {
                "boilie" if norm(name).contains("pop") => "popup",
                "boilie" if norm(name).contains("soluble") => "soluble",
                k => k,
            };
            let brand = text(&row[0]);
            let label = if brand.is_empty() || brand == "Nature" {
                name.clone()
            } else {
                format!("{name} · {brand}")
            };
            add(kind, &label);
            if kind == "soluble" {
                add("boilie", &label);
            }
        }
    }
    for (kind, name) in super::super::builds::component_names() {
        add(kind, name);
    }
    let rigs: Value = serde_json::from_slice(crate::web("rigs.json").unwrap()).unwrap();
    for row in rigs.as_object().unwrap().values() {
        for kind in [
            "sinker",
            "feeder",
            "float",
            "lure",
            "bell",
            "quivertip",
            "shockleader",
            "leader",
            "extras",
        ] {
            add(kind, text(&row[kind]));
            for item in super::arr(&row[kind]) {
                add(kind, text(item));
            }
        }
        for bait in text(&row["bait"]).split(" + ") {
            if norm(bait).contains("филе") {
                add("fillet", bait);
            }
        }
    }
    for fish in [
        "Ёрш",
        "Голец сибирский-усач",
        "Гольян озерный",
        "Густера",
        "Карась золотой",
        "Карась серебряный",
        "Лягушка",
        "Минога",
        "Окунь",
        "Пескарь",
        "Пескарь сибирский",
        "Плотва обыкновенная",
        "Плотва сибирская",
        "Снеток",
        "Тюлька",
        "Уклейка",
    ] {
        add("live", fish);
    }
    for name in ["Опарыш", "Кастер"] {
        add("maggot", name);
    }
    for (series, colors) in [
        (
            "Craft Baits Zig Sticks",
            "Black Black/Green Black/Rose Black/Yellow Fluor Green Red Rose Yellow",
        ),
        (
            "Mad Mayers Zig Balls",
            "Black/Fluor Black/Green Black/Yellow Brown Green Orange Rose White Yellow",
        ),
        (
            "Old Pal Zig Bait",
            "Brown Cream Cream/Black Green Lime Lime/Black Orange Orange/Black Yellow Yellow/Black",
        ),
    ] {
        for color in colors.split_whitespace() {
            add("zig", &format!("{series} {color}"));
        }
    }
    for fish in ["Сайда", "Скумбрия", "Сельдь", "Треска"] {
        add("dead", fish);
        for size in ["Большое филе", "Маленькое филе", "Полоска филе"]
        {
            add("fillet", &format!("{size} - {fish}"));
        }
    }
    for bait in [
        "Мясо кальмара",
        "Червяк пескожил",
        "Креветка",
        "Мидия",
        "Крабовое мясо",
    ] {
        add("marine", bait);
    }
    for (from, to) in [("fillet", "marine"), ("marine", "side"), ("lure", "side")] {
        let choices = list.get(from).cloned().unwrap_or_default();
        list.entry(to.into()).or_default().extend(choices);
    }
    for values in list.values_mut() {
        values.sort_by_cached_key(|s| norm(s));
        values.dedup_by(|a, b| norm(a) == norm(b));
    }
    list
}
