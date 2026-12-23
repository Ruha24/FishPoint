//! Сборки NEREST и игроков. Индекс пересчитывается только при смене базы
//! или результата OCR. Изменения в калькуляторе не меняют исходный комплект.
use super::{Action, DAY, GOLD, View, arr, bold, card, chrome, colors, fish_img, fish_key, norm};
use egui::{Color32, ComboBox, Frame, RichText, ScrollArea, Stroke, TextEdit, Ui, vec2};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

macro_rules! re {
    ($pattern:literal) => {{
        static REGEX: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).unwrap());
        &*REGEX
    }};
}

mod index;
mod preview;
mod rig;
mod shop;
#[cfg(test)]
mod tests;
use index::{Build, Listing, Query};
pub use rig::best_rig;
use rig::{Part, Source};
use shop::{SHOP, money};

pub(super) fn rod_type(name: &str) -> &'static str {
    shop::item(shop::lookup("rod", name)).map_or("", |item| item.rod_type.as_str())
}

pub(super) fn component_names() -> impl Iterator<Item = (&'static str, &'static str)> {
    SHOP.groups.iter().flat_map(|(kind, indices)| {
        indices
            .iter()
            .map(move |&i| (kind.as_str(), SHOP.items[i].name.as_str()))
    })
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cards {
    Inventory,
    Showcase,
    Classic,
}

impl Cards {
    fn read(v: &View) -> Self {
        match text(&v.theme["cards"]) {
            "showcase" => Self::Showcase,
            "classic" => Self::Classic,
            _ => Self::Inventory,
        }
    }

    fn columns(self, width: f32) -> usize {
        let (minimum, max) = match self {
            Self::Inventory => (342., 5),
            Self::Showcase => (430., 4),
            Self::Classic => (390., 4),
        };
        (((width - 12.) / minimum).floor() as usize).clamp(1, max)
    }

    fn frame(self, ui: &Ui) -> Frame {
        match self {
            Self::Inventory => card(ui).inner_margin(10).corner_radius(6),
            _ => card(ui),
        }
    }

    fn arrange(self, ui: &mut Ui) {
        ui.set_width(ui.available_width());
        if self == Self::Inventory {
            let spacing = ui.spacing_mut();
            spacing.item_spacing.y = 4.;
            spacing.interact_size.y = 26.;
            spacing.button_padding = vec2(10., 4.);
        }
    }
}

pub(super) fn post_bait(p: &Value, rigs: &Value) -> Vec<(&'static str, String, bool)> {
    let mut post = p.clone();
    post["rod"] = best_rig(p, rigs).unwrap_or(Value::Null);
    rig::details(&post)
        .into_iter()
        .filter(|part| matches!(part.kind, "bait" | "lureset" | "dip"))
        .map(|part| (part.kind, part.name, part.source == Source::Photo))
        .collect()
}

#[derive(Default)]
pub struct Builds {
    revision: Option<u64>,
    all: Vec<Build>,
    signature: String,
    listing: Listing,
    water: String,
    facets: [String; 4],
    calc: Option<Calculator>,
    open: Option<String>,
    shown: usize,
    budget: String,
    saved_budget: Option<String>,
}

impl Builds {
    /// При навигации фильтры вкладки сбрасываются, индекс базы остаётся.
    pub fn reset(&mut self) {
        *self = Self {
            all: std::mem::take(&mut self.all),
            revision: self.revision,
            ..Default::default()
        };
    }

    pub fn close_calc(&mut self) -> bool {
        self.calc.take().is_some()
    }

    pub fn back(&mut self) -> bool {
        self.close_calc() || self.open.take().is_some()
    }

    fn refresh(&mut self, v: &View) {
        if self.water != v.water {
            self.open = None;
            self.calc = None;
            self.facets = Default::default();
            self.water = v.water.into();
        }
        if self.revision != Some(v.revision) {
            self.all = index::index(&v.db.waters, &v.db.spots, v.rigs);
            self.revision = Some(v.revision);
            self.signature.clear();
        }
        let filters = &v.user["filters"];
        let notes = if text(&filters["q"]).is_empty() {
            &Value::Null
        } else {
            &v.user["notes"]
        };
        let minute = if filters["days"].as_i64().unwrap_or_default() > 0 {
            v.now / 60_000
        } else {
            0
        };
        let signature = format!(
            "{}|{}|{:?}|{}|{}",
            v.water, filters, self.facets, minute, notes
        );
        if self.signature == signature {
            return;
        }
        self.signature = signature;
        self.shown = 48;
        self.listing = index::list(
            &self.all,
            Query {
                waters: &v.db.waters,
                spots: &v.db.spots,
                user: v.user,
                now: v.now,
                water: v.water,
                facets: &self.facets,
            },
        );
    }

    pub fn counts(&mut self, v: &View) -> HashMap<String, usize> {
        self.refresh(v);
        self.listing.totals.clone()
    }
    pub fn counts_guides(&mut self, v: &View) -> HashMap<String, usize> {
        self.refresh(v);
        self.listing.tips.clone()
    }

    fn source(&mut self, ui: &mut Ui, v: &mut View, width: f32) {
        let keys = ["", "guide", "posts"];
        let source = &mut v.user["filters"]["buildSource"];
        let selected = keys.iter().position(|&key| key == text(source));
        if let Some(i) = chrome::segments(ui, &["Все", "NEREST", "Игроки"], selected, width)
        {
            *source = keys[i].into();
            self.facets = Default::default();
            v.dirty = true;
        }
    }

    fn options_row(&mut self, ui: &mut Ui, v: &mut View, waters: Option<&str>) {
        ui.spacing_mut().interact_size.y = 38.;
        let gap = ui.spacing().item_spacing.x;
        let width = ui.available_width();
        let source_width = 258.;
        let extra = waters.map_or(0., |title| {
            ui.painter()
                .layout_no_wrap(title.into(), bold(ui, 19.), colors(ui).text)
                .size()
                .x
                .ceil()
                + chrome::filter_width(ui, &v.user["filters"])
                + gap * 2.
                + 6.
        });
        let source_below = width < extra + source_width;
        let row_width = extra + source_width + gap + 440.;
        let budget_below = width < row_width;
        ui.set_width(width.min(row_width + gap));
        let rtl = egui::Layout::right_to_left(egui::Align::Center);
        ui.horizontal(|ui| {
            if let Some(title) = waters {
                ui.label(
                    RichText::new(title)
                        .font(bold(ui, 19.))
                        .color(colors(ui).accent),
                );
            }
            if !source_below {
                let w = if waters.is_none() && budget_below {
                    ui.available_width()
                } else {
                    source_width
                };
                self.source(ui, v, w);
            }
            if waters.is_some() || !budget_below {
                ui.with_layout(rtl, |ui| {
                    if waters.is_some() {
                        chrome::filter_button(ui, v);
                    }
                    if !budget_below {
                        v.dirty |= self.budget_controls(ui, &mut v.user["filters"], false);
                    }
                });
            }
        });
        if source_below {
            self.source(ui, v, ui.available_width());
        }
        let f = &mut v.user["filters"];
        if budget_below {
            ui.horizontal(|ui| v.dirty |= self.budget_controls(ui, f, true));
        }
    }

    pub fn options(&mut self, ui: &mut Ui, v: &mut View, waters: Option<&str>) {
        let saved = text(&v.user["filters"]["budget"]);
        if self.saved_budget.as_deref() != Some(saved) {
            self.budget = saved.replace('.', ",");
            self.saved_budget = Some(saved.into());
        }
        card(ui)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                self.options_row(ui, v, waters);
                let f = &mut v.user["filters"];
                if !self.budget.trim().is_empty() && index::budget(&self.budget).is_none() {
                    ui.colored_label(GOLD, "Введите сумму от 0,01");
                }
                let muted = colors(ui).muted;
                let note = |text| RichText::new(text).small().color(muted);
                if !text(&f["budget"]).is_empty() {
                    ui.label(note("У NEREST цена по гайду. Для сборок игроков нужны цены всех указанных снастей. Леска необязательна."));
                }
                if f["days"].as_i64().unwrap_or_default() > 0 && f["buildSource"] != "guide" {
                    ui.spacing_mut().interact_size.y = 20.;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(note("Период ограничивает только посты игроков."));
                        if ui.link("Показать за всё время").clicked() {
                            f["days"] = 0.into();
                            v.dirty = true;
                        }
                    });
                }
                if f["buildSource"] == "posts" {
                    ui.label(note("После просмотра фото в «Точках» здесь появятся распознанные комплекты с удилищем и катушкой."));
                }
            });
    }

    fn budget_controls(&mut self, ui: &mut Ui, f: &mut Value, stretch: bool) -> bool {
        let c = colors(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().interact_size.y = 34.;
            let apply = chrome::primary(ui, "Применить").clicked();
            ui.colored_label(c.muted, "серебра");
            let label = "Бюджет до";
            let font = bold(ui, 14.5);
            let label_width = ui
                .painter()
                .layout_no_wrap(label.into(), font.clone(), c.text)
                .size()
                .x;
            let space = ui.available_width() - label_width - ui.spacing().item_spacing.x;
            let width = if stretch { space } else { space.min(170.) };
            let edit = ui.add_sized(
                vec2(width, 34.),
                TextEdit::singleline(&mut self.budget)
                    .id(egui::Id::new("build-budget"))
                    .background_color(c.bg)
                    .vertical_align(egui::Align::Center)
                    .margin(egui::Margin {
                        left: 10,
                        right: 32,
                        top: 0,
                        bottom: 0,
                    })
                    .min_size(vec2(width, 34.))
                    .hint_text("Любой")
                    .char_limit(16),
            );
            ui.add(egui::Label::new(RichText::new(label).font(font)).extend());
            if !self.budget.is_empty() || !text(&f["budget"]).is_empty() {
                let clear = egui::Rect::from_center_size(
                    edit.rect.right_center() - vec2(17., 0.),
                    vec2(28., 28.),
                );
                if chrome::clear_field(ui, clear, edit.id, "Сбросить бюджет") {
                    self.budget.clear();
                    f["budget"] = "".into();
                    return true;
                }
            }
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (apply || enter)
                && (self.budget.trim().is_empty() || index::budget(&self.budget).is_some())
            {
                f["budget"] = self
                    .budget
                    .replace(char::is_whitespace, "")
                    .replace(',', ".")
                    .into();
                return true;
            }
            false
        })
        .inner
    }

    fn filter_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (i, title) in ["Вид ловли", "Удилище", "Оснастка", "Поводок"]
                .iter()
                .enumerate()
            {
                let choices = &self.listing.choices[i];
                if choices.is_empty() && self.facets[i].is_empty() {
                    continue;
                }
                let value = &mut self.facets[i];
                let mut changed = false;
                // ComboBox создаёт вложенный горизонтальный Ui, поэтому
                // переносим весь элемент до расчёта его внутренней ширины.
                if ui.available_size_before_wrap().x < 195. {
                    ui.end_row();
                }
                ComboBox::from_id_salt(("build-filter", i))
                    .width(190.)
                    .truncate()
                    .selected_text(if value.is_empty() {
                        *title
                    } else {
                        value.as_str()
                    })
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(value, String::new(), format!("Все · {title}"))
                            .changed();
                        for (label, n) in choices {
                            changed |= ui
                                .selectable_value(value, label.clone(), format!("{label} · {n}"))
                                .changed();
                        }
                    });
                if changed && i == 0 {
                    self.facets[1].clear();
                    self.facets[2].clear();
                }
            }
            if self.facets.iter().any(|v| !v.is_empty()) && ui.link("Сбросить снасти").clicked()
            {
                self.facets = Default::default();
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, v: &mut View) {
        self.refresh(v);
        let expanded = self.open.as_ref().and_then(|id| {
            self.listing.groups.iter().find(|group| {
                group.iter().any(|&i| {
                    self.all[i]
                        .post
                        .is_some_and(|(si, pi)| v.db.spots[si]["posts"][pi]["id"] == *id)
                })
            })
        });
        if let Some(group) = expanded {
            if chrome::back_button(ui, "Все сборки").clicked() {
                self.open = None;
                self.calc = None;
                return;
            }
            ScrollArea::vertical()
                .id_salt(("build-posts", v.page, &self.open))
                .show(ui, |ui| {
                    player_details(ui, v, &self.all, group, &mut self.calc);
                    ui.add_space(10.);
                    ui.heading(format!("Посты с этой сборкой · {}", group.len()));
                    for &index in group {
                        let build = &self.all[index];
                        let Some((si, pi)) = build.post else { continue };
                        let s = &v.db.spots[si];
                        let p = &s["posts"][pi];
                        card(ui).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                if ui.link(location(s)).clicked() {
                                    v.action = Action::Spot(si);
                                }
                                ui.small(format!("{} · {}", origin(p), date(build.date)));
                                if ui.button("Открыть пост").clicked() {
                                    v.action = Action::Post(si, pi, 0);
                                }
                                if let Some(photo) = build.photo
                                    && ui.link("Фото снасти").clicked()
                                {
                                    v.action = Action::Post(si, pi, photo);
                                }
                            });
                            let fish = arr(&p["species"])
                                .iter()
                                .map(text)
                                .collect::<Vec<_>>()
                                .join(", ");
                            if !fish.is_empty() {
                                ui.label(fish);
                            }
                            if !text(&p["comment"]).is_empty() {
                                ui.label(text(&p["comment"]));
                            }
                        });
                    }
                });
            return;
        }
        self.open = None;
        self.options(ui, v, None);
        self.filter_bar(ui);
        self.refresh(v);
        ui.add_space(6.);
        let tips = self.listing.tips.get(v.water).copied().unwrap_or_default();
        let groups = &self.listing.groups;
        let style = Cards::read(v);
        ScrollArea::vertical()
            .id_salt(("builds", v.page, &self.facets))
            .show(ui, |ui| {
                let cols = style.columns(ui.available_width());
                if groups.is_empty() {
                    ui.heading("Нет подходящих сборок");
                    ui.label("Попробуйте изменить источник, бюджет, период или фильтры.");
                }
                if tips > 0 {
                    ui.hyperlink_to(
                        RichText::new(format!("NEREST · potryasov  ↗  ·  {tips}"))
                            .color(colors(ui).accent)
                            .size(18.)
                            .strong(),
                        "https://nerest-lab.com/tools/builds",
                    );
                    for row in groups[..tips].chunks(cols) {
                        ui.columns(cols, |columns| {
                            for (column, group) in columns.iter_mut().zip(row) {
                                let build = &self.all[group[0]];
                                column.push_id(&build.key, |ui| {
                                    guide_card(ui, v, build, &mut self.calc)
                                });
                            }
                        });
                        ui.add_space(8.);
                    }
                }
                if groups.len() > tips {
                    ui.heading(format!("Сборки игроков · {}", groups.len() - tips));
                    for row in groups[tips..groups.len().min(tips + self.shown)].chunks(cols) {
                        ui.columns(cols, |columns| {
                            for (column, group) in columns.iter_mut().zip(row) {
                                let key = &self.all[group[0]].key;
                                if let Some(id) = column
                                    .push_id(key, |ui| {
                                        preview::card(ui, v, &self.all, group, &mut self.calc)
                                    })
                                    .inner
                                {
                                    self.open = Some(id);
                                    self.calc = None;
                                }
                            }
                        });
                        ui.add_space(8.);
                    }
                    if groups.len() > tips + self.shown
                        && ui.button("Показать ещё сборки").clicked()
                    {
                        self.shown += 48;
                    }
                } else if tips > 0 && v.user["filters"]["buildSource"] != "guide" {
                    ui.colored_label(colors(ui).muted, "Подходящих сборок игроков нет.");
                }
            });
    }

    pub fn post_gear(&mut self, ui: &mut Ui, v: &mut View, p: &Value) {
        let mut p = p.clone();
        p["rod"] = best_rig(&p, v.rigs).unwrap_or(Value::Null);
        let parts = rig::parts(&p);
        let mut details = rig::details(&p);
        details.retain(|part| !matches!(part.kind, "bait" | "lureset" | "dip"));
        if parts.iter().all(|p| p.name.is_empty()) && details.is_empty() {
            return;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Снасть");
            if let Some(frame) = p["rod"]["photo"].as_u64()
                && ui.link("Фото снасти").clicked()
            {
                v.action = Action::Frame(frame as usize);
            }
            if !text(&p["rod"]["type"]).is_empty() {
                ui.small(text(&p["rod"]["type"]));
            }
        });
        for part in parts.iter().filter(|part| !part.name.is_empty()) {
            gear_row(ui, v, part, Cards::Classic);
        }
        let (sum, priced, _) = index::quote(&parts);
        summary(ui, &parts, sum, priced);
        calculator(
            ui,
            v,
            &mut self.calc,
            &format!("post/{}", text(&p["id"])),
            &parts,
        );
        extra_rows(ui, &details);
    }
}

