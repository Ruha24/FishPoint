//! Заказы из общей публикации. Локальный таймер не запускает сбор на сайте.
use super::{
    ACCENT, Action, DAY, Db, GOLD, MUTED, View, arr, bold, card, colors, fish_img, fish_key,
    gradient, norm, s,
};
use chrono::Utc;
use egui::{Color32, ComboBox, RichText, ScrollArea, Ui, vec2};
use regex::Regex;
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

const SORTS: [(&str, &str); 4] = [
    ("price", "По награде ↑"),
    ("unit", "За рыбу ↓"),
    ("time", "Сначала срочные"),
    ("fresh", "Сначала со свежими точками"),
];
const DELAY_MS: i64 = 75 * 60 * 1000;

fn short_name(name: &str) -> String {
    let name = norm(name);
    let name = name.trim();
    let short = ["оз. ", "р. ", "м. ", "озеро ", "река "]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(name)
        .trim_start();
    short
        .strip_suffix(" оз.")
        .map_or_else(|| short.to_owned(), |s| format!("{s} озеро"))
}

fn unit_price(details: &str, price: f64) -> Option<f64> {
    static COUNT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^\s*([0-9]+)\s*(?:шт\.?)?\s*(?:·|$)").unwrap());
    let count = COUNT.captures(details)?[1].parse::<u64>().ok()?;
    (count > 0 && price.is_finite()).then(|| price / count as f64)
}

fn timer(seconds: i64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn msk(ms: i64) -> String {
    super::msk(ms, "%d.%m %H:%M МСК")
}

fn deadline(cafe: &Value, now: i64, local: i64) -> (String, Color32) {
    let at = cafe["sharedAt"].as_i64().unwrap_or_default();
    let warning = if !s(&cafe["syncError"]).is_empty() {
        Some("Ошибка обновления")
    } else if at > 0 && now - at >= DELAY_MS {
        Some("Сбор задерживается")
    } else {
        None
    };
    if let Some(message) = warning {
        return (
            if at > 0 {
                format!("{message} · {}", msk(at))
            } else {
                message.into()
            },
            GOLD,
        );
    }
    // refreshAt уже учитывает поправку серверного времени GitHub.
    let Some(next) = cafe["refreshAt"].as_i64() else {
        return (String::new(), MUTED);
    };
    if next <= local {
        return ("Ожидаем сбор".into(), MUTED);
    }
    let estimate = if cafe["nextEstimate"] == true {
        "≈ "
    } else {
        ""
    };
    (
        format!("До сбора {estimate}{}", timer((next - local + 999) / 1000)),
        ACCENT,
    )
}

#[derive(Clone, Copy, Default)]
struct Grounds {
    count: usize,
    fresh: usize,
    latest: i64,
}

fn grounds(db: &Db, slug: &str, key: &str, now: i64) -> Grounds {
    let mut result = Grounds::default();
    for (si, posts) in db.grounds.get(key).into_iter().flatten() {
        let spot = &db.spots[*si];
        if spot["waterbody"] == slug
            && let Some(&first) = posts.first()
        {
            let latest = spot["posts"][first]["_ts"].as_i64().unwrap_or_default();
            result.latest = result.latest.max(latest);
            result.count += 1;
            if latest >= now - 7 * DAY {
                result.fresh += 1;
            }
        }
    }
    result
}

struct Order<'a> {
    fish: &'a str,
    details: &'a str,
    cost: &'a str,
    price: f64,
    unit: Option<f64>,
    expires: i64,
    grounds: Grounds,
}

struct Group<'a> {
    name: &'a str,
    slug: &'a str,
    level: u64,
    capacity: usize,
    orders: Vec<Order<'a>>,
    active: usize,
}

