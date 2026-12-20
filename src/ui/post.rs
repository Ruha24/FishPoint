//! Подробности одного поста. Снимки, условия и снасти берём из него же.

use super::{Action, GOLD, View, arr, builds, card, colors, data::value, msk, norm, s};
use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Key, Label, Layout, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, Vec2, vec2,
};
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

pub(super) fn media(post: &Value) -> Vec<String> {
    let mut list = Vec::new();
    for path in arr(&post["media"]).iter().filter_map(Value::as_str) {
        if !path.is_empty() && !list.iter().any(|key| key == path) {
            list.push(path.to_owned());
        }
    }
    list
}

fn location(spot: &Value) -> String {
    match (s(&spot["coord"]), s(&spot["label"])) {
        ("", "" | "unlocated") => "без координат".to_owned(),
        ("", label) if spot["isArea"] == true => format!("кв. {label}"),
        ("", label) => label.to_owned(),
        (coord, _) => coord.to_owned(),
    }
}

fn hours(p: &Value) -> String {
    let mut parts = Vec::new();
    for h in arr(&p["hours"]).iter().filter_map(Value::as_u64) {
        let part = match h {
            4..=9 => "утро",
            10..=16 => "день",
            17..=21 => "вечер",
            22..=23 | 0..=3 => "ночь",
            _ => continue,
        };
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts.join(", ")
}

fn field_name(key: &str) -> &str {
    match key {
        "clip" => "Клипса",
        "bite" => "Клёв",
        "method" => "Вид ловли",
        "square" => "Квадрат",
        "depth" => "Глубина",
        "speed" => "Скорость",
        "retrieve" => "Проводка",
        "cast" => "Заброс",
        "gametime" => "Время в игре",
        "temperature" => "Температура",
        "catchtime" => "Время поимки",
        "watertemp" => "Температура воды",
        "bait" => "Наживка",
        "dip" => "Дип",
        "lureset" => "Сборка приманок",
        "gbase" => "Основа",
        "gadd" => "Добавка",
        "gflavor" => "Ароматизатор",
        "hook" => "Крючок",
        "leader" => "Поводок",
        "rig" => "Оснастка",
        _ => key,
    }
}

fn human_value(p: &Value, key: &str) -> String {
    let text = value(p, key);
    if key == "clip" && text.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{text} м")
    } else {
        text.to_owned()
    }
}

pub(super) fn share_text(spot: &Value, p: &Value) -> String {
    let mut place = format!("📍 {} {}", s(&spot["waterbodyName"]), location(spot));
    let square = match value(p, "square") {
        "" => s(&spot["square"]),
        v => v,
    };
    if !s(&spot["coord"]).is_empty() && !square.is_empty() {
        place += &format!(" (кв. {square})");
    }
    let mut lines = vec![place];
    let fish = arr(&p["species"])
        .iter()
        .map(s)
        .take(5)
        .collect::<Vec<_>>()
        .join(", ");
    if !fish.is_empty() {
        lines.push(format!("🐟 {fish}"));
    }
    for (symbol, keys) in [
        ("📏", &["clip", "depth", "speed", "retrieve"][..]),
        (
            "🎣",
            &["method", "rig", "bait", "dip", "leader", "hook"][..],
        ),
    ] {
        let facts = keys
            .iter()
            .filter_map(|&key| {
                let text = human_value(p, key);
                if text.is_empty() {
                    None
                } else if key == "method" {
                    Some(text)
                } else {
                    Some(format!("{} {text}", field_name(key).to_lowercase()))
                }
            })
            .collect::<Vec<_>>();
        if !facts.is_empty() {
            lines.push(format!("{symbol} {}", facts.join(" · ")));
        }
    }
    let time = ["catchtime", "gametime"]
        .iter()
        .map(|k| value(p, k))
        .find(|x| !x.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| hours(p));
    if !time.is_empty() {
        lines.push(format!("⏰ {time}"));
    }
    lines.push(format!(
        "📅 пост от {}",
        msk(p["_ts"].as_i64().unwrap_or_default(), "%d.%m.%Y")
    ));
    lines.join("\n")
}

struct Product {
    brand: String,
    icon: String,
}
type Catalog = HashMap<String, HashMap<String, Option<Product>>>;

