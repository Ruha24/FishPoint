//! Учитываем ранее подтверждённые махи, если в записи поимки нет лески.
//! Настройки из предыдущих версий читаются только на этом компьютере.
use super::*;
use chrono::NaiveDateTime;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct PoleLines {
    dir: PathBuf,
    confirmed: BTreeMap<String, String>,
}

fn rod(row: &Row) -> Option<String> {
    let code = row.field(6);
    let (_, slot) = row.field(5).rsplit_once('№')?;
    let n: u32 = slot.trim().parse().ok()?;
    (code.starts_with("tele_") && n > 0).then(|| format!("{code}#{n}"))
}

impl PoleLines {
    pub(super) fn new(dir: &Path) -> Self {
        let confirmed = fs::read(dir.join("pole32.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<BTreeMap<String, String>>(&bytes).ok())
            .filter(|map| {
                map.values()
                    .all(|t| NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M").is_ok())
            })
            .unwrap_or_default();
        Self {
            dir: dir.to_owned(),
            confirmed,
        }
    }

    pub(super) fn record(&self, user: &mut Value, row: &Row, water: &str) -> Option<String> {
        let key = rod(row)?;
        let start = self.confirmed.get(&key)?;
        if row.field(1).get(..16)? < start.as_str()
            || !row.field(13).is_empty() && !row.line_at_most(1500)
        {
            return None;
        }
        quests::credit_pole(user, row, water)
    }

    pub(super) fn restore(&self, user: &mut Value) -> bool {
        if self.confirmed.is_empty() {
            return false;
        }
        let before = user["newYear2027"].clone();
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
                continue;
            };
            for row in &session.rows {
                let water = if session.header.get(27) == Some("Код водоёма") {
                    row.field(27)
                } else {
                    ""
                };
                self.record(user, row, water);
            }
        }
        user["newYear2027"] != before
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
        let p = PoleLines::new(dir.path());
        assert!(!p.restore(&mut user));
        let settings = dir.path().join("pole32.json");
        let confirmed =
            r#"{"tele_10_pole#1":"2026-01-02 07:10","tele_10_pole#2":"2026-01-02 07:10"}"#;
        fs::write(&settings, confirmed).unwrap();
        let loaded = PoleLines::new(dir.path());
        assert!(loaded.restore(&mut user));
        assert_eq!(fs::read_to_string(settings).unwrap(), confirmed);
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
        assert!(!loaded.restore(&mut user));
        user["newYear2027"]["progress"]["extra"]["32"] = json!(["Язь", "Пескарь обыкновенный"]);
        assert!(!loaded.restore(&mut user));
    }

    #[test]
    fn live_credit_reaches_fourteen_only_on_distinct_trusted_catches() {
        let dir = tempfile::tempdir().unwrap();
        let mut rec = Recorder::new(dir.path().into(), true);
        let mut user = json!({});
        let t = "2026-01-02 09:00:00.000";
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