fn sort_orders(orders: &mut [Order<'_>], sort: &str, now: i64) {
    orders.sort_by(|x, y| {
        let price = x.price.total_cmp(&y.price);
        if sort == "price" {
            return price;
        }
        (x.expires <= now)
            .cmp(&(y.expires <= now))
            .then_with(|| match sort {
                "unit" => y.unit.unwrap_or(-1.0).total_cmp(&x.unit.unwrap_or(-1.0)),
                "time" => x.expires.cmp(&y.expires),
                "fresh" => y
                    .grounds
                    .fresh
                    .cmp(&x.grounds.fresh)
                    .then(y.grounds.latest.cmp(&x.grounds.latest)),
                _ => price,
            })
            .then(price)
    });
}

fn groups<'a>(
    db: &'a Db,
    cafe: &'a Value,
    filters: &Value,
    slug: &str,
    now: i64,
) -> Vec<Group<'a>> {
    let mut out = Vec::new();
    let level = filters["level"]
        .as_u64()
        .or_else(|| s(&filters["level"]).parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(u64::MAX);
    let selected = arr(&filters["fish"])
        .iter()
        .map(|f| fish_key(s(f)))
        .collect::<Vec<_>>();
    let query = norm(s(&filters["q"]).trim());
    let waters: HashMap<_, _> = db
        .waters
        .iter()
        .enumerate()
        .map(|(i, w)| (short_name(s(&w["name"])), (i, w)))
        .collect();
    // Заказы доступны и до первой загрузки базы точек.
    let selected_water =
        !slug.is_empty() && slug != "bear" && db.waters.iter().any(|w| w["slug"] == slug);
    for g in arr(&cafe["groups"]) {
        let name = s(&g["name"]);
        let short = short_name(name);
        if matches!(short.as_str(), "медвежье" | "штрафной пруд") {
            continue;
        }
        let (index, lake) = waters
            .get(&short)
            .copied()
            .unwrap_or((usize::MAX, &Value::Null));
        let water = s(&lake["slug"]);
        let min = lake["level"].as_u64().unwrap_or_default();
        if min > level || (selected_water && slug != water) {
            continue;
        }
        let all = arr(&g["orders"]);
        let mut group = Group {
            name,
            slug: water,
            level: min,
            capacity: all.len(),
            orders: Vec::new(),
            active: 0,
        };
        let mut by_species = HashMap::new();
        for raw in all {
            let expires = raw["expires"].as_i64().unwrap_or_default();
            let expired = expires <= now;
            // Сохраняем исходный ряд при задержке. Поиск учитывает только активные заказы.
            if expired && (!selected.is_empty() || !query.is_empty()) {
                continue;
            }
            let source = s(&raw["fish"]);
            let key = fish_key(source);
            if !selected.is_empty() && !selected.contains(&key) {
                continue;
            }
            let fish = db.names.get(&key).map(String::as_str).unwrap_or(source);
            let details = s(&raw["details"]);
            if !query.is_empty()
                && !norm(&format!("{name} {fish} {source} {details}")).contains(&query)
            {
                continue;
            }
            let cost = s(&raw["price"]);
            let price = cost
                .split_whitespace()
                .collect::<String>()
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .unwrap_or(f64::INFINITY);
            let stats = if water.is_empty() {
                Grounds::default()
            } else {
                *by_species
                    .entry(key)
                    .or_insert_with_key(|k| grounds(db, water, k, now))
            };
            group.orders.push(Order {
                fish,
                details,
                cost,
                price,
                unit: unit_price(details, price),
                expires,
                grounds: stats,
            });
            if !expired {
                group.active += 1;
            }
        }
        if !group.orders.is_empty() {
            sort_orders(&mut group.orders, s(&filters["cafeSort"]), now);
            out.push((index, group));
        }
    }
    out.sort_by_key(|(index, _)| *index);
    out.into_iter().map(|(_, group)| group).collect()
}