fn origin(p: &Value) -> &'static str {
    if p["source"] == "farmtrof" {
        "ФармТроф"
    } else {
        "RF4Map"
    }
}
fn date(stamp: i64) -> String {
    if stamp <= 0 {
        return "Дата неизвестна".into();
    }
    chrono::DateTime::from_timestamp_millis(stamp + 10_800_000)
        .map(|d| d.format("%d.%m.%Y %H:%M МСК").to_string())
        .unwrap_or_default()
}
fn location(spot: &Value) -> String {
    format!("{} · {}", text(&spot["waterbodyName"]), position(spot))
}

fn position(spot: &Value) -> String {
    match (text(&spot["coord"]), text(&spot["label"])) {
        ("", "unlocated" | "") => "без координат".to_owned(),
        ("", label) => format!("кв. {label}"),
        (c, _) => c.into(),
    }
}

fn icon(ui: &mut Ui, v: &mut View, key: &str, size: f32) {
    if key.is_empty() {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(
        vec2(
            if key.starts_with("/assets/fish/") {
                size * 1.72
            } else {
                size
            },
            size,
        ),
        egui::Sense::hover(),
    );
    if ui.is_rect_visible(rect) {
        v.images.draw(ui, key, rect, false);
    }
}

fn source(part: &Part) -> String {
    match part.source {
        Source::Guide => part.label.into(),
        Source::Photo => format!("{} · с фото", part.label),
        Source::Post => format!("{} · из поста", part.label),
    }
}

fn price_link(ui: &mut Ui, part: &Part) {
    if let Some(item) = shop::item(part.id) {
        let text = format!(
            "{}{}",
            if part.minimum { "от " } else { "" },
            money(item.price)
        );
        ui.hyperlink_to(
            RichText::new(text).size(13.).color(colors(ui).water),
            &item.url,
        )
        .on_hover_text(format!(
            "{} · цена RF4Map в серебре на {}",
            item.name, SHOP.date
        ));
    }
}

// Пока иконка загружается или если в каталоге нет точной модели, показываем
// контур нужного предмета. Другая модель могла бы ввести игрока в заблуждение.
fn gear_icon(ui: &mut Ui, v: &mut View, part: &Part, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    paint_gear(ui, v, part, r);
}

fn paint_gear(ui: &Ui, v: &mut View, part: &Part, r: egui::Rect) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let size = r.width();
    if size < 70. {
        ui.painter().rect(
            r,
            5,
            colors(ui).raised,
            Stroke::new(1_f32, colors(ui).line),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(item) = shop::item(part.id)
        && v.images.draw(ui, &item.image, r.shrink(2.), false)
    {
        return;
    }
    let p = ui.painter();
    let point = |x: f32, y: f32| r.min + vec2(x * size, y * size);
    let stroke = Stroke::new(size / 26., colors(ui).muted.gamma_multiply(0.7));
    match part.kind {
        "rod" => {
            p.line_segment([point(0.16, 0.84), point(0.84, 0.16)], stroke);
            p.line_segment(
                [point(0.16, 0.84), point(0.35, 0.65)],
                Stroke::new(size / 12., stroke.color),
            );
            for x in [0.42, 0.6, 0.78] {
                p.circle_stroke(point(x + 0.03, 1.03 - x), 0.041 * size, stroke);
            }
        }
        "reel" => {
            p.circle_stroke(point(0.56, 0.62), 0.22 * size, stroke);
            p.line_segment([point(0.28, 0.18), point(0.73, 0.18)], stroke);
            p.line_segment([point(0.56, 0.18), point(0.56, 0.40)], stroke);
            p.line_segment([point(0.56, 0.62), point(0.21, 0.47)], stroke);
            p.circle_filled(point(0.21, 0.47), size * 0.058, stroke.color);
        }
        "hook" => {
            p.circle_stroke(point(0.61, 0.22), size * 0.07, stroke);
            p.line_segment([point(0.61, 0.29), point(0.61, 0.62)], stroke);
            let mut bend = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 16.;
                    point(0.45 + 0.16 * a.cos(), 0.62 + 0.16 * a.sin())
                })
                .collect::<Vec<_>>();
            bend.extend([point(0.29, 0.49), point(0.37, 0.56)]);
            p.add(egui::Shape::line(bend, stroke));
        }
        _ => {
            p.circle_stroke(r.center(), size * 0.30, stroke);
            p.circle_stroke(r.center(), size * 0.16, stroke);
            p.line_segment([point(0.74, 0.68), point(0.85, 0.30)], stroke);
        }
    }
}

