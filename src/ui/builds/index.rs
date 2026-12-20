use super::{
    DAY, arr, fish_key, norm,
    rig::{self, Part},
    shop::{self, SLOTS},
    text,
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

pub(super) const LEAD: [&str; 5] = ["до 5 кг", "5–10 кг", "10–20 кг", "20–40 кг", "от 40 кг"];

fn leader_group(leader: &Part) -> &'static str {
    let value = format!("{} {}", leader.name, leader.note);
    let Some(kg) = re!(r"(?i)([\d]+(?:[.,]\d+)?)\s*кг")
        .captures(&value)
        .and_then(|c| c.get(1))
        .map_or(value.trim(), |m| m.as_str())
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|kg| kg.is_finite() && *kg >= 0.0)
    else {
        return "";
    };
    LEAD[[5., 10., 20., 40.].partition_point(|limit| *limit <= kg)]
}

fn method(rod: &Part, p: &Value) -> String {
    let title = shop::item(rod.id)
        .map(|item| item.rod_type.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| text(&p["rod"]["type"]));
    match title {
        "Маховое" => "Маховая ловля",
        "Матчевое" => "Матчевая ловля",
        "Болонское" => "Болонская ловля",
        "Карповое" => "Карповая ловля",
        "Джерковое" => "Джерковая ловля",
        "Кастинговое" => "Кастинг",
        "Пилкерное" => "Пилкерная ловля",
        "Морское донное" => "Морская донная ловля",
        "Сподовое" => "Сподовое удилище",
        "Маркерное" => "Маркерное удилище",
        "" => match rig::from_post(p, "method") {
            "" => "Вид ловли не указан",
            t => t,
        },
        t => t,
    }
    .into()
}

fn method_group(title: &str) -> &str {
    match title {
        "Фидер"
        | "Пикер"
        | "Карповая ловля"
        | "Сподовое удилище"
        | "Маркерное удилище"
        | "Доночная ловля"
        | "Донная ловля" => "Донка / фидер / карп",
        "Маховая ловля" | "Матчевая ловля" | "Болонская ловля" | "Поплавочная ловля" => {
            "Поплавок"
        }
        "Кастинг" | "Джерковая ловля" | "Троллинг" | "Спиннинговая ловля" => {
            "Спиннинг"
        }
        "Пилкерная ловля" | "Морская ловля в отвес" => {
            "Морская в отвес"
        }
        t => t,
    }
}

pub(super) struct Guide {
    pub id: String,
    pub stage: String,
    pub basis: String,
    pub fish: String,
}

pub(super) struct Build {
    pub water: String,
    pub key: String,
    pub title: String,
    pub level: u64,
    pub levels_known: bool,
    pub parts: [Part; 6],
    pub details: Vec<Part>,
    pub guide: Option<Guide>,
    pub post: Option<(usize, usize)>,
    pub photo: Option<usize>,
    pub date: i64,
    pub sum: u64,
    pub priced: usize,
    pub price: Option<u64>,
    pub search: String,
    pub facets: [String; 4],
}

fn levels(parts: &[Part; 6]) -> (u64, bool) {
    let [a, b] = [0, 1].map(|i| shop::item(parts[i].id).and_then(|item| item.level));
    (a.max(b).unwrap_or_default(), a.is_some() && b.is_some())
}

pub(super) fn quote(parts: &[Part; 6]) -> (u64, usize, Option<u64>) {
    let mut sum = 0;
    let mut priced = 0;
    let mut exact = true;
    for part in parts {
        if let Some(item) = shop::item(part.id) {
            priced += 1;
            sum += item.price;
        } else if !part.name.is_empty()
            || (part.unknown && part.kind != "line")
            || matches!(part.kind, "rod" | "reel")
        {
            exact = false;
        }
    }
    (sum, priced, exact.then_some(sum))
}

