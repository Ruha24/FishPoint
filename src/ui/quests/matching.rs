//! Оцениваем только отчёты по нужным видам на разрешённых водоёмах.
use super::*;
use crate::ui::data::{Activity, activity, valid_marker, value};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashSet};

pub(super) struct Point {
    pub si: usize,
    pub pi: usize,
    pub fish: String,
    pub activity: Activity,
    pub count: usize,
    pub other_gear: bool,
}

#[derive(Default)]
pub(super) struct Matches {
    pub points: Vec<Point>,
    pub species: BTreeSet<String>,
    pub fresh: usize,
}

// Отсеиваем до сбора видов и рейтинга. Иначе чужая снасть попадает
// в «Другие условия», а при пустом способе ловли — даже в основной список.
fn float_report(p: &Value, pole_only: bool) -> bool {
    let method = norm(value(p, "method"));
    let rig = norm(value(p, "rig"));
    let pole_method = matches!(method.as_str(), "мах" | "маховая ловля" | "маховое удилище");
    if !pole_method && !matches!(method.as_str(), "" | "поплавочная ловля") {
        return false;
    }
    // Упоминание маха в обсуждении точки с клипсой не подтверждает снасть автора.
    if method.is_empty() && rig.is_empty() && !value(p, "clip").is_empty() {
        return false;
    }
    let fixed = matches!(rig.as_str(), "глухая" | "глухая оснастка");
    let pole_rig = matches!(rig.as_str(), "мах" | "мах, скользящий поплавок");
    let sliding = rig == "скользящий поплавок";
    let other_float = matches!(
        rig.as_str(),
        "матчевая" | "болонская" | "карповая волосяная" | "живцовая поплавочная"
    ) || (rig == "живцовая" && method == "поплавочная ловля");
    if !(rig.is_empty() || fixed || pole_rig || sliding || other_float)
        || (pole_only && other_float)
    {
        return false;
    }
    let comment = norm(s(&p["comment"]));
    let mut pole = pole_method || pole_rig;
    for word in comment.split(|c: char| !c.is_alphabetic()) {
        if [
            "донк",
            "донн",
            "доноч",
            "фидер",
            "пикер",
            "патерностер",
            "спиннинг",
        ]
        .iter()
        .any(|prefix| word.starts_with(prefix))
            || (pole_only && (word.starts_with("болон") || word.starts_with("матч")))
        {
            return false;
        }
        pole |= matches!(word, "мах" | "маха" | "махом" | "махе" | "махи" | "махах")
            || word.starts_with("махов");
    }
    pole || fixed || (!pole_only && (!method.is_empty() || sliding || other_float))
}

// В постах часто есть только вид и наживка. Не приписываем такому
// сообщению подходящий вес, класс удилища или размер катушки.
fn different_gear(q: &Quest, p: &Value) -> bool {
    let method = value(p, "method");
    if q.method == "shore"
        && !matches!(
            method,
            "Доночная ловля" | "Донная ловля" | "Поплавочная ловля"
        )
        && !norm(s(&p["comment"])).contains("с берега")
    {
        return true;
    }
    if q.night {
        let hour = value(p, "gametime")
            .split_once(':')
            .and_then(|(h, _)| h.parse::<u8>().ok());
        if !matches!(hour, Some(23 | 0..=3))
            && value(p, "gametime") != "04:00"
            && !(hour.is_none() && value(p, "bite") == "ночью")
        {
            return true;
        }
    }
    let other = match q.method.as_str() {
        "spin" => !matches!(method, "" | "Спиннинговая ловля" | "Троллинг"),
        "bottom" => !matches!(method, "" | "Донная ловля" | "Доночная ловля"),
        _ => false,
    };
    let conflicts = |key: &str, rule: &str| {
        if rule.is_empty() {
            return false;
        }
        let field = norm(value(p, key));
        !rule.split('|').any(|word| field.contains(word))
    };
    other
        || conflicts("bait", &q.bait)
        || conflicts("rig", &q.rig)
        || (q.small
            && !q.float_fishing()
            && method.is_empty()
            && !arr(&p["species"]).iter().any(|f| {
                matches!(
                    s(f),
                    "Уклейка"
                        | "Пескарь обыкновенный"
                        | "Елец"
                        | "Ёрш"
                        | "Гольян"
                        | "Гольян озёрный"
                        | "Лягушка"
                        | "Ротан"
                        | "Доросома северная"
                )
            }))
}

fn trophy(p: &Value) -> bool {
    arr(&p["flags"])
        .iter()
        .any(|f| matches!(s(f), "трофей" | "уникальная" | "редкий трофей"))
}

pub(super) fn find(
    db: &Db,
    q: &Quest,
    water: &str,
    fish: &str,
    now: i64,
    excluded: &[Value],
) -> Matches {
    let mut result = Matches::default();
    let targets: HashSet<_> = q.fish.iter().map(|name| fish_key(name)).collect();
    let caught: HashSet<_> = excluded.iter().map(|name| fish_key(s(name))).collect();
    let names: HashSet<_> = db
        .names
        .iter()
        .filter(|(k, _)| (targets.is_empty() || targets.contains(*k)) && !caught.contains(*k))
        .map(|(_, n)| n.as_str())
        .collect();
    for (si, spot) in db.spots.iter().enumerate() {
        let slug = s(&spot["waterbody"]);
        if (!water.is_empty() && slug != water)
            || !q.allows(slug)
            || s(&spot["coord"]).is_empty()
            || (!spot["map"].is_null() && !valid_marker(spot))
        {
            continue;
        }
        let mut ids = Vec::new();
        let mut fallback = Vec::new();
        for (pi, p) in arr(&spot["posts"]).iter().enumerate() {
            let stamp = p["_ts"].as_i64().unwrap_or_default();
            if stamp <= 0 || stamp > now + 300_000 || (q.small && trophy(p)) {
                continue;
            }
            if q.method == "shore"
                && matches!(value(p, "method"), "Морская ловля в отвес" | "Троллинг")
            {
                continue;
            }
            if q.float_fishing() && !float_report(p, q.method == "pole") {
                continue;
            }
            let mut found = false;
            for name in arr(&p["species"])
                .iter()
                .map(s)
                .filter(|n| names.contains(n))
            {
                result.species.insert(name.to_owned());
                found |= fish.is_empty() || name == fish;
            }
            if !found {
                continue;
            }
            if different_gear(q, p) || (q.trophy && !trophy(p)) {
                fallback.push(pi);
            } else {
                ids.push(pi);
            }
        }
        // Даже на той же точке новые отчёты по другой снасти не должны
        // обновлять дату старого подходящего поста.
        let other_gear = ids.is_empty();
        if other_gear {
            ids = fallback
        }
        let Some(&pi) = ids.first() else { continue };
        let kinds = arr(&spot["posts"][pi]["species"])
            .iter()
            .map(s)
            .filter(|n| names.contains(n) && (fish.is_empty() || fish == *n))
            .collect::<Vec<_>>()
            .join(", ");
        let activity = activity(spot, &ids, now);
        if !other_gear && activity.recent > 0 {
            result.fresh += 1
        }
        result.points.push(Point {
            si,
            pi,
            fish: kinds,
            activity,
            count: ids.len(),
            other_gear,
        });
    }
    result.points.sort_by_key(|r| {
        (
            r.other_gear,
            r.activity.recent == 0,
            Reverse(r.activity.score),
            Reverse(r.activity.latest),
            r.si,
        )
    });
    result
}