fn equipment(ui: &mut Ui, v: &mut View, style: Cards, parts: &[Part; 6]) {
    let showcase = style == Cards::Showcase;
    if showcase {
        // Удилище и катушка получают отдельные ячейки. На очень узкой
        // панели сохраняем ширину для модели и переносим вторую ячейку.
        let columns = if ui.available_width() >= 340. { 2 } else { 1 };
        for row in parts[..2].chunks(columns) {
            ui.columns(columns, |columns| {
                for (column, part) in columns.iter_mut().zip(row) {
                    Frame::new()
                        .fill(colors(column).bg)
                        .stroke(Stroke::new(1.0_f32, colors(column).line))
                        .inner_margin(8)
                        .corner_radius(8)
                        .show(column, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 4.;
                                let edge = 76.;
                                gear_icon(ui, v, part, edge);
                                ui.label(
                                    RichText::new(source(part)).small().color(colors(ui).muted),
                                );
                                let start = ui.cursor().min.y;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&part.name)
                                            .font(bold(ui, 14.))
                                            .color(colors(ui).text),
                                    )
                                    .halign(egui::Align::Center)
                                    .wrap(),
                                );
                                ui.add_space((start + 40. - ui.cursor().min.y).max(0.));
                                price_link(ui, part);
                            });
                        });
                }
            });
        }
    }
    for part in parts
        .iter()
        .skip(if showcase { 2 } else { 0 })
        .filter(|part| !part.name.is_empty())
    {
        if style == Cards::Inventory {
            Frame::new()
                .inner_margin(4)
                .corner_radius(4)
                .fill(Color32::from_black_alpha(44))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 1.;
                    ui.spacing_mut().interact_size.y = 18.;
                    gear_row(ui, v, part, style);
                });
        } else {
            gear_row(ui, v, part, style);
        }
    }
}