fn player(s: &Value, p: &Value, si: usize, pi: usize) -> Option<Build> {
    if !rig::has_pair(p) {
        return None;
    }
    let parts = rig::parts(p);
    let details = rig::details(p);
    let key = serde_json::to_string(
        &parts
            .iter()
            .chain(&details)
            .filter(|r| !r.name.is_empty())
            .map(|r| (r.kind, norm(&r.name), norm(&r.note)))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let title = method(&parts[0], p);
    let method = match rig::from_post(p, "method") {
        "" => title.as_str(),
        v => v,
    };
    let facets = [
        method_group(method).into(),
        parts[0].name.clone(),
        details
            .iter()
            .find(|r| r.kind == "rig")
            .map(|r| r.name.clone())
            .unwrap_or_default(),
        leader_group(&parts[3]).into(),
    ];
    let (level, levels_known) = levels(&parts);
    let (sum, priced, price) = quote(&parts);
    let coord = text(&s["coord"]);
    let mut fields = vec![
        text(&s["waterbodyName"]),
        text(&s["label"]),
        coord,
        text(&s["square"]),
        text(&p["comment"]),
        text(&p["rod"]["type"]),
    ];
    for list in ["species", "flags", "extra"] {
        fields.extend(arr(&p[list]).iter().map(text));
    }
    if let Some(values) = p["values"].as_object() {
        fields.extend(values.values().map(crate::ui::data::field));
    }
    fields.extend(parts.iter().chain(&details).map(|part| part.name.as_str()));
    let search = norm(&format!(
        "{} {} {}",
        fields.join(" "),
        coord.replace(':', "-"),
        coord.replace(':', " ")
    ));
    Some(Build {
        water: text(&s["waterbody"]).into(),
        key,
        title,
        level,
        levels_known,
        parts,
        details,
        guide: None,
        post: Some((si, pi)),
        photo: p["rod"]["photo"].as_u64().map(|v| v as usize),
        date: p["_ts"].as_i64().unwrap_or_default(),
        sum,
        priced,
        price,
        search,
        facets,
    })
}

pub(super) fn guides(water: &Value) -> Vec<Build> {
    static DATA: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_slice(crate::web("guides.json").expect("guides.json")).unwrap()
    });
    let slug = text(&water["slug"]);
    arr(&DATA["waters"][slug])
        .iter()
        .filter_map(|row| {
            let id = text(&row[0]);
            let reason = text(&row[1]);
            let kit = &DATA["kits"][id];
            let parts = SLOTS.map(|field| Part::guide(field, kit));
            if parts[0].name.is_empty() || parts[1].name.is_empty() {
                return None;
            }
            let (fish, basis) = match reason {
                "" => ("", "Водоём указан в гайде".to_owned()),
                "rod" => ("", "По удилищу из постов".to_owned()),
                "method" => ("", "По виду ловли".to_owned()),
                f => (f, format!("По рыбе · {f}")),
            };
            let stage = text(&kit["stage"]);
            let level = levels(&parts)
                .0
                .max(kit["level"].as_u64().unwrap_or_default());
            let title = text(&kit["title"]);
            let facets = [
                method_group(title).into(),
                parts[0].name.clone(),
                String::new(),
                String::new(),
            ];
            let search = norm(
                &[
                    text(&water["name"]),
                    "NEREST",
                    id,
                    title,
                    stage,
                    &parts[0].name,
                    &parts[1].name,
                    &parts[2].name,
                    text(&kit["rod"]),
                    text(&kit["reel"]),
                    text(&kit["line"]),
                    fish,
                ]
                .join(" "),
            );
            let (sum, priced, _) = quote(&parts);
            Some(Build {
                water: slug.into(),
                key: format!("guide/{slug}/{id}"),
                title: title.into(),
                level,
                levels_known: level > 0,
                parts,
                details: vec![],
                guide: Some(Guide {
                    id: id.into(),
                    stage: stage.into(),
                    basis,
                    fish: fish.into(),
                }),
                post: None,
                photo: None,
                date: 0,
                sum,
                priced,
                price: Some(shop::cents(&kit["price"])),
                search,
                facets,
            })
        })
        .collect()
}

pub(super) fn index(waters: &[Value], spots: &[Value], local: &Value) -> Vec<Build> {
    let mut list: Vec<_> = waters.iter().flat_map(guides).collect();
    for (si, s) in spots.iter().enumerate() {
        for (pi, post) in arr(&s["posts"]).iter().enumerate() {
            let best = rig::best_rig(post, local);
            if best.is_none() && rig::clean(rig::from_post(post, "rod")).is_empty() {
                continue;
            }
            let mut p = post.clone();
            p["rod"] = best.unwrap_or(Value::Null);
            if let Some(kit) = player(s, &p, si, pi) {
                list.push(kit);
            }
        }
    }
    list.sort_by_key(|b| std::cmp::Reverse(b.date));
    list
}

pub(super) fn budget(value: &str) -> Option<u64> {
    let raw = value.replace(char::is_whitespace, "").replace(',', ".");
    let price = raw.parse::<f64>().ok()?;
    if !price.is_finite()
        || !(0.01..=1.0e12).contains(&price)
        || raw.split_once('.').is_some_and(|(_, d)| d.len() > 2)
    {
        return None;
    }
    Some((price * 100.).round() as u64)
}

struct Filters<'a> {
    source: &'a str,
    level: u64,
    budget: Option<u64>,
    after: i64,
    fish: &'a [Value],
    flags: &'a [Value],
    countries: &'a [Value],
    tokens: Vec<String>,
}