fn normalized(name: &str) -> String {
    static POP: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"pop[\s-]*ups?").unwrap());
    POP.replace_all(&norm(name), "popup")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn artificial_corn(lower: &str) -> bool {
    lower.contains("искусственная кукуруза") || lower.contains("иск. кукуруза")
}

fn ingredient(kind: &str, text: &str) -> Option<&'static Product> {
    static PRODUCTS: LazyLock<Catalog> = LazyLock::new(|| {
        let mut catalog = Catalog::new();
        let data: Value = serde_json::from_slice(crate::web("ingredients.json").unwrap()).unwrap();
        for (group, items) in data.as_object().unwrap() {
            let entries = catalog.entry(group.to_owned()).or_default();
            for (name, row) in items.as_object().unwrap() {
                let brand = s(&row[0]);
                let make = |label: &str| {
                    Some(Product {
                        brand: label.to_owned(),
                        icon: format!("/assets/gear/{}.webp", s(&row[1])),
                    })
                };
                entries.insert(format!("={name}"), make(brand));
                entries.insert(format!("={brand} {name}"), make(""));
                // Если замена ё на е сближает названия, требуем точное совпадение.
                entries
                    .entry(normalized(name))
                    .and_modify(|p| *p = None)
                    .or_insert_with(|| make(brand));
            }
        }
        catalog
    });
    let name = text.split('(').next()?.trim();
    let name = match (kind, norm(name).as_str()) {
        ("gbase", "семена льна") => "Семя льна",
        ("gbase", "семена подсолнуха") => "Семя подсолнуха",
        _ => name,
    };
    let key = normalized(name);
    let lookup = |group: &str| {
        let items = PRODUCTS.get(group)?;
        items
            .get(&format!("={name}"))
            .or_else(|| items.get(&key))?
            .as_ref()
    };
    if matches!(kind, "bait" | "gadd") {
        let t = norm(text);
        if artificial_corn(&t) {
            return lookup("corn");
        }
        if t.contains("кормовой пеллетс") {
            return lookup("gadd");
        }
        if t.contains("пеллетс") {
            return lookup("pellet");
        }
        if t.contains("бойл") || t.contains("дроблен") || key.contains("popup") {
            return lookup("boilie");
        }
        if kind == "gadd" && key == "червь" {
            return lookup("bait");
        }
        if lookup(kind).is_none() && key.ends_with(|c: char| c.is_ascii_digit()) {
            return lookup("boilie").xor(lookup("pellet"));
        }
    }
    lookup(kind)
}

// Несколько фирм выпускают кукурузу с одним вкусом. Без названия
// производителя показываем зёрна и вкус, не выбирая случайную упаковку.
fn corn_icon(p: &egui::Painter, rect: egui::Rect, strawberry: bool) {
    let at = |x, y| rect.min + vec2(x, y);
    let rgb = Color32::from_rgb;
    for (x, y) in [(12., 10.), (25., 14.), (8., 23.)] {
        let r = egui::Rect::from_min_size(at(x, y), vec2(12., 13.));
        p.rect_filled(r, 5, rgb(174, 85, 23));
        p.rect_filled(
            r.shrink2(vec2(0.7, 1.)).translate(vec2(0., -1.)),
            4,
            rgb(244, 164, 34),
        );
        p.rect_filled(
            r.shrink2(vec2(1.6, 2.8)).translate(vec2(0., -2.)),
            3,
            rgb(255, 215, 72),
        );
        p.line_segment(
            [at(x + 3., y + 3.), at(x + 6., y + 2.5)],
            Stroke::new(1.6_f32, rgb(255, 249, 183)),
        );
    }
    if strawberry {
        let berry = [
            (19., 27.),
            (21., 24.),
            (30., 24.),
            (33., 27.),
            (32., 32.),
            (28., 37.),
            (25., 37.),
            (20., 32.),
        ];
        p.add(egui::Shape::convex_polygon(
            berry.map(|(x, y)| at(x, y)).to_vec(),
            rgb(224, 52, 65),
            Stroke::new(1_f32, rgb(133, 34, 43)),
        ));
        for (x, y) in [(22., 29.), (26., 30.), (30., 29.), (25., 34.), (28., 33.)] {
            p.circle_filled(at(x, y), 0.9, rgb(255, 205, 126));
        }
        for (x, y) in [(20., 22.), (26., 20.), (32., 22.)] {
            p.add(egui::Shape::convex_polygon(
                vec![at(23., 25.), at(x, y), at(29., 26.)],
                rgb(103, 175, 71),
                Stroke::NONE,
            ));
        }
    }
}

