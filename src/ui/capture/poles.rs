//! Подтверждение лески для «Экстра» №32 относится к местным снастям.
//! В экспорт прогресса попадают сами виды, но не настройки чужих удилищ.
use super::*;
use chrono::{Local, NaiveDateTime};
use std::collections::{BTreeMap, BTreeSet};

const CLOCK: &str = "%d.%m.%Y %H:%M";
const CSV_MINUTE: &str = "%Y-%m-%d %H:%M";
type Confirmations = BTreeMap<String, String>;

#[derive(Default)]
pub(in crate::ui) struct PoleLines {
    dir: PathBuf,
    confirmed: Confirmations,
    rods: BTreeMap<String, String>,
    selected: BTreeSet<String>,
    since: String,
    message: String,
    scanned: bool,
}

fn rod(row: &Row) -> Option<String> {
    let code = row.field(6);
    let (_, slot) = row.field(5).rsplit_once('№')?;
    let n: u32 = slot.trim().parse().ok()?;
    (code.starts_with("tele_") && n > 0).then(|| format!("{code}#{n}"))
}

impl PoleLines {
    pub(super) fn new(dir: &Path) -> Self {
        let mut this = Self {
            dir: dir.to_owned(),
            ..Default::default()
        };
        match fs::read(dir.join("pole32.json")) {
            Ok(data) => match serde_json::from_slice::<Confirmations>(&data) {
                Ok(map)
                    if map
                        .values()
                        .all(|t| NaiveDateTime::parse_from_str(t, CSV_MINUTE).is_ok()) =>
                {
                    this.selected.extend(map.keys().cloned());
                    this.confirmed = map;
                }
                _ => this.message = "Проверьте время в pole32.json".into(),
            },
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                this.message = "Не удалось прочитать pole32.json".into();
            }
            _ => {}
        }
        this
    }

    fn register(&mut self, row: &Row) -> Option<String> {
        let key = rod(row)?;
        self.rods
            .entry(key.clone())
            .or_insert_with(|| row.field(5).to_owned());
        Some(key)
    }

    pub(super) fn record(&mut self, user: &mut Value, row: &Row, water: &str) -> Option<String> {
        let key = self.register(row)?;
        let start = self.confirmed.get(&key)?;
        if row.field(1).get(..16)? < start.as_str()
            || !row.field(13).is_empty() && !row.line_at_most(1500)
        {
            return None;
        }
        quests::credit_pole(user, row, water)
    }

    fn scan(&mut self, mut user: Option<&mut Value>) -> usize {
        self.scanned = true;
        let mut added = 0;
        let mut files = fs::read_dir(self.dir.join("Catch"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
            .map(|f| f.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("FishPoint-Catch_") && n.ends_with(".csv"))
            })
            .collect::<Vec<_>>();
        files.sort();
        for path in files {
            let Ok(session) = Session::read(&path) else {
                self.message = "Часть журналов не удалось прочитать".into();
                continue;
            };
            for row in &session.rows {
                if let Some(user) = user.as_deref_mut() {
                    let water = if session.header.get(27) == Some("Код водоёма") {
                        row.field(27)
                    } else {
                        ""
                    };
                    added += usize::from(self.record(user, row, water).is_some());
                } else {
                    self.register(row);
                }
            }
        }
        added
    }

    pub(in crate::ui) fn restore(&mut self, user: &mut Value) -> bool {
        if self.confirmed.is_empty() {
            return false;
        }
        let before = user["newYear2027"].clone();
        self.scan(Some(user));
        user["newYear2027"] != before
    }

    fn save(&mut self, user: &mut Value) -> Result<usize> {
        let mut next = self.confirmed.clone();
        next.retain(|key, _| self.selected.contains(key));
        for key in &self.selected {
            if !next.contains_key(key) {
                let time =
                    NaiveDateTime::parse_from_str(self.since.trim(), CLOCK).map_err(|_| {
                        anyhow::anyhow!("Укажи дату и время в формате ДД.ММ.ГГГГ ЧЧ:ММ")
                    })?;
                ensure!(
                    time <= Local::now().naive_local(),
                    "Время начала ещё не наступило"
                );
                next.insert(key.clone(), time.format(CSV_MINUTE).to_string());
            }
        }
        crate::atomic_write(&self.dir.join("pole32.json"), &serde_json::to_vec(&next)?)?;
        self.confirmed = next;
        self.message.clear();
        self.since.clear();
        Ok(self.scan(Some(user)))
    }

    pub(in crate::ui) fn show(&mut self, ui: &mut Ui, v: &mut View) -> bool {
        let mut changed = false;
        card(ui).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let count = self.confirmed.len();
            let label = if count == 0 {
                "Автозачёт №32 · если леска не распозналась".to_owned()
            } else {
                format!("Автозачёт №32 · подтверждено удилищ — {count} · леска до 1,5 кг")
            };
            egui::CollapsingHeader::new(RichText::new(label).color(colors(ui).accent))
                .id_salt("pole32-settings")
                .show(ui, |ui| {
                    if !self.scanned { self.scan(None); }
                    ui.label("Распознанная леска учитывается автоматически. Если в журнале нет данных о леске, отметь махи с леской до 1,5 кг включительно. FishPoint проверит все сеансы с указанного времени.");
                    if self.rods.is_empty() && self.confirmed.is_empty() {
                        ui.label("Удилища появятся после первой записи в «Улове».");
                        return;
                    }
                    for key in self.confirmed.keys() {
                        self.rods.entry(key.clone()).or_insert_with(|| key.clone());
                    }
                    for (key, name) in &self.rods {
                        let mut on = self.selected.contains(key);
                        let title = match self.confirmed.get(key) {
                            Some(t) => format!("{name} · с {}", NaiveDateTime::parse_from_str(t, CSV_MINUTE).unwrap().format(CLOCK)),
                            None => name.clone(),
                        };
                        if ui.checkbox(&mut on, title).changed() {
                            if on {
                                if self.since.is_empty() {
                                    self.since = Local::now().format(CLOCK).to_string();
                                }
                                self.selected.insert(key.clone());
                            } else {
                                self.selected.remove(key);
                            }
                        }
                    }
                    ui.label("При смене лески или нумерации сними галочку и сохрани. Уже зачтённые виды останутся.");
                    if self.selected.iter().any(|key| !self.confirmed.contains_key(key)) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Засчитать улов с");
                            ui.add(egui::TextEdit::singleline(&mut self.since)
                                .hint_text("ДД.ММ.ГГГГ ЧЧ:ММ").desired_width(166.));
                            ui.label("по местному времени");
                        });
                    } else {
                        self.since.clear();
                    }
                    if self.selected.iter().ne(self.confirmed.keys()) && chrome::primary(ui, "Сохранить и учесть улов").clicked() {
                        match self.save(v.user) {
                            Ok(n) => {
                                changed = true;
                                v.dirty = true;
                                v.action = Action::Toast(format!("Настройки №32 сохранены · новых видов — {n}"));
                            }
                            Err(e) => self.message = e.to_string(),
                        }
                    }
                });
            if !self.message.is_empty() {
                ui.colored_label(GOLD, &self.message);
            }
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fish(n: &str, name: &str, stamp: &str, grams: &str, slot: &str, line: &str) -> Row {
        let mut r = vec![""; 28];
        r[..7].copy_from_slice(&[n, stamp, name, grams, "Распознано", slot, "tele_10_pole"]);
        r[13] = line;
        r[27] = "vyunok";
        Row(csv::StringRecord::from(r))
    }

    fn archive(dir: &Path, rows: &[Row]) {
        let dir = dir.join("Catch");
        fs::create_dir_all(&dir).unwrap();
        let mut csv = csv::WriterBuilder::new()
            .delimiter(b';')
            .from_path(dir.join("FishPoint-Catch_2026-01-02_07-00-00.csv"))
            .unwrap();
        let mut header = vec![""; 28];
        header[2] = "Улов";
        header[4] = "Статус";
        header[27] = "Код водоёма";
        csv.write_record(header).unwrap();
        for r in rows {
            csv.write_record(r.0.iter().chain(std::iter::repeat("")).take(28))
                .unwrap();
        }
        csv.flush().unwrap();
    }

    #[test]
    fn archive_only_adds_confirmed_species_and_keeps_other_credit() {
        let dir = tempfile::tempdir().unwrap();
        let t = "2026-01-02 07:10:00.000";
        let rows = [
            fish(
                "1",
                "Уклейка",
                "2026-01-02 07:09:59.999",
                "31",
                "Мах №1",
                "",
            ),
            fish("2", "Елец", t, "100", "Мах №1", ""),
            fish("3", "Елец", t, "55", "Мах №2", ""),
            fish("4", "Пескарь", t, "44", "Мах №2", "1,5 кг"),
            fish("5", "Плотва", t, "95", "Мах №3", ""),
            fish("6", "Ёрш", t, "101", "Мах №2", ""),
            fish("7", "Окунь", t, "60", "Мах №1", "1.51 kg"),
            fish("8", "Синец", t, "60", "Мах №1", "Mono 8LB"),
        ];
        archive(dir.path(), &rows);
        let mut user = json!({"newYear2027":{"progress":{"extra":{"27":60,"32":["Язь"]}},
            "caught":{(rows[1].id()):{"water":"belaya","labels":["Другая отметка"]}}}});
        let mut p = PoleLines::new(dir.path());
        assert!(!p.restore(&mut user));
        p.since = "02.01.2026 07:10".into();
        p.selected
            .extend(["tele_10_pole#1".to_string(), "tele_10_pole#2".to_string()]);
        assert_eq!(p.save(&mut user).unwrap(), 2);
        let event = &user["newYear2027"];
        assert_eq!(
            event["progress"]["extra"]["32"],
            json!(["Язь", "Елец", "Пескарь обыкновенный"])
        );
        assert_eq!(event["progress"]["extra"]["27"], 60);
        assert_eq!(
            event["caught"][rows[1].id()],
            json!({"water":"belaya","labels":["Другая отметка","Экстра №32"],"pole32":true})
        );
        let mut loaded = PoleLines::new(dir.path());
        assert!(!loaded.restore(&mut user));
        user["newYear2027"]["progress"]["extra"]["32"] = json!(["Язь", "Пескарь обыкновенный"]);
        assert!(!loaded.restore(&mut user));
        loaded.selected.clear();
        assert_eq!(loaded.save(&mut user).unwrap(), 0);
        assert!(
            loaded
                .record(&mut user, &fish("9", "Елец", t, "10", "Мах №1", ""), "")
                .is_none()
        );
    }

    #[test]
    fn live_credit_reaches_fourteen_only_on_distinct_trusted_catches() {
        let dir = tempfile::tempdir().unwrap();
        let mut rec = Recorder::new(dir.path().into(), true);
        let mut user = json!({});
        let t = "2026-01-02 09:00:00.000";
        rec.poles.since = "02.01.2026 08:00".to_owned();
        rec.poles.selected.insert("tele_10_pole#1".to_owned());
        rec.poles.save(&mut user).unwrap();
        let mut rows = vec![
            Row(csv::StringRecord::from(vec![
                "1",
                t,
                "Елец",
                "88",
                "Проверить",
                "Мах №1",
                "tele_10_pole",
            ])),
            Row(csv::StringRecord::from(vec![
                "2",
                t,
                "Пескарь",
                "44",
                "Распознано",
                "Фидер №1",
                "feeder_1",
            ])),
        ];
        for (i, name) in [
            "Елец",
            "Ёрш",
            "Окунь",
            "Язь",
            "Голавль",
            "Уклейка",
            "Пескарь",
            "Густера",
            "Плотва",
            "Синец",
            "Белоглазка",
            "Лещ",
            "Линь",
            "Карась золотой",
            "Ротан",
        ]
        .iter()
        .enumerate()
        {
            rows.push(fish(&(i + 3).to_string(), name, t, "60", "Мах №1", "3LB"));
        }
        archive(dir.path(), &rows);
        rec.status = vec![String::new(); 9];
        rec.status[2] = "FishPoint-Catch_2026-01-02_07-00-00.csv".into();
        rec.status[8] = rows.len().to_string();
        assert!(rec.sync_rows(&mut user));
        assert!(!rec.sync_rows(&mut user));
        let data = &user["newYear2027"];
        assert_eq!(arr(&data["progress"]["extra"]["32"]).len(), 14);
        assert!(arr(&data["extra"]).contains(&json!(32)));
        assert!(data["caught"][rows[0].id()].is_null());
        assert!(data["caught"][rows[1].id()]["pole32"].is_null());
        assert_eq!(
            data["caught"][rows[2].id()]["labels"],
            json!(["Экстра №32"])
        );
        assert_eq!(data["progress"]["extra"]["27"], 60);
    }
}