fn gear_row(ui: &mut Ui, v: &mut View, part: &Part, style: Cards) {
    ui.horizontal(|ui| {
        let size = match style {
            Cards::Inventory => 42.,
            Cards::Classic => 52.,
            Cards::Showcase => 38.,
        };
        gear_icon(ui, v, part, size);
        let price = shop::item(part.id)
            .map(|item| {
                let label = format!(
                    "{}{}",
                    if part.minimum { "от " } else { "" },
                    money(item.price)
                );
                ui.painter()
                    .layout_no_wrap(label, egui::FontId::proportional(13.), colors(ui).water)
                    .size()
                    .x
                    .ceil()
                    + 5.
            })
            .unwrap_or(0.);
        let width = (ui.available_width() - price - ui.spacing().item_spacing.x).max(90.);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 1.;
            ui.label(
                RichText::new(source(part))
                    .size(11.5)
                    .color(colors(ui).muted),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(&part.name)
                        .font(bold(ui, 14.))
                        .color(colors(ui).text),
                )
                .wrap(),
            );
            if !part.note.is_empty() {
                ui.small(format!("Из поста · {}", part.note));
            }
        });
        if price > 0. {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                price_link(ui, part)
            });
        }
    });
}

fn extra_rows(ui: &mut Ui, details: &[Part]) {
    if details.is_empty() {
        return;
    }
    ui.separator();
    ui.small("Дополнительно · без учёта в цене");
    for row in details {
        ui.add(
            egui::Label::new(format!(
                "{}  ·  {}{}",
                source(row),
                row.name,
                if row.note.is_empty() {
                    String::new()
                } else {
                    format!(" · из поста {}", row.note)
                }
            ))
            .wrap(),
        );
    }
}