fn ingredient_icon(ui: &mut Ui, v: &mut View, product: Option<&Product>, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(42.), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    p.rect_filled(rect, 7., colors(ui).bg);
    if product.is_some_and(|item| v.images.draw(ui, &item.icon, rect.shrink(2.), false)) {
        return;
    }
    let lower = norm(text);
    if artificial_corn(&lower) {
        corn_icon(p, rect, lower.contains("клубник"));
    } else {
        let stroke = Stroke::new(1.6_f32, colors(ui).muted);
        for offset in [vec2(-6., 4.), vec2(6., 4.), vec2(0., -6.)] {
            p.circle_stroke(rect.center() + offset, 4.5, stroke);
        }
    }
}

fn ingredients(ui: &mut Ui, v: &mut View, title: &str, items: &[(&str, String, bool)]) {
    if !items.iter().any(|(_, item, _)| !item.is_empty()) {
        return;
    }
    ui.separator();
    ui.strong(title);
    for (kind, raw, from_photo) in items {
        for line in raw.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let (variant, line) = line
                .split_once(':')
                .filter(|(k, _)| k.starts_with("Вариант "))
                .unwrap_or(("", line));
            for (n, item) in line
                .split(" + ")
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .enumerate()
            {
                let mut label = if variant.is_empty() {
                    field_name(kind).to_owned()
                } else {
                    variant.to_owned()
                };
                if variant.is_empty() && line.contains(" + ") {
                    label += &format!(" {}", n + 1);
                }
                let mut text = item.to_owned();
                if item.rfind('(') > item.rfind(')') {
                    text.push(')');
                }
                if item.matches('"').count() == 1 {
                    text.push('"');
                }
                let product = ingredient(kind, &text);
                if let Some(product) = product
                    && !product.brand.is_empty()
                {
                    label += &format!(" · {}", product.brand);
                }
                if *from_photo {
                    label += " · с фото";
                }
                ui.horizontal(|ui| {
                    ingredient_icon(ui, v, product, &text);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(
                            Label::new(RichText::new(label).small().color(colors(ui).muted)).wrap(),
                        );
                        ui.add(Label::new(text).wrap());
                    });
                });
            }
        }
    }
}

fn source(ui: &mut Ui, p: &Value) {
    let (label, host) = if p["source"] == "farmtrof" {
        ("ФармТроф", "rr4farmtrof.com")
    } else {
        ("RF4Map", "rf4-map.ru")
    };
    let href = s(&p["href"]);
    if reqwest::Url::parse(href)
        .is_ok_and(|url| url.scheme() == "https" && url.host_str() == Some(host))
    {
        ui.hyperlink_to(label, href);
    } else {
        ui.label(label);
    }
}

fn details(ui: &mut Ui, p: &Value) {
    let mut fields = Vec::new();
    for key in p["values"].as_object().into_iter().flat_map(|m| m.keys()) {
        if matches!(
            key.as_str(),
            "author"
                | "clip"
                | "bite"
                | "method"
                | "rod"
                | "reel"
                | "line"
                | "leadcore"
                | "leader"
                | "hook"
                | "type"
                | "rig"
                | "test"
                | "quivertip"
                | "float"
                | "sinker"
                | "feeder"
                | "bell"
                | "shockleader"
                | "lure"
                | "bait"
                | "lureset"
                | "dip"
                | "gbase"
                | "gadd"
                | "gflavor"
        ) {
            continue;
        }
        let text = value(p, key);
        if !text.is_empty() {
            fields.push((field_name(key), text.to_owned()));
        }
    }
    if p["hoursFrom"] == "comment" && !hours(p).is_empty() {
        fields.push(("По комментарию", hours(p)));
    }
    if !fields.is_empty() {
        ui.separator();
        ui.collapsing("Другие параметры ловли", |ui| {
            for (k, text) in fields {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(colors(ui).muted, k);
                    ui.add(Label::new(text).wrap());
                });
            }
        });
    }
}

