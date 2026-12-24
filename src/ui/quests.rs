//! Новогодние задания MMXXVII. Условия общие, отметки хранятся в профиле.
use super::*;
use egui::{ComboBox, ScrollArea};
use serde::Deserialize;
use std::sync::LazyLock;
mod credit;
mod gear;
mod live;
pub(super) use live::{credit_catch, credit_pole};
mod matching;
mod pass;
pub(super) use pass::{Recovery, read_card};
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
    power: String,
    #[serde(default)]
    line_limit: u32,
    #[serde(default)]
    reel_max: u32,
    #[serde(default)]
    low_profile: bool,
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
    fn gear_filter(&self) -> bool {
        !self.method.is_empty()
            || !self.bait.is_empty()
            || !self.rig.is_empty()
            || !self.power.is_empty()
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

// В выполненной карточке РР4 вместо чисел может остаться только «Выполнено».
// Передаём цели в порядке номеров из того же каталога, что использует зачёт.
pub(super) fn scan_command() -> String {
    let mut command = String::from("scan-pass");
    for book in BOOKS.iter() {
        command.push('\t');
        command.push_str(&book.key);
        for quest in &book.quests {
            command.push(',');
            if quest.grams_goal > 0 {
                command.push('g');
                command.push_str(&quest.grams_goal.to_string());
            } else {
                command.push_str(&quest.species_goal.max(1).to_string());
            }
        }
    }
    command
}
// У Лосиного отдельный набор видов. Не распространяем правило на другие
// водоёмы: их справочники неполны и часто пересекаются.
pub(super) fn losinoe_fish(name: &str) -> bool {
    let key = fish_key(name);
    progress::WATERS["losinoe"]
        .iter()
        .any(|n| fish_key(n) == key)
}
impl Book {
    fn maximum(&self) -> usize {
        self.quests.iter().map(|q| q.points).sum()
    }

    fn game_points(&self, user: &Value) -> Option<usize> {
        let score = user[FIELD]["gamePoints"][&self.key].as_u64()?;
        (score <= self.maximum() as u64).then_some(score as usize)
    }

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

#[derive(Default, Clone, PartialEq, Eq, Hash)]
struct PointFilter {
    place: String,
    species: String,
    tackle: gear::Choice,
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
    points: PointFilter,
    weekly: bool,
    limit: usize,
    fallback_limit: usize,
    cache: Option<(u64, i64, usize, usize, PointFilter)>,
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
            self.points = PointFilter {
                place: self.water.clone(),
                ..Default::default()
            };
        }
    }
    fn header(&mut self, ui: &mut Ui, v: &mut View, scan: &capture::PassScan) {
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
            let label = if scan.running { "Остановить" } else { "Сканировать пасс" };
            if ui.button(label)
                .on_hover_text("Открой новогодние задания в РР4. FishPoint с помощью мыши проверит обе ветки, прокрутит списки рыб и закроет пасс. Esc или смена окна остановят сканирование.")
                .clicked() {
                v.action = Action::ScanPass;
            }
            if self.rewards.is_none()
                && ui.ctx().screen_rect().width() < 1020.
                && ui.button("Обновить базу").clicked()
            {
                v.action = Action::Refresh
            }
        });
        if !scan.message.is_empty() {
            ui.colored_label(if scan.running { GOLD } else { c.muted }, &scan.message);
        }
        if self.rewards.is_some() {
            return;
        }
        let book = &BOOKS[self.branch];
        let (local, count) = book.progress(v.user);
        let game = book.game_points(v.user);
        let points = game.unwrap_or(local);
        let target = book.maximum();
        let short = ui.available_width() < 700.;
        ui.horizontal_wrapped(|ui| {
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
                if game.is_some() {
                    format!(
                        "Очки РР4 · в FishPoint отмечено {count} из {}",
                        book.quests.len()
                    )
                } else if short {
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
        if game.is_none() {
            ui.colored_label(c.muted, "Нажми «Сканировать пасс» и открой в РР4 новогодние задания. FishPoint проверит обе ветки, прокрутит списки рыб и закроет пасс.");
        } else if local != points {
            ui.colored_label(
                c.muted,
                format!("По отметкам {local} очк. · Нажми «Сканировать пасс» для сверки с РР4."),
            );
        }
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
                self.points.place = self.water.clone();
                self.points.species.clear()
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
    pub fn show(
        &mut self,
        ui: &mut Ui,
        v: &mut View,
        recovery: &Recovery,
        scan: &capture::PassScan,
    ) {
        let wide = ui.available_width() >= 910.;
        if wide {
            self.detail = false
        }
        self.header(ui, v, scan);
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
                        self.details(ui, v, book, recovery);
                    },
                );
            });
        } else if self.detail {
            if chrome::back_button(ui, "К заданиям").clicked() {
                self.detail = false
            }
            self.details(ui, v, book, recovery);
        } else {
            self.list(ui, v, book, &list, false)
        }
    }
    fn details(&mut self, ui: &mut Ui, v: &mut View, book: &Book, recovery: &Recovery) {
        let q = &book.quests[self.selected - 1];
        let c = colors(ui);
        let id = (self.branch, q.number);
        if !self.points.place.is_empty() && v.db.name(&self.points.place).is_empty() {
            self.points.place.clear()
        }
        let mut stamp = (
            v.revision,
            v.now / 60_000,
            self.branch,
            q.number,
            self.points.clone(),
        );
        if self.cache.as_ref() != Some(&stamp) {
            let skip = self.tracker.excluded(book, v.user, q);
            self.matches = matching::find(v.db, q, &self.points, v.now, skip, v.rigs);
            if !self.points.species.is_empty()
                && !self.matches.species.contains(&self.points.species)
            {
                self.points.species.clear();
                stamp.4.species.clear();
                self.matches = matching::find(v.db, q, &self.points, v.now, skip, v.rigs);
            }
            self.cache = Some(stamp);
        }
        let salt = egui::Id::new(("quest_detail", id, &self.points, self.weekly));
        ScrollArea::vertical()
            .id_salt(salt)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 5.);
                self.summary(ui, v, book, q);
                recovery.show(ui, v, book, q);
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
            "Показаны отчёты о ловле на мах, с глухой оснасткой и с карповой волосяной без указания клипсы и катушки. Проверь удилище, леску и вес рыбы в посте."
        } else if q.method == "shore" {
            "Показаны отчёты о ловле с берега. Проверь место ловли в посте."
        } else if q.gear_filter() {
            "Точки отобраны по снасти из отчёта. Вес рыбы и дополнительные условия проверь в посте."
        } else {
            "Вес и время проверь в посте. В отчётах игроков могут быть указаны не все условия задания."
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
                } else if self.points.tackle != gear::Choice::All && other.is_empty() {
                    "По выбранной снасти отчётов нет. Выбери другую снасть или «Все подходящие»."
                } else if q.gear_filter() && other.is_empty() {
                    "Нет отчётов с подходящей снастью. Посты без данных о нужном способе ловли, оснастке или наживке скрыты."
                } else {
                    "Нет точек по заданным условиям."
                },
            );
        }
        points(ui, v, shown, &mut self.limit);
        if !other.is_empty() {
            let title = format!("Другие условия или мало данных · {}", other.len());
            let note = "Здесь ловили нужные виды. Время, вес или трофейность могут отличаться от условий задания.";
            egui::CollapsingHeader::new(title)
                .id_salt(("other", id, self.weekly, &self.points))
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
        ui.horizontal_wrapped(|ui| {
            if q.waters.len() != 1 {
                let old = self.points.place.clone();
                water_picker(ui, "quest_place", v.db, &mut self.points.place, Some(q));
                if old != self.points.place {
                    self.points.species.clear();
                    changed = true;
                }
            }
            let choices = gear::Choice::options(q);
            if !choices.is_empty() {
                let old = self.points.tackle;
                ComboBox::from_id_salt("quest_tackle")
                    .width(221.)
                    .truncate()
                    .selected_text(format!("Снасть · {}", old.label()))
                    .show_ui(ui, |ui| {
                        for &choice in choices {
                            ui.selectable_value(&mut self.points.tackle, choice, choice.label());
                        }
                    });
                changed |= old != self.points.tackle;
            }
            if self.matches.species.len() > 1 {
                let old = self.points.species.clone();
                let label = if self.points.species.is_empty() {
                    "Все виды"
                } else {
                    &self.points.species
                };
                ComboBox::from_id_salt("quest_species")
                    .width(222.)
                    .truncate()
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.points.species, String::new(), "Все виды");
                        for f in &self.matches.species {
                            ui.selectable_value(&mut self.points.species, f.clone(), f);
                        }
                    });
                changed |= old != self.points.species;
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
            let kit = builds::best_rig(post, v.rigs).unwrap_or(Value::Null);
            let line = [
                ("bait", "Наживка"),
                ("lureset", "Приманка"),
                ("clip", "Клипса"),
                ("depth", "Глубина"),
                ("speed", "Скорость"),
                ("gametime", "Игровое время"),
                ("method", "Способ"),
                ("rig", "Оснастка"),
                ("rod", "Удилище"),
                ("class", "Класс"),
                ("reel", "Катушка"),
                ("line", "Леска"),
            ]
            .into_iter()
            .filter_map(|(k, label)| {
                let part = match k {
                    "rod" => "name",
                    "lureset" => "lure",
                    _ => k,
                };
                let x = gear::field(post, &kit, k, part);
                (!x.is_empty()).then(|| format!("{label}  {x}"))
            })
            .collect::<Vec<_>>()
            .join("   ·   ");
            if !line.is_empty() {
                ui.label(line);
            }
            if !r.missing.is_empty() {
                ui.colored_label(GOLD, format!("Проверь в посте · {}", r.missing.join(", ")));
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
