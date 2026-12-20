//! Журнал хранится в массиве user.json/journal, в формате экспорта FishPoint 1.9.
use super::{Action, GOLD, View, arr, card, chrome, colors, norm, spots};
use crate::journal_photos;
use chrono::{Local, NaiveDate};
use egui::{Color32, ComboBox, Modal, RichText, ScrollArea, TextEdit, Ui, vec2};
use regex::Regex;
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, sync::LazyLock};

mod attachment;
mod catalog;
mod clipboard;
mod search;
mod setup;
use setup::Setup;

const BITES: [&str; 6] = [
    "Не отмечен",
    "Не клевало",
    "Слабый",
    "Средний",
    "Хороший",
    "Отличный",
];

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("").trim()
}

fn positive(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .filter(|n| (1..=9_007_199_254_740_991).contains(n))
}

fn coord(value: &str) -> Option<String> {
    static COORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([0-9]{1,3})\s*[:,.\s-]\s*([0-9]{1,3})$").unwrap());
    if value.trim().is_empty() {
        return Some(String::new());
    }
    let m = COORD.captures(value.trim())?;
    Some(format!(
        "{}:{}",
        m[1].parse::<u16>().ok()?,
        m[2].parse::<u16>().ok()?
    ))
}

fn valid_row(row: &Value) -> Option<Value> {
    let id = text(&row["id"]);
    let water = text(&row["water"]);
    let valid_id = |s: &str| {
        (1..=80).contains(&s.len())
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    };
    if !valid_id(id) || !valid_id(water) || water.bytes().any(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let ts = positive(&row["ts"])?;
    let minutes = positive(&row["minutes"])?;
    let date = text(&row["date"]);
    if NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()?
        .to_string()
        != date
    {
        return None;
    }
    let trimmed = |value: &Value, n| text(value).chars().take(n).collect::<String>();
    let mut catches = Vec::new();
    for fish in row["catches"].as_array()? {
        let name = trimmed(&fish["fish"], 100);
        if name.is_empty() {
            return None;
        }
        let count = positive(&fish["count"])?;
        let bait = trimmed(&fish["bait"], 120);
        let mut item = if fish["trophy"] == true {
            if !fish["weight"].is_null() && fish["weight"].as_f64()? <= 0.0 {
                return None;
            }
            if !fish["coord"].is_null() && !fish["coord"].is_string() {
                return None;
            }
            let coord = coord(text(&fish["coord"]))?;
            json!({"fish":name, "bait":bait, "count":1, "trophy":true, "weight":fish["weight"], "coord":coord})
        } else {
            json!({"fish":name, "bait":bait, "count":count})
        };
        Setup::from_row(fish).write(&mut item);
        catches.push(item);
    }
    let bite = text(&row["bite"]);
    let bite = if BITES.contains(&bite) {
        bite
    } else {
        BITES[0]
    };
    let silver = row["silver"].is_number().then_some(&row["silver"]);
    let mut result = json!({"id":id, "water":water, "ts":ts, "date":date, "minutes":minutes, "silver":silver,
        "bite":bite, "catches":catches, "note":trimmed(&row["note"],2000)});
    let photos = journal_photos::ids(row).ok()?;
    if let Some(cover) = photos.first() {
        result["photo"] = json!(cover);
        if photos.len() > 1 {
            result["photos"] = json!(photos);
        }
    }
    Some(result)
}

/// При повторном импорте одного файла записи не дублируются.
pub fn merge(dest: &mut Value, incoming: &Value) -> usize {
    let Some(rows) = incoming.as_array() else {
        return 0;
    };
    if dest.is_null() {
        *dest = json!([]);
    }
    let Some(saved) = dest.as_array_mut() else {
        return 0;
    };
    let mut ids: HashMap<_, _> = saved
        .iter()
        .enumerate()
        .map(|(i, row)| (text(&row["id"]).to_owned(), i))
        .collect();
    let initial = saved.len();
    for row in rows.iter().filter_map(valid_row) {
        let id = text(&row["id"]);
        if let Some(&i) = ids.get(id) {
            if row["ts"].as_u64() > saved[i]["ts"].as_u64() {
                saved[i] = row;
            }
        } else {
            ids.insert(id.to_owned(), saved.len());
            saved.push(row);
        }
    }
    saved.len() - initial
}

#[derive(Default)]
struct Totals {
    trips: usize,
    count: u128,
    trophies: usize,
    minutes: u128,
    paid: u128,
    cents: f64,
}

impl Totals {
    fn add(&mut self, trip: &Value) {
        self.trips += 1;
        let minutes = trip["minutes"].as_u64().unwrap_or_default() as u128;
        self.minutes += minutes;
        if let Some(silver) = trip["silver"].as_f64() {
            self.paid += minutes;
            self.cents += (silver * 100.0).round();
        }
        for item in trip["catches"].as_array().into_iter().flatten() {
            if item["trophy"] == true {
                self.trophies += 1;
                self.count += 1;
            } else {
                self.count += item["count"].as_u64().unwrap_or_default() as u128;
            }
        }
    }

    fn silver(&self) -> Option<f64> {
        (self.paid > 0).then_some(self.cents / 100.0)
    }

    fn rate(&self) -> Option<f64> {
        self.silver().map(|silver| silver * 60.0 / self.paid as f64)
    }
}

fn duration(minutes: u128) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} мин"),
        (h, 0) => format!("{h} ч"),
        (h, m) => format!("{h} ч {m} мин"),
    }
}

