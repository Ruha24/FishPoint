use super::{
    norm,
    shop::{self, SLOTS},
    text,
};
use serde_json::Value;
use std::{collections::HashSet, sync::LazyLock};

const DETAILS: [(&str, &str); 12] = [
    ("rig", "Оснастка"),
    ("test", "Тест"),
    ("quivertip", "Квивертип"),
    ("float", "Поплавок"),
    ("sinker", "Грузило"),
    ("feeder", "Кормушка"),
    ("bell", "Сигнализатор"),
    ("shockleader", "Шок-лидер"),
    ("lure", "Приманка"),
    ("bait", "Наживка"),
    ("lureset", "Сборка приманок"),
    ("dip", "Дип"),
];

fn unknown(s: &str) -> bool {
    re!(r"(?i)^(?:\?+|(?:см\.?\s*)?на (?:скрине|скриншоте|фото)|не указан[ао]?)[.!]?$").is_match(s)
}

pub(super) fn clean(s: &str) -> &str {
    let s = s.trim();
    if s.is_empty()
        || unknown(s)
        || re!(r"(?i)^(?:[-–—]+|нет|без катушки|не ставится)[.!]?$").is_match(s)
    {
        ""
    } else {
        s
    }
}

fn digest(url: &str) -> Option<&str> {
    let file = url.split(['?', '#']).next()?.rsplit_once('/')?.1;
    let (id, ext) = file.split_once('.')?;
    (id.len() == 64
        && id.bytes().all(|c| c.is_ascii_hexdigit())
        && !ext.is_empty()
        && ext.bytes().all(|c| c.is_ascii_alphabetic()))
    .then_some(id)
}

fn frame(p: &Value, rod: &Value) -> Option<usize> {
    let media = p["media"].as_array()?;
    let hash = text(&rod["photoHash"]);
    if !hash.is_empty() {
        return media
            .iter()
            .position(|v| digest(text(v)).is_some_and(|s| s.eq_ignore_ascii_case(hash)));
    }
    let index = usize::try_from(rod["photo"].as_u64()?).ok()?;
    media
        .get(index)
        .filter(|v| !text(v).is_empty())
        .map(|_| index)
}

pub(super) fn from_post<'a>(p: &'a Value, field: &str) -> &'a str {
    crate::ui::data::value(p, field)
}

/// В приоритете удилище и катушка с одного кадра, затем дополнение текстом
/// этого же поста. Не смешиваем два разных снимка и исключаем удалённые.
pub fn best_rig(p: &Value, local: &Value) -> Option<Value> {
    static RIGS: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_slice(crate::web("rigs.json").expect("rigs.json")).unwrap()
    });
    let mut best = None;
    let mut score = None;
    let mut consider = |rod: &Value, local_hash: Option<&str>, index: Option<usize>| {
        let Some(map) = rod.as_object() else { return };
        let hash = local_hash.unwrap_or_else(|| text(&rod["photoHash"]));
        if !hash.is_empty() && index.is_none() {
            return;
        }
        let name = !clean(text(&rod["name"])).is_empty();
        let reel = !clean(text(&rod["reel"])).is_empty();
        let pair = (name || !clean(from_post(p, "rod")).is_empty())
            && (reel || !clean(from_post(p, "reel")).is_empty());
        let parts = map
            .iter()
            .filter(|(k, v)| {
                !matches!(k.as_str(), "photo" | "photoHash" | "test" | "type")
                    && (v.as_array().is_some_and(|v| !v.is_empty()) || !clean(text(v)).is_empty())
            })
            .count();
        let rank = (if name && reel {
            100
        } else if pair {
            50
        } else {
            0
        }) + 2 * parts
            + usize::from(!hash.is_empty());
        if score.is_none_or(|old| rank > old) {
            let mut selected = rod.clone();
            if let Some(hash) = local_hash {
                selected["photoHash"] = hash.into();
            }
            if let Some(i) = index {
                selected["photo"] = i.into();
            } else {
                selected.as_object_mut().unwrap().remove("photo");
            }
            score = Some(rank);
            best = Some(selected);
        }
    };
    for rod in [&p["rod"], &RIGS[text(&p["id"])]] {
        if rod.is_object() {
            consider(rod, None, frame(p, rod));
        }
    }
    if local.as_object().is_some_and(|m| !m.is_empty()) {
        for (i, path) in p["media"].as_array().into_iter().flatten().enumerate() {
            if let Some(hash) = digest(text(path))
                && let Some(kit) = local.get(hash)
            {
                consider(kit, Some(hash), Some(i));
            }
        }
    }
    best
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Photo,
    Post,
    Guide,
}