fn summary(ui: &mut Ui, parts: &[Part; 6], sum: u64, priced: usize) {
    let count = parts.iter().filter(|p| !p.name.is_empty()).count();
    if count == 0 {
        return;
    }
    let text = if priced == 0 {
        "Цена неизвестна".into()
    } else {
        format!("Учтено {priced} из {count} · {} серебра", money(sum))
    };
    ui.label(
        RichText::new(text)
            .font(bold(ui, 15.))
            .color(colors(ui).accent),
    );
}

fn guide_card(ui: &mut Ui, v: &mut View, b: &Build, calc: &mut Option<Calculator>) {
    let guide = b.guide.as_ref().unwrap();
    let style = Cards::read(v);
    style.frame(ui).show(ui, |ui| {
        style.arrange(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(&b.title)
                    .font(bold(ui, 15.))
                    .color(colors(ui).water),
            );
            ui.label(
                RichText::new(format!("№ {} · {}", guide.id, availability(b)))
                    .size(12.)
                    .color(colors(ui).muted),
            );
        });
        Frame::new()
            .fill(colors(ui).raised)
            .inner_margin(egui::Margin::symmetric(7, 2))
            .corner_radius(6)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(30.);
                    if !guide.fish.is_empty() {
                        icon(ui, v, &fish_img(&guide.fish), 30.);
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(&guide.basis).size(13.).color(colors(ui).text),
                        )
                        .wrap(),
                    );
                });
            });
        ui.separator();
        equipment(ui, v, style, &b.parts);
        ui.separator();
        ui.label(
            RichText::new(&guide.stage)
                .size(13.)
                .color(colors(ui).water),
        );
        ui.label(
            RichText::new(format!(
                "По гайду · {} серебра",
                money(b.price.unwrap_or_default())
            ))
            .font(bold(ui, 15.))
            .color(colors(ui).accent),
        );
        calculator(ui, v, calc, &b.key, &b.parts);
    });
}