fn amount(value: f64, precision: usize) -> String {
    format!("{value:.precision$}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

fn decimal(value: &str, weight: bool) -> Result<Option<f64>, &'static str> {
    let v = value
        .split_whitespace()
        .collect::<String>()
        .replace(',', ".");
    if v.is_empty() {
        return Ok(None);
    }
    let msg = if weight {
        "Введите вес в килограммах, например 4,250"
    } else {
        "Введите доход в серебре, например 120,50"
    };
    let unsigned = if weight {
        &v
    } else {
        v.strip_prefix('-').unwrap_or(&v)
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    if whole.is_empty()
        || fraction.is_empty()
        || fraction.len() > if weight { 3 } else { 2 }
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(msg);
    }
    let number = v.parse::<f64>().map_err(|_| msg)?;
    if number.is_finite() && (!weight || number > 0.0) {
        Ok(Some(number))
    } else {
        Err(msg)
    }
}

#[derive(Clone, Default, PartialEq)]
struct Catch {
    fish: String,
    count: String,
    bait: String,
    setup: Setup,
    trophy: bool,
    coord: String,
    weight: String,
}

impl Catch {
    fn new(trophy: bool) -> Self {
        Self {
            trophy,
            count: "1".into(),
            ..Self::default()
        }
    }

    fn read(&self) -> Result<Value, &'static str> {
        let fish = self.fish.trim();
        let bait = self.bait.trim();
        if fish.is_empty() {
            return Err("Укажите вид рыбы в каждой строке");
        }
        let mut item = if self.trophy {
            let weight = decimal(&self.weight, true)?;
            let coord = coord(&self.coord).ok_or("Введите координаты трофея, например 60:112")?;
            json!({"fish":fish,"count":1,"bait":bait,"trophy":true,"coord":coord,"weight":weight})
        } else {
            let count = self
                .count
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("Количество рыбы должно быть целым числом больше нуля")?;
            json!({"fish":fish,"count":count,"bait":bait})
        };
        self.setup.write(&mut item);
        Ok(item)
    }
}

#[derive(Clone, PartialEq)]
struct Draft {
    id: String,
    water: String,
    date: String,
    bite: String,
    minutes: String,
    silver: String,
    note: String,
    photos: Vec<String>,
    catches: Vec<Catch>,
}

fn display_date(raw: &str) -> String {
    raw.split('-').rev().collect::<Vec<_>>().join(".")
}

impl Draft {
    fn new(water: &str, row: Option<&Value>) -> Self {
        let old = row.unwrap_or(&Value::Null);
        let number = |x: &Value| {
            x.as_f64()
                .map(|n| n.to_string().replace('.', ","))
                .unwrap_or_default()
        };
        Self {
            id: text(&old["id"]).to_owned(),
            water: old["water"].as_str().unwrap_or(water).to_owned(),
            date: old["date"]
                .as_str()
                .map(display_date)
                .unwrap_or_else(|| Local::now().format("%d.%m.%Y").to_string()),
            bite: old["bite"].as_str().unwrap_or(BITES[0]).to_owned(),
            minutes: positive(&old["minutes"]).unwrap_or(60).to_string(),
            silver: number(&old["silver"]),
            note: text(&old["note"]).to_owned(),
            photos: journal_photos::ids(old).unwrap_or_default(),
            catches: arr(&old["catches"])
                .iter()
                .map(|c| Catch {
                    fish: text(&c["fish"]).to_owned(),
                    bait: text(&c["bait"]).to_owned(),
                    setup: Setup::from_row(c),
                    trophy: c["trophy"] == true,
                    coord: text(&c["coord"]).to_owned(),
                    weight: number(&c["weight"]),
                    count: positive(&c["count"]).unwrap_or(1).to_string(),
                })
                .collect(),
        }
    }