#[derive(Clone)]
pub(super) struct Part {
    pub kind: &'static str,
    pub label: &'static str,
    pub name: String,
    pub note: String,
    pub source: Source,
    pub id: Option<usize>,
    pub minimum: bool,
    pub unknown: bool,
}

impl Part {
    pub fn guide((kind, label): (&'static str, &'static str), kit: &Value) -> Self {
        let name = clean(text(&kit[kind]));
        let mut id = shop::lookup(kind, name);
        let display = shop::item(id).map_or(name, |m| &m.name);
        let minimum = id.is_none() && kind == "line" && {
            id = shop::cheapest_line(name);
            id.is_some()
        };
        Self {
            kind,
            label,
            name: display.into(),
            note: String::new(),
            source: Source::Guide,
            id,
            minimum,
            unknown: false,
        }
    }

    fn read((kind, label): (&'static str, &'static str), p: &Value) -> Self {
        let raw = text(&p["rod"][if kind == "rod" { "name" } else { kind }]);
        let post = from_post(p, kind);
        let (scan, value) = (clean(raw), clean(post));
        let (name, source) = if scan.is_empty() {
            (value, Source::Post)
        } else {
            (scan, Source::Photo)
        };
        let mut note = String::new();
        if !scan.is_empty() && matches!(kind, "leader" | "shockleader") {
            let units = re!(r"(?i)\d\s*(?:кг|см)");
            if units.is_match(value) {
                if !units.is_match(scan) {
                    note = value.into();
                } else if !norm(scan).contains("см")
                    && shop::key(value)
                        .replace(',', "")
                        .starts_with(&shop::key(scan).replace(',', ""))
                    && let Some(length) = re!(r"(?i)\d+(?:[.,]\d+)?\s*см").find(value)
                {
                    note = length.as_str().into();
                }
            }
        }
        if kind == "hook" && !scan.is_empty() && value.contains(" + ") {
            let hooks: Vec<_> = re!(r"\s+\+\s+").split(value).map(shop::key).collect();
            if !hooks[0].is_empty()
                && hooks.iter().all(|hook| hook == &hooks[0])
                && shop::key(scan).ends_with(&hooks[0])
            {
                note = format!("{} шт.", hooks.len());
            }
        }
        let id = if SLOTS.iter().any(|slot| slot.0 == kind) {
            shop::lookup(kind, name)
        } else {
            None
        };
        Self {
            kind,
            label,
            name: name.into(),
            note,
            source,
            id,
            minimum: false,
            unknown: unknown(raw) || unknown(post),
        }
    }
}

fn same_lure(a: &str, b: &str) -> bool {
    let tidy = |s: &str| {
        re!(r"\s*[-–]\s*")
            .replace_all(
                &norm(&s.split_whitespace().collect::<Vec<_>>().join(" ")),
                "-",
            )
            .into_owned()
    };
    let (a, b) = (tidy(a), tidy(b));
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short == long
        || (re!(r"[a-zа-я]{2}").is_match(&short)
            && re!(r"\d").is_match(&short)
            && long.ends_with(&format!(" {short}")))
}

pub(super) fn parts(p: &Value) -> [Part; 6] {
    SLOTS.map(|field| Part::read(field, p))
}

pub(super) fn has_pair(p: &Value) -> bool {
    [("name", "rod"), ("reel", "reel")]
        .iter()
        .all(|&(key, field)| {
            !clean(text(&p["rod"][key])).is_empty() || !clean(from_post(p, field)).is_empty()
        })
}

pub(super) fn details(p: &Value) -> Vec<Part> {
    let mut rows: Vec<_> = DETAILS
        .into_iter()
        .map(|field| Part::read(field, p))
        .filter(|r| !r.name.is_empty())
        .collect();
    if let Some(lure) = rows
        .iter()
        .find(|r| r.kind == "lure")
        .map(|r| r.name.clone())
    {
        let split = re!(r"\s+\+\s+");
        for row in rows
            .iter_mut()
            .filter(|r| matches!(r.kind, "bait" | "lureset"))
        {
            row.name = split
                .split(&row.name)
                .filter(|name| !split.split(&lure).any(|l| same_lure(name, l)))
                .collect::<Vec<_>>()
                .join(" + ");
        }
    }
    rows.retain(|r| !r.name.is_empty());
    let mut seen: HashSet<_> = rows.iter().map(|r| norm(&r.name)).collect();
    for item in p["rod"]["extras"].as_array().into_iter().flatten() {
        let name = clean(text(item));
        if !name.is_empty() && seen.insert(norm(name)) {
            rows.push(Part {
                kind: "extras",
                label: "Ещё в сборке",
                name: name.into(),
                note: String::new(),
                source: Source::Photo,
                id: None,
                minimum: false,
                unknown: false,
            });
        }
    }
    rows
}