fn availability(b: &Build) -> String {
    if b.levels_known {
        format!("от {} ур.", b.level)
    } else {
        "Уровень не уточнён".into()
    }
}

fn catches<'a>(db: &'a super::Db, all: &[Build], group: &[usize]) -> Vec<(&'a str, usize)> {
    let mut fish = HashMap::new();
    for &i in group {
        let Some((si, pi)) = all[i].post else {
            continue;
        };
        for name in arr(&db.spots[si]["posts"][pi]["species"]) {
            *fish.entry(text(name)).or_default() += 1;
        }
    }
    let mut fish: Vec<_> = fish.into_iter().collect();
    fish.sort_by_key(|&(name, count)| (std::cmp::Reverse(count), name));
    fish
}

fn player_details(
    ui: &mut Ui,
    v: &mut View,
    all: &[Build],
    group: &[usize],
    calc: &mut Option<Calculator>,
) {
    let b = &all[group[0]];
    let Some((si, pi)) = b.post else { return };
    let s = &v.db.spots[si];
    let p = &s["posts"][pi];
    let mut spots = HashSet::new();
    let mut sources = Vec::new();
    for &i in group {
        let Some((si, pi)) = all[i].post else {
            continue;
        };
        spots.insert(si);
        let post = &v.db.spots[si]["posts"][pi];
        if !sources.contains(&origin(post)) {
            sources.push(origin(post));
        }
    }
    let fish = catches(v.db, all, group);
    let style = Cards::read(v);
    style.frame(ui).show(ui, |ui| {
        style.arrange(ui);
        ui.horizontal_wrapped(|ui| {
            if ui.link(location(s)).clicked() {
                v.action = Action::Spot(si);
            }
            ui.small(sources.join(" · "));
            if !arr(&p["media"]).is_empty()
                && ui
                    .link(if b.photo.is_some() {
                        "Фото снасти"
                    } else {
                        "Фото поста"
                    })
                    .clicked()
            {
                v.action = Action::Post(si, pi, b.photo.unwrap_or(0));
            }
        });
        ui.label(
            RichText::new(format!("{} · {}", b.title, availability(b)))
                .strong()
                .color(colors(ui).accent),
        );
        equipment(ui, v, style, &b.parts);
        summary(ui, &b.parts, b.sum, b.priced);
        calculator(ui, v, calc, &b.key, &b.parts);
        extra_rows(ui, &b.details);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for &(name, n) in &fish {
                let label = if n == 1 {
                    name.to_owned()
                } else {
                    format!("{name} ×{n}")
                };
                let font = egui::FontId::proportional(13.);
                let mut job = egui::text::LayoutJob::simple(
                    label.clone(),
                    font,
                    colors(ui).text,
                    (ui.max_rect().width() - 72.).max(60.),
                );
                job.wrap.max_rows = 2;
                let galley = ui.painter().layout_job(job);
                let (r, response) = ui.allocate_exact_size(
                    vec2(galley.size().x + 68., galley.size().y.max(28.) + 6.),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(r, 5, colors(ui).raised);
                let pic =
                    egui::Rect::from_center_size(r.left_center() + vec2(28., 0.), vec2(48., 28.));
                v.images.draw(ui, &fish_img(name), pic, false);
                ui.painter().galley(
                    r.left_center() + vec2(58., -galley.size().y * 0.5),
                    galley,
                    colors(ui).text,
                );
                response.on_hover_text(label);
            }
            if fish.is_empty() {
                ui.small("Рыба не указана");
            }
        });
        ui.small(format!("Точек · {}    {}", spots.len(), date(b.date)));
    });
}

