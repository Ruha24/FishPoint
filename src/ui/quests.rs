//! Новогодние задания MMXXVII. Условия общие, отметки хранятся в профиле.
use super::*;
use egui::{ComboBox, ScrollArea};
use serde::Deserialize;
use std::sync::LazyLock;
mod credit;
mod live;
pub(super) use live::{credit_catch, credit_pole};
mod matching;
mod progress;
mod rewards;
#[cfg(test)]
mod tests;

#[derive(Deserialize)]
struct Gift {
    points: usize,
    name: String,
    first: usize,
    items: Vec<String>,
}
#[derive(Deserialize)]
struct Book {
    key: String,
    gifts: Vec<Gift>,
    quests: Vec<Quest>,
}
#[derive(Deserialize)]
struct Quest {
    number: usize,
    points: usize,
    route: usize,
    priority: String,
    title: String,
    gear: String,
    tip: String,
    waters: Vec<String>,
    location: String,
    fish: Vec<String>,
    #[serde(default)]
    min_grams: usize,
    #[serde(default)]
    any_gear: bool,
    #[serde(default)]
    species_goal: usize,
    #[serde(default)]
    grams_goal: usize,
    #[serde(skip)]
    choices: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    method: String,
    #[serde(default)]
    bait: String,
    #[serde(default)]
    rig: String,
    #[serde(default)]
    trophy: bool,
    #[serde(default)]
    small: bool,
    #[serde(default)]
    night: bool,
}
impl Quest {
    fn float_fishing(&self) -> bool {
        matches!(self.method.as_str(), "pole" | "float")
    }
    fn allows(&self, slug: &str) -> bool {
        self.waters.is_empty() || self.waters.iter().any(|w| w == slug)
    }
}
static BOOKS: LazyLock<[Book; 2]> = LazyLock::new(|| {
    let mut books: [Book; 2] =
        serde_json::from_str(include_str!("quests/mmxxvii.json")).expect("каталог MMXXVII");
    progress::fill_choices(&mut books);
    books
});
const FIELD: &str = "newYear2027";
impl Book {
    fn done(&self, user: &Value, q: &Quest) -> bool {
        arr(&user[FIELD][&self.key]).iter().any(|n| *n == q.number)
    }
    fn mark(&self, user: &mut Value, q: &Quest, on: bool) {
        if !user[FIELD].is_object() {
            user[FIELD] = json!({})
        }
        let ids = self
            .quests
            .iter()
            .filter(|x| {
                if x.number == q.number {
                    on
                } else {
                    self.done(user, x)
                }
            })
            .map(|x| x.number)
            .collect::<Vec<_>>();
        user[FIELD][&self.key] = json!(ids);
    }
    fn progress(&self, user: &Value) -> (usize, usize) {
        self.quests
            .iter()
            .filter(|q| self.done(user, q))
            .fold((0, 0), |(points, count), q| (points + q.points, count + 1))
    }
}
pub(super) fn merge(user: &mut Value, incoming: &Value) {
    credit::strip(user);
    let mut source = json!({(FIELD): incoming[FIELD]});
    credit::strip(&mut source);
    for book in BOOKS.iter() {
        for q in &book.quests {
            book.merge_progress(user, &source, q);
            if book.done(&source, q) && !book.done(user, q) {
                book.mark(user, q, true)
            }
        }
    }
    if let Some(caught) = source[FIELD]["caught"].as_object() {
        for (id, receipt) in caught {
            if receipt["water"].is_string() && receipt["labels"].is_array() {
                live::remember(user, id, receipt.clone());
            }
        }
    }
    credit::apply(user);
}

pub(super) fn reconcile(user: &mut Value) -> bool {
    if !user[FIELD].is_object() {
        return false;
    }
    let before = user[FIELD].clone();
    credit::strip(user);
    credit::apply(user);
    user[FIELD] != before
}