    fn read(&self) -> Result<Value, &'static str> {
        if self.water.is_empty() {
            return Err("Выберите водоём");
        }
        let now = Local::now();
        let date = NaiveDate::parse_from_str(self.date.trim(), "%d.%m.%Y")
            .or_else(|_| NaiveDate::parse_from_str(self.date.trim(), "%Y-%m-%d"))
            .map_err(|_| "Укажите дату в формате ДД.ММ.ГГГГ")?;
        if date > now.date_naive() {
            return Err("Дата рыбалки не может быть в будущем");
        }
        let minutes = self
            .minutes
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("Введите длительность рыбалки в целых минутах")?;
        let silver = decimal(&self.silver, false)?;
        let catches = self
            .catches
            .iter()
            .map(Catch::read)
            .collect::<Result<Vec<_>, _>>()?;
        let id = if self.id.is_empty() {
            format!(
                "fp-{:x}-{:x}",
                std::process::id(),
                now.timestamp_nanos_opt().unwrap_or_default()
            )
        } else {
            self.id.clone()
        };
        valid_row(
            &json!({"id":id,"ts":now.timestamp_millis(),"water":self.water,"date":date.to_string(),
            "minutes":minutes,"silver":silver,"bite":self.bite,"note":self.note,"photos":self.photos,"catches":catches}),
        )
        .ok_or("Проверьте значения полей")
    }
}

type Waters<'a> = Vec<(&'a str, &'a str)>;

fn waters<'a>(db: &'a [Value], rows: &'a [Value]) -> Waters<'a> {
    let mut list: Waters<'_> = db
        .iter()
        .map(|w| (text(&w["slug"]), text(&w["name"])))
        .collect();
    for row in rows {
        let slug = text(&row["water"]);
        if !slug.is_empty() && !list.iter().any(|(s, _)| *s == slug) {
            list.push((slug, slug));
        }
    }
    list
}

fn matches(row: &Value, name: &str, terms: &[&str]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let date = text(&row["date"]);
    let display = display_date(date);
    let mut gear = Vec::new();
    let mut fields = vec![name, date, &display, text(&row["bite"]), text(&row["note"])];
    for item in arr(&row["catches"]) {
        fields.extend([text(&item["fish"]), text(&item["coord"])]);
        let setup = Setup::from_row(item);
        gear.push(setup.summary(text(&item["bait"])));
        gear.extend(setup.components());
        if item["trophy"] == true {
            fields.push("трофей");
        }
    }
    fields.extend(gear.iter().map(String::as_str));
    let haystack = norm(&fields.join(" "));
    terms.iter().all(|term| haystack.contains(term))
}

struct Editor {
    original: Draft,
    draft: Draft,
    species: Vec<String>,
    discard: bool,
    error: Option<&'static str>,
    attachment: attachment::Attachment,
}

impl Editor {
    fn new(water: &str, fish: &[String], rows: &[Value], row: Option<&Value>) -> Self {
        let draft = Draft::new(water, row);
        let mut species: Vec<_> = fish
            .iter()
            .cloned()
            .chain(
                rows.iter()
                    .flat_map(|trip| arr(&trip["catches"]))
                    .map(|c| text(&c["fish"]).to_owned()),
            )
            .filter(|s| !s.is_empty())
            .collect();
        species.sort_by_cached_key(|s| norm(s));
        species.dedup();
        Self {
            original: draft.clone(),
            draft,
            species,
            discard: false,
            error: None,
            attachment: Default::default(),
        }
    }
}

#[derive(Default)]
pub(super) struct Journal {
    editor: Option<Editor>,
    delete: Option<(String, String)>,
}

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, limit: usize) {
    ui.colored_label(colors(ui).muted, RichText::new(label).small());
    ui.add(
        TextEdit::singleline(value)
            .margin(egui::Margin::symmetric(8, 5))
            .background_color(colors(ui).bg)
            .hint_text(hint)
            .char_limit(limit)
            .desired_width(f32::INFINITY),
    );
}

fn catch_fields(ui: &mut Ui, item: &mut Catch, species: &[String]) -> bool {
    let mut remove = false;
    ui.horizontal_wrapped(|ui| {
        if item.trophy {
            ui.colored_label(GOLD, "Трофей");
        } else {
            ui.strong("Рыба");
        }
        remove = ui.small_button("Убрать").clicked();
    });
    let wide = item.trophy && ui.available_width() >= 555.;
    ui.columns(if wide { 3 } else { 2 }, |cols| {
        let muted = colors(&cols[0]).muted;
        cols[0].colored_label(muted, RichText::new("Вид рыбы").small());
        search::input(&mut cols[0], &mut item.fish, "Поиск рыбы", species, 100);
        if item.trophy {
            field(&mut cols[1], "Вес, кг", &mut item.weight, "4,250", 10);
            if wide {
                field(&mut cols[2], "Точка", &mut item.coord, "60:112", 12);
            }
        } else {
            field(&mut cols[1], "Количество, шт.", &mut item.count, "1", 15);
        }
    });
    if item.trophy && !wide {
        field(ui, "Точка", &mut item.coord, "60:112", 12);
    }
    item.setup.show(ui, &mut item.bait);
    remove
}