struct Calculator {
    owner: String,
    selected: [Option<usize>; 6],
    pick: Option<usize>,
    query: String,
}

impl Calculator {
    fn new(owner: &str, parts: &[Part; 6]) -> Self {
        Self {
            owner: owner.into(),
            selected: std::array::from_fn(|i| parts[i].id),
            pick: None,
            query: String::new(),
        }
    }
    fn total(&self) -> (usize, u64) {
        self.selected
            .iter()
            .flatten()
            .fold((0, 0), |(n, sum), &id| (n + 1, sum + SHOP.items[id].price))
    }
    fn show(&mut self, ui: &mut Ui, v: &mut View, parts: &[Part; 6]) {
        ui.small(format!(
            "RF4Map на {}. Замены действуют только в этом расчёте.",
            SHOP.date
        ));
        for (i, part) in parts.iter().enumerate() {
            if i == 1
                && parts[1].name.is_empty()
                && shop::item(parts[0].id).is_some_and(|rod| rod.rod_type == "Маховое")
            {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(item) = shop::item(self.selected[i]) {
                    icon(ui, v, &item.image, 28.);
                }
                let selected = self.pick == Some(i);
                if ui
                    .selectable_label(selected, format!("{}  ▾", part.label))
                    .clicked()
                {
                    self.pick = (!selected).then_some(i);
                    self.query.clear();
                }
                if let Some(item) = shop::item(self.selected[i]) {
                    ui.colored_label(GOLD, money(item.price));
                }
            });
            let label = shop::item(self.selected[i])
                .map(|item| item.name.clone())
                .unwrap_or_else(|| {
                    if part.name.is_empty() {
                        "Не учитывать".into()
                    } else {
                        format!("{} · без цены", part.name)
                    }
                });
            ui.add(egui::Label::new(label).wrap());
            if self.pick == Some(i) {
                ui.add(
                    TextEdit::singleline(&mut self.query)
                        .desired_width(ui.available_width())
                        .hint_text("Поиск модели"),
                );
                let filters: Vec<_> = norm(&self.query)
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                let variants: Vec<_> = SHOP.groups[part.kind]
                    .iter()
                    .copied()
                    .filter(|&id| filters.iter().all(|q| SHOP.items[id].search.contains(q)))
                    .collect();
                if ui.link("Не учитывать в сумме").clicked() {
                    self.selected[i] = None;
                    self.pick = None;
                }
                if variants.is_empty() {
                    ui.small("Нет подходящих моделей");
                }
                ScrollArea::vertical()
                    .id_salt(("variants", i, &self.query))
                    .max_height(220.)
                    .show(ui, |ui| {
                        for id in variants {
                            let item = &SHOP.items[id];
                            let option = egui::Button::selectable(
                                self.selected[i] == Some(id),
                                format!("{} · {}", item.name, money(item.price)),
                            )
                            .wrap();
                            if ui.add(option).clicked() {
                                self.selected[i] = Some(id);
                                self.pick = None;
                            }
                        }
                    });
            }
        }
        let (priced, sum) = self.total();
        let count = parts
            .iter()
            .enumerate()
            .filter(|(i, p)| self.selected[*i].is_some() || !p.name.is_empty())
            .count();
        let total = if priced == 0 {
            "Цена неизвестна".into()
        } else if priced < count {
            format!("За {priced} из {count} · {} серебра", money(sum))
        } else {
            format!("Итого · {} серебра", money(sum))
        };
        ui.label(RichText::new(total).strong().color(GOLD));
        if ui.link("Вернуть исходные модели").clicked() {
            *self = Self::new(&self.owner, parts);
        }
    }
}

fn calculator_button(ui: &mut Ui, calc: &mut Option<Calculator>, key: &str, parts: &[Part; 6]) {
    let opened = calc.as_ref().is_some_and(|c| c.owner == key);
    let label = if opened {
        "Закрыть расчёт"
    } else {
        "Рассчитать"
    };
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    if ui.add_sized(size, egui::Button::new(label)).clicked() {
        *calc = (!opened).then(|| Calculator::new(key, parts));
    }
}

fn calculator(
    ui: &mut Ui,
    v: &mut View,
    calc: &mut Option<Calculator>,
    key: &str,
    parts: &[Part; 6],
) {
    calculator_button(ui, calc, key, parts);
    calculation(ui, v, calc, key, parts);
}

fn calculation(
    ui: &mut Ui,
    v: &mut View,
    calc: &mut Option<Calculator>,
    key: &str,
    parts: &[Part; 6],
) {
    if let Some(c) = calc.as_mut().filter(|c| c.owner == key) {
        ui.push_id(("calculator", key), |ui| c.show(ui, v, parts));
    }
}
