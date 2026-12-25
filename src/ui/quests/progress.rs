//! Промежуточный улов хранится отдельно от галочек полного выполнения.
use super::*;
use std::collections::{BTreeMap, HashSet};

// Справочник видов по водоёмам (ФармТроф, декабрь 2026).
// Отсутствие свежих постов не должно мешать отметить вид в чек-листе.
pub(super) static WATERS: LazyLock<BTreeMap<String, Vec<String>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("species.json")).expect("виды по водоёмам"));

pub(super) fn fill_choices(books: &mut [Book]) {
    let all: BTreeMap<String, String> =
        serde_json::from_slice(crate::web("cafe-fish.json").unwrap()).unwrap();
    for q in books
        .iter_mut()
        .flat_map(|b| &mut b.quests)
        .filter(|q| q.species_goal > 0)
    {
        let mut add = |name: &String| {
            q.choices
                .entry(fish_key(name))
                .or_insert_with(|| name.clone());
        };
        if !q.fish.is_empty() {
            q.fish.iter().for_each(add);
        } else if q.waters.is_empty() {
            for name in all.keys().filter(|n| n.chars().any(char::is_lowercase)) {
                add(name)
            }
        } else {
            for w in &q.waters {
                WATERS[w].iter().for_each(&mut add);
            }
        }
    }
}