/// Для каждого фильтра учитываем остальные условия и все его собственные
/// варианты. Водоём, выбранный сейчас, не обнуляет счётчики соседних водоёмов.
pub(super) fn counts(
    db: &Db,
    cafe: &Value,
    filters: &Value,
    water: &str,
    now: i64,
) -> (HashMap<String, usize>, HashMap<String, usize>) {
    let mut by_water = HashMap::new();
    let mut by_fish = HashMap::new();
    let selected = arr(&filters["fish"])
        .iter()
        .map(|f| fish_key(s(f)))
        .collect::<Vec<_>>();
    let common = serde_json::json!({"level":filters["level"],"q":filters["q"]});
    for group in groups(db, cafe, &common, "", now) {
        for order in group.orders.into_iter().filter(|o| o.expires > now) {
            if water.is_empty() || group.slug == water {
                *by_fish.entry(order.fish.to_owned()).or_default() += 1;
            }
            if !group.slug.is_empty()
                && (selected.is_empty() || selected.contains(&fish_key(order.fish)))
            {
                *by_water.entry(group.slug.to_owned()).or_default() += 1;
            }
        }
    }
    (by_water, by_fish)
}

fn order_card(ui: &mut Ui, order: &Order<'_>, slug: &str, v: &mut View<'_>) {
    let remaining = order.expires.saturating_sub(v.now);
    let expired = remaining <= 0;
    let c = colors(ui);
    card(ui)
        .inner_margin(7)
        .fill(c.bg)
        .corner_radius(10)
        .show(ui, |ui| {
            if expired {
                ui.multiply_opacity(0.65);
            }
            ui.spacing_mut().item_spacing = vec2(4., 3.);
            ui.spacing_mut().interact_size.y = 17.;
            ui.spacing_mut().button_padding = vec2(4., 4.);
            ui.vertical_centered(|ui| {
                let width = ui.available_width();
                let compact = !v.water.is_empty() && ui.ctx().screen_rect().height() < 860.;
                let h = if compact {
                    54.
                } else {
                    (width * 0.52).clamp(54., 114.)
                };
                let (r, _) = ui.allocate_exact_size(vec2(width, h), egui::Sense::hover());
                if ui.is_rect_visible(r) {
                    if !slug.is_empty() {
                        let lake = r.expand2(vec2(4., 3.));
                        v.images
                            .draw(ui, &format!("waterbodies/{slug}.webp"), lake, true);
                        gradient(ui, lake, c.bg.gamma_multiply(0.60), c.bg);
                    }
                    v.images.draw(ui, &fish_img(order.fish), r, false);
                }
                let name_size = (width * 0.105).clamp(13., 17.);
                let mut job = egui::text::LayoutJob::simple(
                    order.fish.into(),
                    bold(ui, name_size),
                    c.text,
                    width,
                );
                job.halign = egui::Align::Center;
                job.wrap.max_rows = 2;
                let name = ui.painter().layout_job(job);
                let (r, res) = ui.allocate_exact_size(
                    vec2(width, (name_size * 2.85).ceil()),
                    egui::Sense::hover(),
                );
                ui.painter()
                    .galley(r.center() - vec2(0., name.size().y * 0.5), name, c.text);
                res.on_hover_text(order.fish);
                let seconds = (remaining / 1000).max(1);
                let (r, resp) = ui.allocate_exact_size(vec2(width, 26.), egui::Sense::hover());
                let fg = if expired {
                    c.muted
                } else if seconds < 600 {
                    c.water
                } else {
                    c.accent
                };
                let pill = egui::Rect::from_center_size(r.center(), vec2(90., 26.));
                ui.painter()
                    .hline(r.x_range(), r.center().y, egui::Stroke::new(1_f32, c.line));
                ui.painter().rect(
                    pill,
                    13,
                    c.raised,
                    egui::Stroke::new(1_f32, fg.gamma_multiply(0.6)),
                    egui::StrokeKind::Inside,
                );
                let center = pill.left_center() + vec2(16., 0.);
                let st = egui::Stroke::new(1.3_f32, fg);
                ui.painter().circle_stroke(center, 5., st);
                ui.painter()
                    .line_segment([center, center - vec2(0., 3.5)], st);
                ui.painter()
                    .line_segment([center, center + vec2(2.5, 1.5)], st);
                let label = if expired {
                    "Истёк".into()
                } else {
                    timer(seconds)
                };
                ui.painter().text(
                    r.center() + vec2(9., 0.),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::monospace(15.),
                    fg,
                );
                if !expired {
                    resp.on_hover_text(format!(
                        "Осталось {} мин {} с реального времени",
                        seconds / 60,
                        seconds % 60
                    ));
                }
                let start = ui.cursor().min.y;
                if let Some((count, mass)) = order.details.split_once('·') {
                    for (title, value) in [("Количество", count), ("Масса", mass)] {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().interact_size.y = 15.;
                            ui.label(RichText::new(title).color(c.muted).size(12.));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new(value.trim()).size(12.5))
                                            .wrap(),
                                    );
                                },
                            );
                        });
                    }
                } else {
                    ui.label(if order.details.is_empty() {
                        "Условия не указаны"
                    } else {
                        order.details
                    });
                }
                ui.add_space((start + 40. - ui.cursor().min.y).max(0.));
                ui.separator();
                let price = format!("{} серебра", order.cost);
                ui.label(
                    RichText::new(price)
                        .font(bold(ui, if width < 140. { 13. } else { 15. }))
                        .color(c.accent),
                );
                if let Some(unit) = order.unit {
                    ui.label(
                        RichText::new(format!("{unit:.2} / шт.").replacen('.', ",", 1))
                            .size(12.)
                            .color(c.muted),
                    );
                }
                if !expired && !slug.is_empty() {
                    let fresh = order.grounds.fresh;
                    let title = if fresh > 0 {
                        format!("Где ловить · {fresh}")
                    } else {
                        "Где ловить".into()
                    };
                    let hint = format!(
                        "Точек с координатами — {}. Из них с постами за неделю — {fresh}.",
                        order.grounds.count
                    );
                    if ui
                        .add_sized(
                            [width, 28.],
                            egui::Button::new(
                                RichText::new(title)
                                    .size(if width < 135. { 12. } else { 13. })
                                    .color(c.water),
                            ),
                        )
                        .on_hover_text(hint)
                        .clicked()
                    {
                        v.action = Action::Grounds(slug.to_owned(), order.fish.to_owned());
                    }
                }
            });
        });
}