impl<'a> Filters<'a> {
    fn new(f: &'a Value, now: i64) -> Self {
        let days = f["days"].as_i64().unwrap_or_default().clamp(0, 3650);
        Self {
            source: text(&f["buildSource"]),
            level: f["level"]
                .as_u64()
                .or_else(|| text(&f["level"]).parse().ok())
                .filter(|v| *v > 0)
                .unwrap_or(u64::MAX),
            budget: budget(text(&f["budget"])),
            after: if days > 0 { now - days * DAY } else { 0 },
            fish: arr(&f["fish"]),
            flags: arr(&f["flags"]),
            countries: arr(&f["countries"]),
            tokens: norm(text(&f["q"]))
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|v| !v.is_empty())
                .map(String::from)
                .collect(),
        }
    }
    fn passes(&self, build: &Build, spots: &[Value], notes: &Value) -> bool {
        if self.level < build.level
            || self
                .budget
                .is_some_and(|budget| build.price.is_none_or(|value| value > budget))
        {
            return false;
        }
        if let Some(guide) = &build.guide {
            return self.source != "posts"
                && (self.fish.is_empty()
                    || self
                        .fish
                        .iter()
                        .any(|f| fish_key(text(f)) == fish_key(&guide.fish)))
                && self.tokens.iter().all(|q| build.search.contains(q));
        }
        if self.source == "guide" || build.date < self.after {
            return false;
        }
        let Some((si, pi)) = build.post else {
            return false;
        };
        let s = &spots[si];
        let p = &s["posts"][pi];
        let country = match text(&p["country"]) {
            "" => "none",
            v => v,
        };
        let intersects = |filter: &[Value], field: &str| {
            filter.is_empty() || filter.iter().any(|f| arr(&p[field]).contains(f))
        };
        if !intersects(self.fish, "species")
            || !intersects(self.flags, "flags")
            || !self.countries.is_empty() && !self.countries.iter().any(|c| text(c) == country)
        {
            return false;
        }
        self.tokens.iter().all(|q| {
            build.search.contains(q) || norm(text(&notes[text(&s["id"])]["t"])).contains(q)
        })
    }
}

#[derive(Default)]
pub(super) struct Listing {
    pub totals: HashMap<String, usize>,
    pub tips: HashMap<String, usize>,
    pub groups: Vec<Vec<usize>>,
    pub choices: [Vec<(String, usize)>; 4],
}

pub(super) struct Query<'a> {
    pub waters: &'a [Value],
    pub spots: &'a [Value],
    pub user: &'a Value,
    pub now: i64,
    pub water: &'a str,
    pub facets: &'a [String; 4],
}

pub(super) fn list(all: &[Build], q: Query) -> Listing {
    let filter = Filters::new(&q.user["filters"], q.now);
    let mut listing = Listing::default();
    let allowed: HashSet<_> = q
        .waters
        .iter()
        .filter(|w| w["level"].as_u64().unwrap_or_default() <= filter.level)
        .map(|w| text(&w["slug"]))
        .collect();
    let mut groups = HashMap::<(&str, &str), Vec<usize>>::new();
    let mut choices: [HashMap<&str, HashSet<&str>>; 4] = Default::default();
    for (i, b) in all.iter().enumerate() {
        if !allowed.contains(b.water.as_str()) || !filter.passes(b, q.spots, &q.user["notes"]) {
            continue;
        }
        if b.water == q.water {
            let passes = |j: usize| q.facets[j].is_empty() || q.facets[j] == b.facets[j];
            for (j, options) in choices.iter_mut().enumerate() {
                if !b.facets[j].is_empty() && (0..4).all(|k| k == j || passes(k)) {
                    options.entry(&b.facets[j]).or_default().insert(&b.key);
                }
            }
            if !(0..4).all(passes) {
                continue;
            }
        }
        groups.entry((&b.water, &b.key)).or_default().push(i);
    }
    listing.choices = choices.map(|map| {
        let mut options: Vec<_> = map
            .into_iter()
            .map(|(key, set)| (key.to_owned(), set.len()))
            .collect();
        options.sort_by_key(|(name, n)| (std::cmp::Reverse(*n), name.clone()));
        options
    });
    listing.choices[3].sort_by_key(|(label, _)| LEAD.iter().position(|v| v == label));
    let mut by_title: HashMap<_, u64> = HashMap::new();
    for ((water, _), ids) in groups {
        let kit = &all[ids[0]];
        *listing.totals.entry(water.into()).or_default() += 1;
        if kit.guide.is_some() {
            *listing.tips.entry(water.into()).or_default() += 1;
        }
        if water != q.water {
            continue;
        }
        let price = kit.sort_price();
        by_title
            .entry((kit.guide.is_none(), &kit.title))
            .and_modify(|v| *v = (*v).min(price))
            .or_insert(price);
        listing.groups.push(ids);
    }
    listing.groups.sort_by_key(|ids| {
        let kit = &all[ids[0]];
        let method = (kit.guide.is_none(), &kit.title);
        (
            method.0,
            by_title[&method],
            &kit.title,
            kit.sort_price(),
            ids[0],
        )
    });
    listing
}

impl Build {
    fn sort_price(&self) -> u64 {
        self.price
            .unwrap_or(if self.priced > 0 { self.sum } else { u64::MAX })
    }
}