#[derive(Default)]
pub(super) struct Quests {
    branch: usize,
    selected: usize,
    filter: String,
    water: String,
    cost: usize,
    order: usize,
    stage: usize,
    remaining: bool,
    detail: bool,
    rewards: Option<rewards::Pass>,
    tracker: progress::Tracker,
    species: String,
    place: String,
    weekly: bool,
    limit: usize,
    fallback_limit: usize,
    cache: Option<(u64, i64, usize, usize, String, String)>,
    matches: matching::Matches,
}
const STAGES: [&str; 6] = [
    "Все задания",
    "Сначала",
    "Попутно",
    "Позже",
    "Запас",
    "Маршрут",
];
const ORDERS: [&str; 3] = ["По номеру", "По маршруту", "По очкам"];
fn combo(ui: &mut Ui, key: &str, idx: &mut usize, labels: &[&str]) {
    ComboBox::from_id_salt(key)
        .width(112.)
        .truncate()
        .selected_text(labels[*idx])
        .show_ui(ui, |ui| {
            for (i, &label) in labels.iter().enumerate() {
                ui.selectable_value(idx, i, label);
            }
        });
}
fn water_picker(ui: &mut Ui, key: &str, db: &Db, water: &mut String, quest: Option<&Quest>) {
    ComboBox::from_id_salt(key)
        .width(164.)
        .truncate()
        .selected_text(if water.is_empty() {
            "Все водоёмы"
        } else {
            db.name(water)
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(water, String::new(), "Все водоёмы");
            for w in &db.waters {
                let slug = s(&w["slug"]);
                if quest.is_none_or(|q| q.allows(slug)) {
                    ui.selectable_value(water, slug.to_string(), s(&w["name"]));
                }
            }
        });
}
fn cost_color(n: usize) -> Color32 {
    match n {
        1 => Color32::from_rgb(170, 179, 255),
        2 => Color32::from_rgb(236, 156, 244),
        _ => GOLD,
    }
}
const DONE_BG: Color32 = Color32::from_rgb(15, 69, 45);
const DONE_BORDER: Color32 = Color32::from_rgb(53, 161, 99);
const DONE_TEXT: Color32 = Color32::from_rgb(141, 250, 178);

fn quest_frame(ui: &Ui, done: bool, active: bool) -> egui::Frame {
    let c = colors(ui);
    let mut frame = card(ui);
    if done {
        frame.fill = DONE_BG;
        frame.stroke.color = DONE_BORDER;
    } else if active {
        frame.fill = c.raised;
    }
    if active {
        frame.stroke.color = c.accent;
    }
    frame
}