fn columns(width: f32, capacity: usize, single: bool) -> usize {
    if !single && width >= capacity as f32 * 128. {
        return capacity;
    }
    ((width / 158.0) as usize).clamp(1, capacity.div_ceil(2).max(1))
}

#[derive(Default)]
pub(super) struct Orders<'a> {
    groups: Vec<Group<'a>>,
    sort: usize,
}

// Счётчик в шапке и прокручиваемый список используют одну выборку за кадр.
pub(super) fn header<'a>(ui: &mut Ui, v: &mut View<'a>) -> Orders<'a> {
    ui.spacing_mut().interact_size.y = 34.;
    ui.spacing_mut().item_spacing.x = 9.;
    let selected_sort = s(&v.user["filters"]["cafeSort"]);
    let mut sort = SORTS
        .iter()
        .position(|(key, _)| *key == selected_sort)
        .unwrap_or(0);
    let old = sort;
    ui.horizontal_wrapped(|ui| {
        ui.heading("Заказы кафе");
        ComboBox::from_id_salt("cafe-sort")
            .width(260.0)
            .selected_text(SORTS[sort].1)
            .show_ui(ui, |ui| {
                for (i, (_, label)) in SORTS.iter().enumerate() {
                    ui.selectable_value(&mut sort, i, *label);
                }
            });
        if sort != old {
            v.user["filters"]["cafeSort"] = SORTS[sort].0.into();
            v.dirty = true;
        }
        let groups = groups(v.db, v.cafe, &v.user["filters"], v.water, v.now);
        if !groups.is_empty() {
            let count: usize = groups.iter().map(|g| g.active).sum();
            let text =
                RichText::new(format!("Действующих заказов · {count}")).color(colors(ui).muted);
            ui.add(egui::Label::new(text).extend());
        }
        let (label, color) = deadline(v.cafe, v.now, Utc::now().timestamp_millis());
        if !label.is_empty() {
            let stamp = msk(v.cafe["sharedAt"].as_i64().unwrap_or_default());
            let hint = format!(
                "Заказы от {stamp}. Следующий сбор ожидается через час после запуска предыдущего."
            );
            let c = colors(ui);
            let fg = if color == ACCENT {
                c.accent
            } else if color == MUTED {
                c.muted
            } else {
                color
            };
            ui.add(egui::Label::new(RichText::new(label).color(fg)).extend())
                .on_hover_text(hint);
        }
        Orders { groups, sort }
    })
    .inner
}