impl Book {
    pub(super) fn entry<'a>(&self, user: &'a Value, q: &Quest) -> &'a Value {
        &user[FIELD]["progress"][&self.key][q.number.to_string()]
    }
    fn count(&self, user: &Value, q: &Quest) -> usize {
        let entry = self.entry(user, q);
        if q.species_goal > 0 {
            arr(entry).len()
        } else {
            entry.as_u64().unwrap_or_default() as usize
        }
    }
    // Учитываем счётчик пасса только для показа. Для правил зачёта,
    // переноса в другие задания и фильтра точек нужны реальные названия.
    fn visible_count(&self, user: &Value, q: &Quest) -> usize {
        let n = self.count(user, q);
        if q.species_goal == 0 {
            return n;
        }
        let pass = user[FIELD]["passCount"][&self.key][q.number.to_string()]
            .as_u64()
            .unwrap_or_default() as usize;
        if pass <= q.species_goal && (pass < q.species_goal || self.done(user, q)) {
            n.max(pass)
        } else {
            n
        }
    }
    pub(super) fn filled(&self, user: &Value, q: &Quest) -> bool {
        let goal = q.species_goal.max(q.grams_goal);
        goal > 0 && self.count(user, q) >= goal
    }
    pub(super) fn check(
        &self,
        ui: &mut Ui,
        user: &Value,
        q: &Quest,
        done: &mut bool,
        label: String,
    ) -> bool {
        let full = self.filled(user, q);
        let source = self.automatic(user, q)["done"].as_str();
        let hint = if !full && let Some(source) = source {
            format!("Зачтено автоматически. Измени улов в «{source}»")
        } else if !full {
            "Отметить выполнение".to_owned()
        } else if q.species_goal > 0 {
            "Чтобы снять отметку, убери вид из улова".to_owned()
        } else {
            "Чтобы снять отметку, измени общий вес".to_owned()
        };
        ui.add_enabled(!full && source.is_none(), egui::Checkbox::new(done, label))
            .on_disabled_hover_text(&hint)
            .on_hover_text(hint)
            .changed()
    }
    pub(super) fn partial_label(&self, user: &Value, q: &Quest) -> Option<String> {
        if q.grams_goal > 0 && self.done(user, q) && !self.filled(user, q) {
            return Some(format!("Вес не менее {} г", q.grams_goal));
        }
        if q.species_goal > 0 || q.grams_goal > 0 {
            let n = self.visible_count(user, q);
            if n > 0 {
                return Some(if q.species_goal > 0 {
                    format!("Поймано  {n} / {} видов", q.species_goal)
                } else {
                    format!("Вес  {n} / {} г", q.grams_goal)
                });
            }
        }
        None
    }
    pub(super) fn set_entry(&self, user: &mut Value, q: &Quest, entry: Value) {
        let was_full = self.filled(user, q);
        let mut node = &mut *user;
        for key in [FIELD, "progress", &self.key] {
            if !node[key].is_object() {
                node[key] = json!({})
            }
            node = &mut node[key];
        }
        node[q.number.to_string()] = entry;
        let full = self.filled(user, q);
        if full || was_full {
            self.mark(user, q, full);
        }
    }
    pub(super) fn toggle(&self, user: &mut Value, q: &Quest, name: &str) {
        let mut items = arr(self.entry(user, q)).to_vec();
        let key = fish_key(name);
        let Some(canonical) = q.choices.get(&key) else {
            return;
        };
        let existing = items.iter().position(|v| fish_key(s(v)) == key);
        if let Some(i) = existing {
            items.remove(i);
            if let Some(records) = user
                .get_mut(FIELD)
                .and_then(|v| v.get_mut("passFish"))
                .and_then(|v| v.get_mut(&self.key))
                .and_then(|v| v.get_mut(q.number.to_string()))
                .and_then(Value::as_object_mut)
            {
                records.remove(canonical);
            }
        } else if items.len() < q.species_goal {
            items.push(json!(canonical));
        } else {
            return;
        }
        // Ручное изменение или новая поимка могут быть свежее сканирования.
        // Не теряем ещё не распознанные виды при добавлении названия.
        if let Some(counts) = user[FIELD]
            .get_mut("passCount")
            .and_then(|v| v.get_mut(&self.key))
            .and_then(Value::as_object_mut)
        {
            let id = q.number.to_string();
            if existing.is_some()
                || counts
                    .get(&id)
                    .and_then(Value::as_u64)
                    .is_some_and(|n| n <= items.len() as u64)
            {
                counts.remove(&id);
            }
        }
        self.set_entry(user, q, Value::Array(items));
    }
    pub(super) fn merge_progress(&self, user: &mut Value, incoming: &Value, q: &Quest) {
        let entry = self.entry(incoming, q);
        if q.species_goal > 0 && entry.is_array() {
            let mut merged = arr(self.entry(user, q)).to_vec();
            let mut keys: HashSet<_> = merged.iter().map(|f| fish_key(s(f))).collect();
            for name in arr(entry).iter().filter_map(Value::as_str) {
                if merged.len() >= q.species_goal {
                    break;
                }
                let key = fish_key(name);
                if let Some(f) = q.choices.get(&key)
                    && keys.insert(key)
                {
                    merged.push(json!(f));
                }
            }
            if merged.len() > self.count(user, q) {
                self.set_entry(user, q, Value::Array(merged));
            }
        } else if q.grams_goal > 0
            && let Some(n) = entry.as_u64()
            && n <= u32::MAX as u64
            && n as usize > self.count(user, q)
        {
            self.set_entry(user, q, json!(n));
        }
    }
}

#[derive(Default)]
pub(super) struct Tracker {
    editing: bool,
    query: String,
    show_caught: bool,
    only_missing: bool,
    grams: String,
}

fn show_fish(ui: &mut Ui, v: &View, name: &str, record: &Value) {
    if let Some(g) = record["grams"].as_u64() {
        let mut parts = vec![format!("{name} · {g} г")];
        let cm = s(&record["cm"]);
        if !cm.is_empty() {
            parts.push(format!("{cm} см"));
        }
        for part in [
            v.db.name(s(&record["water"])),
            s(&record["rig"]),
            s(&record["bait"]),
        ] {
            if !part.is_empty() {
                parts.push(part.to_owned());
            }
        }
        ui.label(parts.join(" · "));
    }
}