fn select_lake(ui: &mut Ui, draft: &mut Draft, waters: &Waters<'_>) {
    ui.colored_label(colors(ui).muted, RichText::new("Водоём").small());
    let selected = waters
        .iter()
        .find(|(slug, _)| *slug == draft.water)
        .map(|w| w.1)
        .unwrap_or("Выберите водоём");
    ComboBox::from_id_salt("lake")
        .width(ui.available_width())
        .truncate()
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for &(slug, name) in waters {
                ui.selectable_value(&mut draft.water, slug.to_string(), name);
            }
        });
}

fn form(ui: &mut Ui, draft: &mut Draft, waters: &Waters<'_>, species: &[String]) {
    let c = colors(ui);
    let wide = ui.available_width() >= 560.;
    if !wide {
        select_lake(ui, draft, waters);
    }
    let columns = if wide { 3 } else { 2 };
    ui.columns(columns, |cols| {
        if wide {
            select_lake(&mut cols[0], draft, waters);
        }
        field(
            &mut cols[columns - 2],
            "Дата",
            &mut draft.date,
            "ДД.ММ.ГГГГ",
            10,
        );
        let last = &mut cols[columns - 1];
        last.colored_label(c.muted, RichText::new("Клёв").small());
        ComboBox::from_id_salt("bite")
            .width(last.available_width())
            .selected_text(&draft.bite)
            .show_ui(last, |ui| {
                for label in BITES {
                    ui.selectable_value(&mut draft.bite, label.to_owned(), label);
                }
            });
    });
    ui.columns(columns, |cols| {
        field(&mut cols[0], "Время, мин", &mut draft.minutes, "60", 15);
        field(
            &mut cols[1],
            "Доход, серебро",
            &mut draft.silver,
            "Не указан",
            14,
        );
    });
    if let (Ok(Some(silver)), Ok(minutes)) = (
        decimal(&draft.silver, false),
        draft.minutes.trim().parse::<u64>(),
    ) && minutes > 0
    {
        ui.colored_label(
            colors(ui).accent,
            format!(
                "{} серебра в час",
                amount(silver * 60.0 / minutes as f64, 2)
            ),
        );
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Улов").font(super::bold(ui, 16.)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(RichText::new("+ Трофей").color(GOLD)).clicked() {
                draft.catches.push(Catch::new(true));
            }
            if ui.button("+ Рыба").clicked() {
                draft.catches.push(Catch::new(false));
            }
        });
    });
    ui.colored_label(
        c.muted,
        RichText::new(
            "Добавляйте трофеи по одному. Они входят в общий улов. Вес и точка необязательны.",
        )
        .small(),
    );
    let mut remove = None;
    for (n, item) in draft.catches.iter_mut().enumerate() {
        ui.push_id(n, |ui| {
            ui.separator();
            if catch_fields(ui, item, species) {
                remove = Some(n);
            }
        });
    }
    if let Some(i) = remove {
        draft.catches.remove(i);
    }
    ui.separator();
    ui.colored_label(c.muted, RichText::new("Заметка").small());
    ui.add(
        TextEdit::multiline(&mut draft.note)
            .background_color(c.bg)
            .margin(egui::Margin::symmetric(8, 6))
            .desired_rows(2)
            .char_limit(2000)
            .desired_width(f32::INFINITY)
            .hint_text("Что сработало на водоёме"),
    );
}

fn summary(ui: &mut Ui, t: &Totals, color: egui::Color32) {
    let values = [
        ("Рыбалки", t.trips.to_string()),
        ("На воде", duration(t.minutes)),
        ("Улов, шт.", t.count.to_string()),
        ("Трофеи", t.trophies.to_string()),
        (
            "Серебро",
            t.silver().map_or_else(|| "—".into(), |n| amount(n, 2)),
        ),
        (
            "Серебро в час",
            t.rate().map_or_else(|| "—".into(), |n| amount(n, 2)),
        ),
    ];
    card(ui)
        .fill(color)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let n = if ui.available_width() >= 850.0 {
                6
            } else if ui.available_width() >= 450.0 {
                3
            } else {
                2
            };
            for row in values.chunks(n) {
                ui.columns(n, |cols| {
                    for (col, (title, value)) in cols.iter_mut().zip(row) {
                        col.colored_label(colors(col).muted, *title);
                        col.label(
                            RichText::new(value)
                                .color(if *title == "Трофеи" {
                                    GOLD
                                } else {
                                    colors(col).text
                                })
                                .size(19.0)
                                .strong(),
                        );
                    }
                });
            }
        })
        .response
        .on_hover_text("Среднее за час учитывает только рыбалки с указанным доходом");
}

