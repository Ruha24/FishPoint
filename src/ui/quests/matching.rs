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
    pub missing: Vec<&'static str>,
}

#[derive(Default)]
pub(super) struct Matches {
    pub points: Vec<Point>,
    pub species: BTreeSet<String>,
    pub fresh: usize,
}

// Альтернативы допустимы только после строгой проверки снасти.
fn other_conditions(q: &Quest, p: &Value) -> bool {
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
    q.small
        && !q.gear_filter()
        && value(p, "method").is_empty()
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
        })
}

fn trophy(p: &Value) -> bool {
    arr(&p["flags"])
        .iter()
        .any(|f| matches!(s(f), "трофей" | "уникальная" | "редкий трофей"))
}

pub(super) fn find(
    db: &Db,
    q: &Quest,
    filter: &PointFilter,
    now: i64,
    excluded: &[Value],
    rigs: &Value,
) -> Matches {
    let mut result = Matches::default();
    let water = filter.place.as_str();
    let fish = filter.species.as_str();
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
        let mut first_missing = Vec::new();
        for (pi, p) in arr(&spot["posts"]).iter().enumerate() {
            let stamp = p["_ts"].as_i64().unwrap_or_default();
            if stamp <= 0 || stamp > now + 300_000 || (q.small && trophy(p)) {
                continue;
            }
            let mut candidates = arr(&p["species"])
                .iter()
                .map(s)
                .filter(|n| names.contains(n))
                .peekable();
            if candidates.peek().is_none() {
                continue;
            }
            let Some(missing) = filter.tackle.check(q, p, rigs) else {
                continue;
            };
            let mut found = false;
            for name in candidates {
                result.species.insert(name.to_owned());
                found |= fish.is_empty() || name == fish;
            }
            if !found {
                continue;
            }
            let other = other_conditions(q, p) || (q.trophy && !trophy(p));
            if ids.is_empty() && (!other || fallback.is_empty()) {
                first_missing = missing;
            }
            if other {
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
            missing: first_missing,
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