fn info(ui: &mut Ui, v: &mut View, p: &Value, builds: &mut builds::Builds) {
    card(ui).fill(colors(ui).panel).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let fish = arr(&p["species"])
            .iter()
            .map(s)
            .collect::<Vec<_>>()
            .join(", ");
        ui.add(
            Label::new(
                RichText::new(if fish.is_empty() {
                    "Рыба не указана"
                } else {
                    &fish
                })
                .heading()
                .color(colors(ui).text),
            )
            .wrap(),
        );
        ui.horizontal_wrapped(|ui| {
            let stamp = msk(p["_ts"].as_i64().unwrap_or_default(), "%d.%m.%Y %H:%M МСК");
            for entry in [value(p, "author"), s(&p["countryName"]), &stamp] {
                if !entry.is_empty() {
                    ui.colored_label(colors(ui).muted, entry);
                }
            }
            source(ui, p);
            for flag in arr(&p["flags"]).iter().map(s) {
                if !matches!(
                    flag,
                    "фарм"
                        | "трофей"
                        | "квалификация"
                        | "уникальная"
                        | "разнорыбица"
                        | "задания"
                ) {
                    ui.colored_label(GOLD, flag);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for key in ["clip", "method", "bite"] {
                let text = human_value(p, key);
                if text.is_empty() {
                    continue;
                }
                egui::Frame::new()
                    .fill(colors(ui).bg)
                    .corner_radius(8)
                    .inner_margin(9)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(
                                RichText::new(field_name(key))
                                    .small()
                                    .color(colors(ui).muted),
                            );
                            ui.add(
                                Label::new(RichText::new(text).strong().color(colors(ui).accent))
                                    .wrap(),
                            );
                        });
                    });
            }
        });
        if !s(&p["comment"]).is_empty() {
            ui.add(Label::new(s(&p["comment"])).wrap());
        }
        for item in arr(&p["extra"]) {
            let text = item
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| item.to_string());
            ui.add(Label::new(text).wrap());
        }
        builds.post_gear(ui, v, p);
        let bait = builds::post_bait(p, v.rigs);
        ingredients(ui, v, "Наживка и дип", &bait);
        let mix = ["gbase", "gadd", "gflavor"].map(|k| (k, value(p, k).to_owned(), false));
        ingredients(ui, v, "Прикормка", &mix);
        details(ui, p);
    });
}

fn pictures(ui: &mut Ui, v: &mut View, photos: &[String], index: &mut usize, height: f32) {
    let many = photos.len() > 1;
    let width = ui.available_width();
    let key = &photos[*index];
    let (rect, frame) = ui.allocate_exact_size(
        vec2(width, (height - if many { 138.0 } else { 0.0 }).max(140.0)),
        Sense::click(),
    );
    ui.painter()
        .rect_filled(rect, 10.0, Color32::from_rgb(3, 10, 16));
    let visible = ui.is_rect_visible(rect);
    if visible && !v.images.draw(ui, key, rect.shrink(4.0), false) {
        let message = if v.images.failed(key) {
            "Снимок недоступен"
        } else {
            "Загружаем снимок…"
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            message,
            FontId::proportional(16.0),
            colors(ui).muted,
        );
    }
    if frame.clicked() {
        v.action = Action::Gallery(*index);
    }
    frame
        .on_hover_cursor(CursorIcon::ZoomIn)
        .on_hover_text("Открыть в полном разрешении");
    if !many {
        return;
    }
    let mut next = *index;
    let back = ui.input(|i| !i.modifiers.alt && i.key_pressed(Key::ArrowLeft));
    let forward = ui.input(|i| i.key_pressed(Key::ArrowRight));
    ui.horizontal_wrapped(|ui| {
        if ui.button("←").on_hover_text("Предыдущий кадр").clicked()
            || back && !ui.ctx().wants_keyboard_input()
        {
            next = (*index + photos.len() - 1) % photos.len();
        }
        ui.label(format!("{} / {}", *index + 1, photos.len()));
        if ui.button("→").on_hover_text("Следующий кадр").clicked()
            || forward && !ui.ctx().wants_keyboard_input()
        {
            next = (*index + 1) % photos.len();
        }
        if ui.button("Увеличить").clicked() {
            v.action = Action::Gallery(*index);
        }
    });
    let strip_width =
        photos.len() as f32 * (120. + ui.spacing().item_spacing.x) - ui.spacing().item_spacing.x;
    let inset = ((ui.available_width() - strip_width) * 0.5).max(0.);
    ScrollArea::horizontal()
        .id_salt(("post-photos", v.page))
        .max_height(88.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(inset);
                for (i, key) in photos.iter().enumerate() {
                    let (thumb, response) =
                        ui.allocate_exact_size(vec2(120.0, 74.0), Sense::click());
                    if ui.is_rect_visible(thumb) {
                        ui.painter().rect_filled(thumb, 7.0, colors(ui).panel);
                        v.images.draw(ui, key, thumb.shrink(4.), true);
                        if *index == i || response.hovered() {
                            let color = if *index == i {
                                colors(ui).accent
                            } else {
                                colors(ui).text
                            };
                            ui.painter().rect_stroke(
                                thumb,
                                7.0,
                                Stroke::new(2.0_f32, color),
                                StrokeKind::Inside,
                            );
                        }
                    }
                    if response.clicked() {
                        next = i;
                    }
                    if next == i && *index != i {
                        response.scroll_to_me(Some(Align::Center));
                    }
                }
            });
        });
    if *index != next {
        *index = next;
        ui.ctx().request_repaint();
    }
}