fn entry(
    ui: &mut Ui,
    trip: &Value,
    action: &mut Action,
    images: &mut super::Images,
    color: egui::Color32,
) -> (bool, bool) {
    let mut t = Totals::default();
    t.add(trip);
    let mut edit = false;
    let mut delete = false;
    card(ui).fill(color).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(display_date(text(&trip["date"])))
                    .size(19.0)
                    .strong()
                    .color(colors(ui).text),
            );
            ui.colored_label(colors(ui).muted, duration(t.minutes));
            match text(&trip["bite"]) {
                "" | "Не отмечен" => {}
                "Не клевало" => {
                    ui.colored_label(colors(ui).muted, BITES[1]);
                }
                x => {
                    ui.colored_label(colors(ui).accent, format!("{x} клёв"));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.strong(if t.count == 0 {
                "Без улова".to_owned()
            } else {
                format!("Улов · {} шт.", t.count)
            });
            if let (Some(silver), Some(rate)) = (t.silver(), t.rate()) {
                ui.colored_label(
                    colors(ui).accent,
                    format!("{} серебра · {} в час", amount(silver, 2), amount(rate, 2)),
                );
            }
        });
        if t.count > 0 {
            ui.separator();
        }
        for (i, item) in arr(&trip["catches"]).iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let trophy = item["trophy"] == true;
                if trophy {
                    ui.colored_label(GOLD, "Трофей");
                }
                ui.strong(text(&item["fish"]));
                if trophy {
                    if let Some(weight) = item["weight"].as_f64() {
                        ui.colored_label(GOLD, format!("{} кг", amount(weight, 3)));
                    }
                    let coord = text(&item["coord"]);
                    if !coord.is_empty()
                        && ui
                            .button(coord)
                            .on_hover_text("Скопировать точку трофея")
                            .clicked()
                    {
                        ui.ctx().copy_text(coord.to_owned());
                        *action = Action::Toast("Координаты скопированы".into());
                    }
                } else {
                    ui.label(format!("× {}", item["count"]));
                }
            });
            let setup = Setup::from_row(item);
            let summary = setup.summary(text(&item["bait"]));
            if !summary.is_empty() {
                ui.add(egui::Label::new(RichText::new(summary).color(colors(ui).muted)).wrap());
            }
            let parts = setup.components();
            if !parts.is_empty() {
                egui::CollapsingHeader::new(format!("Компоненты снасти · {}", parts.len()))
                    .id_salt((text(&trip["id"]), i))
                    .show(ui, |ui| {
                        for label in parts {
                            ui.add(egui::Label::new(label).wrap());
                        }
                    });
            }
        }
        let note = text(&trip["note"]);
        if !note.is_empty() {
            ui.separator();
            ui.label(note);
        }
        if let Ok(ids) = journal_photos::ids(trip) {
            ui.push_id(text(&trip["id"]), |ui| {
                attachment::album(ui, images, &ids, action)
            });
        }
        ui.horizontal_wrapped(|ui| {
            edit = ui.button("Изменить").clicked();
            delete = ui.button("Удалить").clicked();
        });
    });
    (edit, delete)
}

fn water_cards(
    ui: &mut Ui,
    choices: &Waters<'_>,
    stats: &HashMap<&str, Totals>,
    images: &mut super::Images,
    action: &mut Action,
) {
    let columns = spots::water_columns(ui.ctx().screen_rect().width());
    let rows = choices.len().div_ceil(columns);
    let gap = if columns <= 2 { 8. } else { 14. };
    ui.spacing_mut().item_spacing = vec2(gap, gap);
    let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
    let fit = ((ui.available_height() + gap) / rows as f32 - gap).floor();
    let size = vec2(width, fit.clamp(145., (width / 1.48).max(160.).round()));
    for row in choices.chunks(columns) {
        ui.horizontal(|ui| {
            for &(slug, name) in row {
                let totals = stats.get(slug);
                let subtitle = totals.map(|t| {
                    let trophies = spots::plural(t.trophies, ["трофей", "трофея", "трофеев"]);
                    format!("{} шт.  ·  {trophies}", t.count)
                });
                let (rect, button) =
                    spots::water_tile(ui, images, size, slug, name, subtitle.as_deref());
                if let Some(t) = totals {
                    spots::badge(
                        ui,
                        rect.min + vec2(14., 14.),
                        &spots::plural(t.trips, ["рыбалка", "рыбалки", "рыбалок"]),
                        colors(ui).accent,
                    );
                }
                if button.clicked() {
                    *action = Action::Water(slug.to_owned());
                }
            }
        });
    }
}