impl Quests {
    pub fn back(&mut self) -> bool {
        if let Some(pass) = &mut self.rewards {
            if pass.open.take().is_none() {
                self.rewards = None;
            }
            true
        } else {
            std::mem::take(&mut self.detail)
        }
    }
    fn select(&mut self, n: usize) {
        if self.selected != n {
            self.selected = n;
            self.tracker = Default::default();
            self.limit = 0;
            self.fallback_limit = 0;
            self.species.clear();
            self.place = self.water.clone();
        }
    }
    fn header(&mut self, ui: &mut Ui, v: &mut View) {
        let c = colors(ui);
        ui.horizontal_wrapped(|ui| {
            if let Some(i) = chrome::segments(
                ui,
                &["Экстра · 42", "Обычные · 29", "Награды"],
                Some(if self.rewards.is_some() {
                    2
                } else {
                    self.branch
                }),
                360.,
            ) {
                if i == 2 {
                    self.rewards.get_or_insert_default();
                } else if i == self.branch {
                    self.rewards = None;
                } else {
                    *self = Self {
                        branch: i,
                        ..Default::default()
                    };
                }
            }
            if self.rewards.is_none()
                && ui.ctx().screen_rect().width() < 1020.
                && ui.button("Обновить базу").clicked()
            {
                v.action = Action::Refresh
            }
        });
        if self.rewards.is_some() {
            return;
        }
        let book = &BOOKS[self.branch];
        let (points, count) = book.progress(v.user);
        let target = book.gifts.last().unwrap().points;
        let short = ui.available_width() < 700.;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{points} / {target} очк."))
                    .color(c.accent)
                    .strong()
                    .size(19.),
            );
            if !short {
                ui.add(
                    egui::ProgressBar::new(points as f32 / target as f32)
                        .desired_width(140.)
                        .desired_height(9.)
                        .fill(c.accent),
                );
            }
            ui.colored_label(
                c.muted,
                if short {
                    format!("{count} из {}", book.quests.len())
                } else {
                    format!("Выполнено {count} из {}", book.quests.len())
                },
            );
            if let Some(next) = book.gifts.iter().find(|g| g.points > points) {
                ui.colored_label(
                    GOLD,
                    format!(
                        "Подарок за {}  ·  осталось {}",
                        next.points,
                        next.points - points
                    ),
                )
                .on_hover_text(next.items.join("\n"));
            } else {
                ui.colored_label(GOLD, "Все награды открыты");
            }
        });
    }
    fn toolbar(&mut self, ui: &mut Ui, v: &View) {
        let split = ui.available_width() < 1020.;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .desired_width(183.)
                    .hint_text("№, рыба или снасть…"),
            );
            if !self.filter.is_empty() && ui.button("×").on_hover_text("Очистить поиск").clicked()
            {
                self.filter.clear()
            }
            let old = self.water.clone();
            water_picker(ui, "quest_water", v.db, &mut self.water, None);
            if old != self.water {
                self.place = self.water.clone();
                self.species.clear()
            }
            if !split {
                self.options(ui, false)
            }
        });
        if split {
            ui.horizontal(|ui| self.options(ui, true));
        }
    }
    fn options(&mut self, ui: &mut Ui, short: bool) {
        combo(
            ui,
            "quest_points",
            &mut self.cost,
            &["Все очки", "+1 · Лёгкие", "+2 · Средние", "+3 · Сложные"],
        );
        combo(ui, "quest_stage", &mut self.stage, &STAGES);
        combo(ui, "quest_order", &mut self.order, &ORDERS);
        ui.checkbox(
            &mut self.remaining,
            if short {
                "Остались"
            } else {
                "Только невыполненные"
            },
        );
    }
    fn visible(&self, book: &'static Book, user: &Value) -> Vec<&'static Quest> {
        let query = norm(self.filter.trim());
        let num = query.trim_start_matches('№').trim().parse::<usize>().ok();
        let mut list = book
            .quests
            .iter()
            .filter(|q| {
                (self.water.is_empty() || q.allows(&self.water))
                    && (self.cost == 0 || self.cost == q.points)
                    && (self.stage == 0
                        || self.stage == 5 && q.route > 0
                        || STAGES[self.stage] == q.priority)
                    && (!self.remaining || !book.done(user, q))
                    && (query.is_empty()
                        || num == Some(q.number)
                        || num.is_none()
                            && norm(&format!(
                                "{} {} {} {}",
                                q.title,
                                q.location,
                                q.gear,
                                q.fish.join(" ")
                            ))
                            .contains(&query))
            })
            .collect::<Vec<_>>();
        match self.order {
            1 => list.sort_by_key(|q| (q.route == 0, q.route)),
            2 => list.sort_by_key(|q| std::cmp::Reverse(q.points)),
            _ => {}
        }
        list
    }
    fn list(&mut self, ui: &mut Ui, v: &mut View, book: &Book, list: &[&Quest], wide: bool) {
        let c = colors(ui);
        let key = (
            self.branch,
            &self.filter,
            &self.water,
            self.cost,
            self.stage,
            self.order,
            self.remaining,
        );
        let salt = egui::Id::new(("quest_list", key));
        ScrollArea::vertical()
            .id_salt(salt)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 5.);
                for &q in list {
                    let active = self.selected == q.number && wide;
                    ui.push_id(q.number, |ui| {
                        let mut done = book.done(v.user, q);
                        let frame = quest_frame(ui, done, active).inner_margin(10);
                        let row = frame.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let mut changed = false;
                            ui.horizontal(|ui| {
                                changed =
                                    book.check(ui, v.user, q, &mut done, format!("№{}", q.number));
                                ui.colored_label(cost_color(q.points), format!("+{}", q.points));
                                ui.colored_label(
                                    if done { DONE_TEXT } else { c.muted },
                                    if done { "Готово" } else { &q.priority },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Где ловить").clicked() {
                                            self.select(q.number);
                                            self.detail = !wide;
                                        }
                                    },
                                );
                            });
                            ui.label(RichText::new(&q.title).font(bold(ui, 16.)).color(c.text));
                            if let Some(label) = book.partial_label(v.user, q) {
                                ui.colored_label(if done { DONE_TEXT } else { GOLD }, label);
                            }
                            ui.colored_label(c.water, &q.location);
                            if changed {
                                credit::mark(v, book, q, done);
                                self.cache = None;
                            }
                            changed
                        });
                        if !row.inner
                            && row.response.contains_pointer()
                            && ui.input(|input| input.pointer.primary_clicked())
                        {
                            self.select(q.number);
                            self.detail = !wide;
                        }
                    });
                }
            });
    }
    pub fn show(&mut self, ui: &mut Ui, v: &mut View, poles: &mut capture::PoleLines) {
        let wide = ui.available_width() >= 910.;
        if wide {
            self.detail = false
        }
        self.header(ui, v);
        let book = &BOOKS[self.branch];
        if let Some(pass) = &mut self.rewards {
            pass.show(ui, v.user);
            return;
        }
        if !self.detail {
            self.toolbar(ui, v)
        }
        ui.separator();
        let list = self.visible(book, v.user);
        let Some(&first) = list.first() else {
            self.detail = false;
            ui.label("По этим фильтрам заданий нет.");
            if ui.button("Сбросить фильтры").clicked() {
                *self = Self {
                    branch: self.branch,
                    ..Default::default()
                }
            }
            return;
        };
        if !list.iter().any(|q| q.number == self.selected) {
            self.select(first.number)
        }
        let space = ui.available_size();
        if wide {
            ui.horizontal_top(|ui| {
                let width = (space.x * 0.37).clamp(355., 525.);
                ui.allocate_ui_with_layout(
                    vec2(width, space.y),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        self.list(ui, v, book, &list, true);
                    },
                );
                ui.allocate_ui_with_layout(
                    ui.available_size(),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        self.details(ui, v, book, poles);
                    },
                );
            });
        } else if self.detail {
            if chrome::back_button(ui, "К заданиям").clicked() {
                self.detail = false
            }
            self.details(ui, v, book, poles);
        } else {
            self.list(ui, v, book, &list, false)
        }
    }
    fn details(&mut self, ui: &mut Ui, v: &mut View, book: &Book, poles: &mut capture::PoleLines) {
        let q = &book.quests[self.selected - 1];
        let c = colors(ui);
        let id = (self.branch, q.number);
        if !self.place.is_empty() && v.db.name(&self.place).is_empty() {
            self.place.clear()
        }
        let stamp = (
            v.revision,
            v.now / 60_000,
            self.branch,
            q.number,
            self.place.clone(),
            self.species.clone(),
        );
        if self.cache.as_ref() != Some(&stamp) {
            let skip = self.tracker.excluded(book, v.user, q);
            self.matches = matching::find(v.db, q, &self.place, &self.species, v.now, skip);
            if !self.species.is_empty() && !self.matches.species.contains(&self.species) {
                self.species.clear();
                self.matches = matching::find(v.db, q, &self.place, "", v.now, skip);
            }
            self.cache = Some(stamp);
        }
        let salt = egui::Id::new(("quest_detail", id, &self.place, &self.species, self.weekly));
        ScrollArea::vertical()
            .id_salt(salt)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 5.);
                self.summary(ui, v, book, q);
                if book.key == "extra" && q.number == 32 && poles.show(ui, v) {
                    self.cache = None;
                    self.limit = 0;
                    self.fallback_limit = 0;
                    ui.ctx().request_repaint();
                    return;
                }
                if self.tracker.show(ui, v, book, q, &self.matches) {
                    self.cache = None;
                    self.limit = 0;
                    self.fallback_limit = 0;
                    ui.ctx().request_repaint();
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Актуальные точки").font(bold(ui, 18.)));
                    ui.colored_label(c.accent, format!("За неделю · {}", self.matches.fresh));
                    ui.checkbox(&mut self.weekly, "Только за 7 дней");
                });
                if v.db.waters.is_empty() {
                    ui.label("Точки появятся после загрузки базы.");
                    if ui.button("Обновить базу").clicked() {
                        v.action = Action::Refresh;
                    }
                    return;
                }
                if self.point_filters(ui, v, q) {
                    self.limit = 0;
                    self.fallback_limit = 0;
                    ui.ctx().request_repaint();
                    return;
                }
                self.results(ui, v, q);
            });
    }
    fn results(&mut self, ui: &mut Ui, v: &mut View, q: &Quest) {
        let id = (self.branch, q.number);
        let text = if q.method == "pole" {
            "Показаны отчёты с указанием маха или глухой оснастки. Удилище, леску и вес рыбы проверь в посте."
        } else {
            "Вес, время и снасти проверь в посте. В отчётах игроков могут быть указаны не все условия задания."
        };
        ui.label(RichText::new(text).small().color(colors(ui).muted));
        let list = &self.matches.points;
        let (main, other) = list.split_at(list.partition_point(|r| !r.other_gear));
        let shown = if self.weekly {
            &main[..self.matches.fresh]
        } else {
            main
        };
        let other = if self.weekly {
            &other[..other.partition_point(|p| p.activity.recent > 0)]
        } else {
            other
        };
        if shown.is_empty() {
            ui.colored_label(
                GOLD,
                if self.weekly {
                    "За неделю подходящих отчётов нет."
                } else {
                    "Нет точек по заданным условиям."
                },
            );
        }
        points(ui, v, shown, &mut self.limit);
        if !other.is_empty() {
            let title = format!("Другие условия или мало данных · {}", other.len());
            let note = "Здесь ловили нужные виды. Способ ловли, время или другие требования отличаются либо не указаны.";
            egui::CollapsingHeader::new(title)
                .id_salt(("other", id, self.weekly, &self.species, &self.place))
                .default_open(shown.is_empty())
                .show(ui, |ui| {
                    ui.colored_label(colors(ui).muted, note);
                    points(ui, v, other, &mut self.fallback_limit);
                });
        }
    }
    fn summary(&mut self, ui: &mut Ui, v: &mut View, book: &Book, q: &Quest) {
        let c = colors(ui);
        let mut done = book.done(v.user, q);
        quest_frame(ui, done, false).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    cost_color(q.points),
                    format!("№{}    +{}", q.number, q.points),
                );
                ui.strong(&q.priority);
                if q.route > 0 {
                    ui.colored_label(c.muted, format!("Шаг {} маршрута", q.route));
                }
                if book.check(ui, v.user, q, &mut done, "Выполнено".into()) {
                    credit::mark(v, book, q, done);
                    self.cache = None;
                }
            });
            ui.heading(&q.title);
            ui.colored_label(c.water, &q.location);
            ui.label(&q.gear);
            if let Some(source) = book.automatic(v.user, q)["done"].as_str()
                && q.species_goal == 0
            {
                ui.colored_label(DONE_TEXT, format!("Зачтено автоматически из «{source}»"));
            }
            ui.colored_label(c.muted, format!("Совет · декабрь 2026\n{}", q.tip));
        });
    }
    fn point_filters(&mut self, ui: &mut Ui, v: &View, q: &Quest) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            if q.waters.len() != 1 {
                let old = self.place.clone();
                water_picker(ui, "quest_place", v.db, &mut self.place, Some(q));
                if old != self.place {
                    self.species.clear();
                    changed = true;
                }
            }
            if self.matches.species.len() > 1 {
                let old = self.species.clone();
                let label = if self.species.is_empty() {
                    "Все виды"
                } else {
                    &self.species
                };
                ComboBox::from_id_salt("quest_species")
                    .width(222.)
                    .truncate()
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.species, String::new(), "Все виды");
                        for f in &self.matches.species {
                            ui.selectable_value(&mut self.species, f.clone(), f);
                        }
                    });
                changed |= old != self.species;
            }
        });
        changed
    }
}
fn points(ui: &mut Ui, v: &mut View, items: &[matching::Point], limit: &mut usize) {
    const PAGE: usize = 15;
    let visible = (*limit).max(PAGE);
    for r in items.iter().take(visible) {
        point(ui, v, r)
    }
    if items.len() > visible
        && ui
            .button(format!("Показать ещё · осталось {}", items.len() - visible))
            .clicked()
    {
        *limit = visible + PAGE;
    }
}
fn point(ui: &mut Ui, v: &mut View, r: &matching::Point) {
    let c = colors(ui);
    let spot = &v.db.spots[r.si];
    let post = &spot["posts"][r.pi];
    let a = &r.activity;
    ui.push_id(r.si, |ui| {
        card(ui).inner_margin(11).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(s(&spot["coord"]))
                        .font(bold(ui, 19.))
                        .color(c.accent),
                );
                spots::copy(ui, v, spot);
                ui.strong(v.db.name(s(&spot["waterbody"])));
                ui.colored_label(
                    if a.recent > 0 { c.accent } else { c.muted },
                    format!("{} / 100", a.score),
                )
                .on_hover_text(format!(
                    "Постов за неделю — {}, авторов — {}, дней — {}",
                    a.recent, a.authors, a.days
                ));
                if ui.button("Последний пост").clicked() {
                    v.action = Action::Post(r.si, r.pi, 0)
                }
            });
            ui.colored_label(c.water, &r.fish);
            let line = [
                ("bait", "Наживка"),
                ("lureset", "Приманка"),
                ("clip", "Клипса"),
                ("depth", "Глубина"),
                ("speed", "Скорость"),
                ("gametime", "Игровое время"),
                ("method", "Способ"),
                ("rig", "Оснастка"),
            ]
            .into_iter()
            .filter_map(|(k, label)| {
                let x = data::value(post, k);
                (!x.is_empty()).then(|| format!("{label}  {x}"))
            })
            .collect::<Vec<_>>()
            .join("   ·   ");
            if !line.is_empty() {
                ui.label(line);
            }
            ui.colored_label(
                c.muted,
                format!(
                    "{} МСК   ·   {}   ·   постов {}",
                    msk(a.latest, "%d.%m.%Y %H:%M"),
                    if a.recent > 0 {
                        "За неделю"
                    } else {
                        "Архив"
                    },
                    r.count
                ),
            );
        });
    });
}