impl Tracker {
    pub(super) fn excluded<'a>(&self, book: &Book, user: &'a Value, q: &Quest) -> &'a [Value] {
        if self.show_caught || q.species_goal == 0 {
            &[]
        } else {
            arr(book.entry(user, q))
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        v: &mut View,
        book: &Book,
        q: &Quest,
        matches: &matching::Matches,
    ) -> bool {
        let goal = q.species_goal.max(q.grams_goal);
        if q.species_goal == 0 {
            let fish = arr(&v.user[FIELD]["passRows"][&book.key][q.number.to_string()]);
            if !fish.is_empty() {
                ui.collapsing("Поимки из пасса РР4", |ui| {
                    for record in fish {
                        show_fish(ui, v, s(&record["name"]), record);
                    }
                });
            }
        }
        if goal == 0 {
            return false;
        }
        if q.grams_goal > 0 && book.done(v.user, q) && !book.filled(v.user, q) {
            ui.colored_label(DONE_TEXT, format!("Цель достигнута · не менее {goal} г"));
            return false;
        }
        let count = book.visible_count(v.user, q);
        let left = goal.saturating_sub(count);
        let c = colors(ui);
        let mut refresh = false;
        card(ui).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let title = if q.species_goal > 0 {
                    format!("Виды  {count} / {goal}")
                } else {
                    format!("Вес  {count} / {goal} г")
                };
                ui.label(RichText::new(title).font(bold(ui, 17.)));
                ui.add(
                    egui::ProgressBar::new(count as f32 / goal as f32)
                        .desired_width(105.)
                        .desired_height(8.)
                        .fill(DONE_BORDER),
                );
                if left == 0 {
                    ui.colored_label(DONE_TEXT, "Цель достигнута");
                } else if q.species_goal > 0 {
                    ui.colored_label(c.muted, format!("Осталось {left}"));
                } else {
                    ui.colored_label(c.muted, format!("Осталось {left} г"));
                }
                if q.species_goal > 0
                    && ui
                        .button(if self.editing {
                            "Свернуть"
                        } else {
                            "Отметить виды"
                        })
                        .clicked()
                {
                    self.editing = !self.editing;
                    self.query.clear();
                    self.only_missing = false;
                }
            });
            if q.grams_goal > 0 {
                self.weight(ui, v, book, q, count);
                return;
            }
            let caught = arr(book.entry(v.user, q));
            if count > caught.len() {
                ui.colored_label(c.muted, format!("По пассу РР4 · {count}. Известно названий · {}. Чтобы дочитать названия, нажми «Сканировать пасс».", caught.len()));
            }
            let auto = &book.automatic(v.user, q)["species"];
            if !caught.is_empty() {
                let names = caught
                    .iter()
                    .map(|name| {
                        let name = s(name);
                        if let Some(source) = auto[name].as_str() {
                            format!("{name} (из «{source}»)")
                        } else if let Some(grams) = v.user[FIELD]["passFish"][&book.key]
                            [q.number.to_string()][name]["grams"]
                            .as_u64()
                        {
                            format!("{name} ({grams} г)")
                        } else {
                            name.to_owned()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                ui.colored_label(DONE_TEXT, format!("Пойманы · {names}"));
                let info = &v.user[FIELD]["passFish"][&book.key][q.number.to_string()];
                if info.as_object().is_some_and(|m| !m.is_empty()) {
                    ui.collapsing("Поимки из пасса РР4", |ui| {
                        for item in caught {
                            let name = s(item);
                            let record = &info[name];
                            show_fish(ui,v,name,record);
                        }
                    });
                }
            }
            if left > 0 {
                let mut options = Vec::new();
                for point in &matches.points {
                    if point.other_gear {
                        break;
                    }
                    for name in point.fish.split(", ") {
                        if let Some(f) = q.choices.get(&fish_key(name))
                            && !caught.iter().any(|v| v == f)
                            && !options.contains(&f.as_str())
                        {
                            options.push(f.as_str());
                        }
                    }
                    if options.len() >= 4 {
                        break;
                    }
                }
                if q.choices.len() == goal {
                    options = q
                        .choices
                        .values()
                        .filter(|name| !caught.iter().any(|v| s(v) == name.as_str()))
                        .map(String::as_str)
                        .collect();
                    ui.label(format!("Нужно поймать · {}", options.join(", ")));
                } else if !options.is_empty() {
                    options.truncate(4);
                    ui.label(format!("Можно поймать · {}", options.join(", ")));
                }
            }
            if self.editing {
                ui.separator();
                if let Some(name) = self.picker(ui, q, caught, auto) {
                    credit::edit(v, |user| book.toggle(user, q, &name));
                    if book.filled(v.user, q) {
                        self.only_missing = false;
                    }
                    refresh = true;
                }
            }
            if count > 0
                && ui
                    .checkbox(&mut self.show_caught, "Показывать точки пойманных видов")
                    .changed()
            {
                refresh = true;
            }
        });
        refresh
    }

    fn picker(&mut self, ui: &mut Ui, q: &Quest, caught: &[Value], auto: &Value) -> Option<String> {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(220.)
                    .hint_text("Найти вид…"),
            );
            if !self.query.is_empty() && ui.button("×").clicked() {
                self.query.clear();
            }
            ui.checkbox(&mut self.only_missing, "Только непойманные");
        });
        let needle = fish_key(self.query.trim());
        let mut chosen = None;
        let cols = ((ui.available_width() / 275.) as usize).clamp(1, 4);
        let rows = q
            .choices
            .iter()
            .filter(|(k, name)| {
                k.contains(&needle)
                    && (!self.only_missing || !caught.iter().any(|v| s(v) == name.as_str()))
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            ui.label("В этом списке такого вида нет.");
        }
        ScrollArea::vertical()
            .id_salt(("catch_list", q.number, &self.query, self.only_missing))
            .max_height(232.)
            .show(ui, |ui| {
                for row in rows.chunks(cols) {
                    ui.columns(cols, |columns| {
                        for (col, (_, name)) in columns.iter_mut().zip(row) {
                            let mut on = caught.iter().any(|x| s(x) == name.as_str());
                            let label = RichText::new(name.as_str()).color(if on {
                                DONE_TEXT
                            } else {
                                colors(col).text
                            });
                            let source = auto[name.as_str()].as_str();
                            let response = col.add_enabled(
                                source.is_none() && (on || caught.len() < q.species_goal),
                                egui::Checkbox::new(&mut on, label),
                            );
                            if let Some(source) = source {
                                response.on_disabled_hover_text(format!(
                                    "Зачтено из «{source}». Сними отметку там"
                                ));
                            } else if response.changed() {
                                chosen = Some(name.to_string());
                            }
                        }
                    });
                }
            });
        chosen
    }

    fn weight(&mut self, ui: &mut Ui, v: &mut View, book: &Book, q: &Quest, total: usize) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.grams)
                    .desired_width(105.)
                    .hint_text("Вес, г"),
            );
            let grams = self.grams.trim().parse::<u32>().ok();
            let sum = grams.and_then(|n| (total as u32).checked_add(n));
            let add = ui
                .add_enabled(
                    sum.is_some() && grams != Some(0),
                    egui::Button::new("Прибавить"),
                )
                .clicked();
            let set = ui
                .add_enabled(grams.is_some(), egui::Button::new("Задать итог"))
                .clicked();
            if (add || set)
                && let Some(n) = if add { sum } else { grams }
            {
                credit::edit(v, |user| book.set_entry(user, q, json!(n)));
                self.grams.clear();
                ui.ctx().request_repaint();
            }
            if !self.grams.is_empty() && sum.is_none() {
                ui.colored_label(GOLD, "Введи целые граммы");
            }
        });
    }
}