pub(super) fn show(ui: &mut Ui, v: &mut View<'_>, orders: Orders<'_>) {
    let Orders { groups, sort } = orders;
    let filters = &v.user["filters"];
    if groups.is_empty() {
        let text = if !s(&filters["q"]).is_empty()
            || !arr(&filters["fish"]).is_empty()
            || !s(&filters["level"]).is_empty()
        {
            "По выбранным фильтрам заказов нет."
        } else if !v.water.is_empty() {
            "Для этого водоёма пока нет заказов."
        } else {
            "Ожидаем обновления общей базы кафе."
        };
        ui.colored_label(colors(ui).muted, text);
        return;
    }
    let salt = ("cafe", v.page, sort, s(&filters["q"]).to_owned());
    ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for g in groups {
                ui.add_space(5.0);
                let c = colors(ui);
                card(ui)
                    .inner_margin(8)
                    .fill(c.panel.gamma_multiply(0.80))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .corner_radius(6)
                            .fill(c.raised)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    let (r, _) = ui
                                        .allocate_exact_size(vec2(48., 34.), egui::Sense::hover());
                                    if !g.slug.is_empty() {
                                        v.images.draw(
                                            ui,
                                            &format!("waterbodies/{}.webp", g.slug),
                                            r,
                                            true,
                                        );
                                    }
                                    ui.label(
                                        RichText::new(g.name)
                                            .size(19.0)
                                            .color(colors(ui).text)
                                            .strong(),
                                    );
                                    if g.level > 0 {
                                        ui.colored_label(
                                            colors(ui).accent,
                                            format!("{} ур.", g.level),
                                        );
                                    }
                                    ui.colored_label(
                                        colors(ui).muted,
                                        format!("Активно {} из {}", g.active, g.capacity),
                                    );
                                });
                            });
                        let capacity = if matches!(g.slug, "losinoe" | "norway") {
                            8
                        } else {
                            10
                        };
                        let n = columns(
                            ui.available_width(),
                            capacity.max(g.capacity),
                            !v.water.is_empty(),
                        );
                        ui.spacing_mut().item_spacing = vec2(6., 6.);
                        for row in g.orders.chunks(n) {
                            ui.columns(n, |cols| {
                                for (col, order) in cols.iter_mut().zip(row) {
                                    order_card(col, order, g.slug, v);
                                }
                            });
                        }
                    });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> (Db, Value, Value, i64) {
        let db=Db::from_json(json!({
            "waterbodies":[{"name":"Янтарное","slug":"amber","level":26},{"name":"Куори","slug":"kuori","level":16}],
            "spots":[
                {"waterbody":"amber","coord":"12:34","posts":[{"species":["Щука"],"date":"2026-01-03T00:00:00Z"}]},
                {"waterbody":"kuori","coord":"2:34","posts":[{"species":["Линь"],"date":"2026-01-05T00:00:00Z"}]},
                {"waterbody":"amber","coord":"1:24","posts":[{"species":["Линь Квольсдорфский"],"date":"2026-01-04T00:00:00Z"}]},
                {"waterbody":"amber","coord":"1:2","map":{"fx":-0.1,"fy":0.3},"posts":[{"species":["Линь"],"date":"2026-01-05T00:00:00Z"}]}
            ]
        })).unwrap();
        let now = DateTime::parse_from_rfc3339("2026-01-10T00:00:00Z")
            .unwrap()
            .timestamp_millis();
        let cafe = json!({"groups":[
            {"name":"оз. Янтарное","orders":[
                {"fish":"Линь","details":"3 шт · от 30 г","price":"42,03","expires":now+9000},
                {"fish":"Щука обыкновенная","details":"1 шт · от 3 кг","price":"30","expires":now+33000},
                {"fish":"Щука","details":"1 шт","price":"21","expires":now}
            ]},
            {"name":"оз. Куори","orders":[{"fish":"Щука","details":"1 шт","price":"100","expires":now+600}]},
            {"name":"Штрафной пруд","orders":[{"fish":"Сазан","price":"10","expires":now+1}]}
        ]});
        (db, cafe, json!({"cafeSort":"price"}), now)
    }

    use chrono::DateTime;

    #[test]
    fn filtering_includes_exact_species_and_active_orders_only() {
        let (db, cafe, mut filters, now) = sample();
        assert_eq!(short_name("Ладожское оз."), short_name("Ладожское озеро"));
        assert_eq!(short_name("р. Яма"), short_name("Яма"));
        let all = groups(&db, &cafe, &filters, "", now);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].slug, "kuori");
        assert_eq!(all[1].orders.len(), 3);
        assert_eq!(all[1].active, 2);
        assert_eq!(all[1].orders[0].cost, "21");
        filters["fish"] = json!(["Щука"]);
        let (waters, fish) = counts(&db, &cafe, &filters, "amber", now);
        assert_eq!(waters["amber"], 1);
        assert_eq!(waters["kuori"], 1);
        assert_eq!(fish["Линь"], 1);
        assert_eq!(fish["Щука обыкновенная"], 1);
        let pike = groups(&db, &cafe, &filters, "amber", now);
        assert_eq!(pike[0].orders.len(), 1);
        assert_eq!(pike[0].orders[0].grounds.fresh, 1);
        filters["level"] = json!("16");
        assert!(groups(&db, &cafe, &filters, "amber", now).is_empty());
        filters["level"] = json!("");
        filters["fish"] = json!([]);
        filters["q"] = json!("линь");
        let tench = groups(&db, &cafe, &filters, "", now);
        assert_eq!(tench[0].orders[0].grounds.count, 0);
    }

    #[test]
    fn unit_price_sort_and_timer() {
        let (db, cafe, mut filters, now) = sample();
        for (sort, price) in [("time", "42,03"), ("fresh", "30"), ("unit", "30")] {
            filters["cafeSort"] = json!(sort);
            let list = groups(&db, &cafe, &filters, "amber", now);
            assert_eq!(list[0].orders[0].cost, price);
            assert_eq!(list[0].orders[2].expires, now);
        }
        assert_eq!(unit_price("3 шт. · от 400 г", 42.03), Some(14.01));
        assert_eq!(unit_price("от 300 г", 42.03), None);
        assert_eq!(unit_price("0 шт", 42.03), None);
        let state = json!({"sharedAt":now,"refreshAt":now+600_000,"nextEstimate":true});
        assert_eq!(deadline(&state, now, now).0, "До сбора ≈ 10:00");
        assert_eq!(
            deadline(&state, now + 600_000, now + 600_000).0,
            "Ожидаем сбор"
        );
        assert!(
            deadline(&state, now + DELAY_MS, now + DELAY_MS)
                .0
                .starts_with("Сбор задерживается")
        );
        assert_eq!(columns(1370., 10, false), 10);
        assert_eq!(columns(1200., 10, false), 5);
        assert_eq!(columns(1200.0, 10, true), 5);
        assert_eq!(columns(1200.0, 8, true), 4);
        assert_eq!(columns(420.0, 10, true), 2);
    }
}