impl Journal {
    pub(super) fn back(&mut self) -> bool {
        if self.delete.take().is_some() {
            return true;
        }
        let Some(editor) = &mut self.editor else {
            return false;
        };
        if editor.attachment.close_picker() {
            return true;
        }
        if editor.draft == editor.original {
            self.editor = None;
        } else {
            editor.discard = !editor.discard;
        }
        true
    }

    fn dialogs(&mut self, ui: &Ui, v: &mut View<'_>, dir: &Path) {
        let screen = ui.ctx().screen_rect().size();
        let width = (screen.x - 68.0).clamp(180.0, 720.0);
        if let Some((id, date)) = &self.delete {
            let mut cancel = false;
            let mut delete = false;
            let modal = Modal::new("journal-delete".into())
                .frame(card(ui))
                .show(ui.ctx(), |ui| {
                    ui.set_width(width.min(420.0));
                    ui.heading("Удалить запись?");
                    ui.label(format!(
                        "Рыбалка за {date} будет удалена вместе с уловом, трофеями и прикреплёнными фото."
                    ));
                    ui.horizontal_wrapped(|ui| {
                        cancel = ui.button("Отмена").clicked();
                        delete = ui
                            .button(RichText::new("Удалить").color(Color32::LIGHT_RED))
                            .clicked();
                    });
                });
            if delete {
                if let Some(rows) = v.user["journal"].as_array_mut() {
                    rows.retain(|row| text(&row["id"]) != id);
                    v.dirty = true;
                    v.action = Action::Toast("Запись удалена".into());
                }
                self.delete = None;
            } else if cancel || modal.backdrop_response.clicked() {
                self.delete = None;
            }
            return;
        }
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if editor
            .attachment
            .show_picker(ui, v.images, &mut editor.draft.photos)
        {
            return;
        }
        let mut save = false;
        let mut cancel = false;
        let mut discard = false;
        let modal = Modal::new("journal-form".into())
            .frame(card(ui).inner_margin(20))
            .show(ui.ctx(), |ui| {
                ui.set_width(width);
                ui.heading(if editor.draft.id.is_empty() {
                    "Новая рыбалка"
                } else {
                    "Изменить запись"
                });
                ui.add_enabled_ui(!editor.discard, |ui| {
                    ScrollArea::vertical()
                        .id_salt(("editor", &editor.original.id))
                        .max_height((screen.y - 215.0).max(95.0))
                        .show(ui, |ui| {
                            let list = waters(&v.db.waters, arr(&v.user["journal"]));
                            form(ui, &mut editor.draft, &list, &editor.species);
                            editor.attachment.show(ui, v, &mut editor.draft.photos);
                        });
                });
                ui.separator();
                if editor.discard {
                    ui.colored_label(GOLD, "Закрыть без сохранения изменений?");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Продолжить").clicked() {
                            editor.discard = false;
                        }
                        discard = ui.button("Не сохранять").clicked();
                    });
                } else {
                    if let Some(message) = &editor.attachment.error {
                        ui.colored_label(Color32::LIGHT_RED, message);
                    }
                    if let Some(message) = editor.error {
                        ui.colored_label(Color32::LIGHT_RED, message);
                    }
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled_ui(!editor.attachment.loading(), |ui| {
                                save = chrome::primary(ui, "Сохранить").clicked();
                            });
                            cancel = ui.button("Отмена").clicked();
                        });
                    });
                }
            });
        if save {
            let row = match editor.draft.read() {
                Ok(row) => row,
                Err(message) => {
                    editor.error = Some(message);
                    return;
                }
            };
            let journal = &mut v.user["journal"];
            if journal.is_null() {
                *journal = json!([]);
            }
            let Some(rows) = journal.as_array_mut() else {
                editor.error =
                    Some("Не удалось прочитать журнал. Экспортируйте данные и проверьте файл.");
                return;
            };
            if !editor.attachment.save(dir, &editor.draft.photos) {
                return;
            }
            if let Some(old) = rows.iter_mut().find(|r| r["id"] == row["id"]) {
                *old = row;
            } else {
                rows.push(row);
            }
            v.user["filters"]["q"] = json!("");
            v.action = Action::Water(editor.draft.water.clone());
            v.dirty = true;
            self.editor = None;
        } else if discard {
            self.editor = None;
        } else if cancel || modal.backdrop_response.clicked() {
            self.back();
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, v: &mut View<'_>, dir: &Path) {
        let color = colors(ui).panel;
        let rows = arr(&v.user["journal"]);
        let list = waters(&v.db.waters, rows);
        let query = norm(text(&v.user["filters"]["q"]));
        let terms = query.split_whitespace().collect::<Vec<_>>();
        let selected = list.iter().find(|w| w.0 == v.water).copied();
        let mut totals = Totals::default();
        let mut by_water: HashMap<&str, Totals> = HashMap::new();
        let mut filtered = Vec::new();
        for row in rows {
            let water = text(&row["water"]);
            if water.is_empty() || selected.is_some_and(|w| w.0 != water) {
                continue;
            }
            let name = list
                .iter()
                .find(|w| w.0 == water)
                .map(|w| w.1)
                .unwrap_or(water);
            if !matches(row, name, &terms) {
                continue;
            }
            totals.add(row);
            by_water.entry(water).or_default().add(row);
            filtered.push(row);
        }
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(!list.is_empty(), |ui| {
                    if chrome::primary(ui, "+ Записать рыбалку").clicked() {
                        self.editor = Some(Editor::new(v.water, &v.db.fish, rows, None));
                    }
                });
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let title = selected.map(|w| w.1).unwrap_or("Журнал рыбалок");
                    ui.add(egui::Label::new(RichText::new(title).heading()).truncate());
                });
            });
        });
        ui.add_space(6.);
        ScrollArea::vertical()
            .id_salt(("journal", v.page, &query))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if totals.trips > 0 {
                    summary(ui, &totals, color);
                }
                if selected.is_some() {
                    filtered.sort_by(|a, b| {
                        text(&b["date"])
                            .cmp(text(&a["date"]))
                            .then(b["ts"].as_u64().cmp(&a["ts"].as_u64()))
                    });
                    if !filtered.is_empty() {
                        let columns = ((ui.available_width() / 440.0) as usize)
                            .clamp(1, 4)
                            .min(filtered.len());
                        for chunk in filtered.chunks(columns) {
                            ui.columns(columns, |cols| {
                                for (col, row) in cols.iter_mut().zip(chunk) {
                                    let (edit, delete) =
                                        entry(col, row, &mut v.action, v.images, color);
                                    if edit {
                                        self.editor =
                                            Some(Editor::new(v.water, &v.db.fish, rows, Some(row)));
                                    }
                                    if delete {
                                        self.delete = Some((
                                            text(&row["id"]).to_owned(),
                                            display_date(text(&row["date"])),
                                        ));
                                    }
                                }
                            });
                        }
                        return;
                    }
                } else {
                    let mut choices: Waters<'_> = list
                        .iter()
                        .copied()
                        .filter(|(slug, name)| {
                            by_water.contains_key(slug)
                                || terms.iter().all(|term| norm(name).contains(term))
                        })
                        .collect();
                    choices.sort_by_key(|(slug, _)| !by_water.contains_key(slug));
                    if !choices.is_empty() {
                        water_cards(ui, &choices, &by_water, v.images, &mut v.action);
                        return;
                    }
                }
                ui.colored_label(
                    colors(ui).muted,
                    if !query.is_empty() {
                        "Записей по запросу нет. Измените поиск."
                    } else if selected.is_some() {
                        "На этом водоёме пока нет записей."
                    } else {
                        "Для выбора водоёма нужна база точек."
                    },
                );
            });
        self.dialogs(ui, v, dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({"water":"amber","id":"session-1","ts":100,"date":"2026-01-19","minutes":90,"silver":180.75,
        "bite":"Отличный","note":"Вечер","catches":[
            {"fish":"Плотва","count":8,"bait":"Опарыш"},
            {"fish":"Щука","count":1,"bait":"Живец","trophy":true,"weight":14.005,"coord":"47:111"},
            {"fish":"Щука","count":1,"bait":"Живец","trophy":true,"weight":12.52,"coord":"48:109"}
        ]})
    }

    #[test]
    fn catches_and_trophy_locations_roundtrip() {
        let mut draft = Draft::new("", Some(&sample()));
        draft.catches[1].coord = "047 , 111".into();
        draft.catches[1].count = "3".into();
        let mut row = draft.read().unwrap();
        row["ts"] = json!(100);
        assert_eq!(row, sample());
        let mut total = Totals::default();
        total.add(&row);
        assert_eq!(
            (total.count, total.trophies, total.rate()),
            (10, 2, Some(120.5))
        );
        assert!(matches(
            &row,
            "Янтарное",
            &[
                "вечер",
                "щука",
                "янтарное",
                "трофей",
                "47:111",
                "19.01.2026",
                "живец"
            ]
        ));
        assert!(!matches(&row, "Янтарное", &["карп"]));
        assert_eq!(waters(&[], &[row]), vec![("amber", "amber")]);
    }

    #[test]
    fn separate_setups_survive_import_and_are_searchable() {
        let mut row = sample();
        row["catches"][0]["setup"] = json!({"first":"bait","second":"pellet","bait2":"Криль 25","dip":"Пикантный лосось","parts":{"rod":"Westhill Wingate","clip":"25"}});
        row["catches"][1]["setup"] =
            json!({"rig":"Живцовая","mount":"Живец","parts":{"hook":"S1","sinker":"70 г"}});
        let mut imported = Value::Null;
        assert_eq!(merge(&mut imported, &json!([row])), 1);
        let draft = Draft::new("", Some(&imported[0]));
        let saved = draft.read().unwrap();
        assert_eq!(saved["catches"], imported[0]["catches"]);
        assert!(matches(
            &saved,
            "Янтарное",
            &["пеллетс", "криль", "пикантный", "wingate", "живцовая", "s1"]
        ));
        assert!(saved["catches"][2].get("setup").is_none());
    }

    #[test]
    fn income_distinguishes_zero_from_unknown() {
        let mut total = Totals::default();
        total.add(&json!({"minutes":120,"silver":null}));
        assert!(total.rate().is_none());
        total.add(&json!({"minutes":60,"silver":0}));
        total.add(&sample());
        assert_eq!(total.rate(), Some(72.3));
        assert_eq!(duration(total.minutes), "4 ч 30 мин");
        assert_eq!(decimal("-12,70", false), Ok(Some(-12.7)));
        assert_eq!(decimal("14.305", true), Ok(Some(14.305)));
        assert!(decimal("0", true).is_err());
        assert!(decimal("1,234", false).is_err());
        assert!(coord("1234:2").is_none());
    }

    #[test]
    fn merge_validates_rows_and_preserves_latest_edit() {
        let mut saved = Value::Null;
        let mut invalid = sample();
        invalid["date"] = json!("2026-02-31");
        assert_eq!(
            merge(&mut saved, &json!([invalid, {}, null, sample(), sample()])),
            1
        );
        let mut newer = sample();
        newer["ts"] = json!(200);
        newer["note"] = json!("Новая заметка");
        assert_eq!(merge(&mut saved, &json!([newer, sample()])), 0);
        assert_eq!(saved, json!([newer]));
    }

    #[test]
    fn water_cards_fit_the_grid_and_only_show_recorded_catches() {
        let ctx = egui::Context::default();
        super::super::configure(&ctx);
        let mut images = super::super::Images::inert();
        let mut total = Totals::default();
        total.add(&sample());
        let stats = HashMap::from([("amber", total)]);
        for (width, height, count) in [(500., 360., 4), (1366., 500., 18), (1920., 640., 18)] {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut choices = vec![("archipelago", "Ладожский Архипелаг"); count];
            choices[0] = ("amber", "Янтарное");
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    water_cards(ui, &choices, &stats, &mut images, &mut Action::None);
                });
            });
            let mut labels = Vec::new();
            for shape in output.shapes {
                if let egui::Shape::Text(t) = shape.shape {
                    assert!(screen.contains_rect(t.visual_bounding_rect()));
                    labels.push(t.galley.text().to_owned());
                }
            }
            assert_eq!(labels.len(), count + 2, "{width}: {labels:?}");
            assert!(labels.iter().any(|label| label == "1 рыбалка"));
            assert!(labels.iter().any(|label| label.contains("2 трофея")));
        }
    }

    #[test]
    fn editor_wraps_at_narrow_widths_without_mutating_the_draft() {
        let ctx = egui::Context::default();
        super::super::configure(&ctx);
        let mut draft = Draft::new("amber", Some(&sample()));
        let original = draft.clone();
        let waters = vec![("amber", "Янтарное")];
        for width in [382.0, 480.0, 680.0] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1800.0));
                let mut input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        form(ui, &mut draft, &waters, &[]);
                    });
                });
                for shape in output.shapes {
                    if let egui::epaint::Shape::Text(t) = shape.shape {
                        let rect = t.galley.rect.translate(t.pos.to_vec2());
                        assert!(
                            rect.left() >= -1.0 && rect.right() <= width + 1.0,
                            "{} {rect:?}",
                            t.galley.text()
                        );
                    }
                }
                assert!(draft == original);
            }
        }
    }
}