pub(super) fn post(
    ui: &mut Ui,
    v: &mut View,
    si: usize,
    pi: usize,
    index: &mut usize,
    builds: &mut builds::Builds,
) {
    let Some(spot) = v.db.spots.get(si) else {
        v.action = Action::Back;
        return;
    };
    let p = &spot["posts"][pi];
    let photos = media(p);
    *index = (*index).min(photos.len().saturating_sub(1));
    ui.horizontal_wrapped(|ui| {
        ui.heading(s(&spot["waterbodyName"]));
        ui.label(
            RichText::new(location(spot))
                .heading()
                .color(colors(ui).accent),
        );
        let coord = s(&spot["coord"]);
        if !coord.is_empty() && ui.button("Копировать координаты").clicked() {
            ui.ctx().copy_text(coord.to_owned());
            v.action = Action::Toast(format!("Скопировано {coord}"));
        }
        if ui
            .button("Поделиться")
            .on_hover_text("Скопировать пост для чата")
            .clicked()
        {
            ui.ctx().copy_text(share_text(spot, p));
            v.action = Action::Toast("Пост скопирован для чата".into());
        }
    });
    let size = ui.available_size();
    let page = v.page;
    let details = || {
        ScrollArea::vertical()
            .id_salt(("post-details", page))
            .auto_shrink([false, true])
    };
    if size.x >= 910.0 && size.y >= 330.0 && !photos.is_empty() {
        let side = (size.x * 0.36).clamp(390.0, 560.0);
        let album = size.x - side - ui.spacing().item_spacing.x;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(album, size.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(album);
                pictures(ui, v, &photos, index, size.y);
            });
            ui.allocate_ui_with_layout(vec2(side, size.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(side);
                details().show(ui, |ui| info(ui, v, p, builds));
            });
        });
    } else {
        details().show(ui, |ui| {
            if !photos.is_empty() {
                let height = (size.x * 0.6).min(size.y * 0.68).max(190.0)
                    + if photos.len() > 1 { 138.0 } else { 0.0 };
                pictures(ui, v, &photos, index, height);
            }
            info(ui, v, p, builds);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn corn_needs_a_brand_when_the_flavour_is_ambiguous() {
        let bait = "Клубника (искусственная кукуруза";
        assert!(artificial_corn(&norm(bait)));
        assert!(ingredient("bait", bait).is_none());
        let craft = ingredient("bait", &format!("Craft Baits {bait})")).unwrap();
        let old = ingredient("bait", "Old Pal Клубника (иск. кукуруза)").unwrap();
        assert_ne!(craft.icon, old.icon);
        assert_ne!(old.icon, ingredient("dip", "Клубника").unwrap().icon);
        assert!(craft.brand.is_empty() && old.brand.is_empty());
        assert_eq!(
            ingredient("bait", "Пряности (искусственная кукуруза)")
                .unwrap()
                .brand,
            "Old Pal"
        );
    }

    #[test]
    fn post_layout() {
        use crate::ui::{
            Images, configure,
            data::{Db, prepare_user},
        };
        let mut cases = Vec::new();
        if let Some(path) = std::env::var_os("FISHPOINT_TEST_DB") {
            let db: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            let all = arr(&db["spots"])
                .iter()
                .flat_map(|spot| arr(&spot["posts"]).iter().map(move |p| (spot, p)))
                .collect::<Vec<_>>();
            for kind in 0..6 {
                let (spot, post) = all
                    .iter()
                    .max_by_key(|(_, p)| match kind {
                        0 => p["values"].as_object().map_or(0, |m| m.len()),
                        1 => arr(&p["media"]).len(),
                        2 => s(&p["comment"]).len(),
                        3 => arr(&p["species"]).len(),
                        4 => p["rod"].as_object().map_or(0, |m| m.len()),
                        _ => {
                            if arr(&p["media"]).is_empty() {
                                s(&p["comment"]).len()
                            } else {
                                0
                            }
                        }
                    })
                    .unwrap();
                let mut spot = (*spot).clone();
                spot["posts"] = json!([post]);
                cases.push(spot);
            }
        } else {
            cases.push(json!({"waterbody":"amber","waterbodyName":"Янтарное","coord":"169:83","posts":[
                {"species":["Карп красный старвас - чешуйчатый"],"media":["first","second","third"],
                 "values":{"clip":{"text":"30"},"method":{"text":"Доночная ловля"},"bite":{"text":"днём"},
                    "gbase":{"text":"Молотая кукуруза"},"bait":{"text":"Мотыль"}}}
            ]}));
        }
        let db = Db::from_json(json!({"spots":cases,"waterbodies":[]})).unwrap();
        let mut images = Images::inert();
        let mut user = prepare_user(Value::Null);
        let mut builds = builds::Builds::default();
        let ctx = egui::Context::default();
        configure(&ctx);
        for (i, spot) in db.spots.iter().enumerate() {
            let mut view = View {
                theme: &Value::Null,
                db: &db,
                user: &mut user,
                images: &mut images,
                water: s(&spot["waterbody"]),
                dirty: false,
                now: 0,
                rigs: &Value::Null,
                cafe: &Value::Null,
                action: Action::None,
                revision: 0,
                page: i as u64,
            };
            for (w, h, dpi) in [
                (500., 356., 1.),
                (640., 500., 1.25),
                (920., 580., 1.5),
                (960., 600., 1.75),
                (1440., 800., 2.),
                (1920., 960., 1.),
            ] {
                let size = vec2(w, h);
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(dpi);
                let mut extent = Vec2::ZERO;
                let rendered = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        post(ui, &mut view, i, 0, &mut 0, &mut builds);
                        extent = ui.min_rect().size();
                    });
                });
                assert!(
                    extent.x <= w + 1.0 && extent.y <= h + 1.0,
                    "case {i} {size:?} {dpi} {extent:?}"
                );
                for shape in rendered.shapes {
                    if let egui::Shape::Text(text) = shape.shape {
                        // При правом выравнивании цены text.pos задаёт правый край.
                        let bounds = text.visual_bounding_rect();
                        assert!(
                            bounds.left() >= -2. && bounds.right() <= w + 2.,
                            "case {i} {size:?} {dpi} {:?} {bounds:?}",
                            text.galley.text()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn original_order_share_location_and_recipe() {
        let p = json!({"media":["first","second","first",null,""],"_ts":1797638400000i64,"species":["Линь"],
            "values":{"clip":{"text":"34"},"bait":{"text":"Кукуруза"},"catchtime":{"text":"08:45"}}});
        assert_eq!(media(&p), ["first", "second"]);
        let spot = json!({"coord":"60:112","square":"C5","waterbodyName":"Лосиное"});
        let chat = share_text(&spot, &p);
        for part in [
            "Лосиное 60:112 (кв. C5)",
            "Линь",
            "клипса 34 м",
            "наживка Кукуруза",
            "08:45",
        ] {
            assert!(chat.contains(part));
        }
        assert!(
            ingredient("gbase", "Молотая кукуруза")
                .unwrap()
                .icon
                .starts_with("/assets/gear/")
        );
        assert_ne!(
            ingredient("bait", "Пресноводный криль 25 (пеллетс)")
                .unwrap()
                .icon,
            ingredient("bait", "Лосось 20 (тонущий бойл)").unwrap().icon
        );
    }
}
