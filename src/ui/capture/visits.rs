//! Восстановление места поимки по двум меткам времени внутри одной загрузки.
use super::*;

pub(super) fn recover(
    dir: &Path,
    files: &[String],
    user: &mut Value,
    intervals: &[String],
) -> Option<String> {
    let mut rows = Vec::new();
    for file in files {
        let Ok(session) = Session::read(&dir.join("Catch").join(file)) else {
            continue;
        };
        if session.header.get(27) == Some("Код водоёма") {
            rows.extend(session.rows);
        }
    }
    rows.sort_unstable_by(|a, b| a.field(1).cmp(b.field(1)));
    let mut restored = 0;
    let mut labels = Vec::new();
    let mut previous = "";
    for interval in intervals {
        let parts: Vec<_> = interval.split('|').collect();
        let [start, end, count, water] = parts[..] else {
            continue;
        };
        if start.len() != 23
            || end.len() != 23
            || start < previous
            || start >= end
            || !community::known_water(water)
        {
            continue;
        }
        previous = end;
        // CSV и журнал используют одно местное время с миллисекундами.
        // Считаем все сигналы, включая неподтверждённые и пропущенные OCR.
        let lo = rows.partition_point(|r| r.field(1) <= start);
        let hi = rows.partition_point(|r| r.field(1) < end);
        let group = &rows[lo..hi];
        if count.parse::<usize>().ok() != Some(group.len())
            || group.iter().any(|r| {
                let saved = s(&user["newYear2027"]["caught"][r.id()]["water"]);
                [saved, r.field(27)]
                    .iter()
                    .any(|&v| !v.is_empty() && v != water)
            })
        {
            continue;
        }
        for row in group {
            let id = row.id();
            if row.weight().is_none()
                || !row.field(27).is_empty()
                || user["newYear2027"]["caught"][&id]["water"] != ""
            {
                continue;
            }
            labels.extend(quests::credit_catch(user, row, water));
            user["newYear2027"]["caught"][id]["byLog"] = json!(true);
            restored += 1;
        }
    }
    (restored > 0).then(|| {
        let mut message = format!("По Player.log уточнён водоём для {restored} поимок");
        if !labels.is_empty() {
            message.push_str(" · ");
            message.push_str(&labels.join(", "));
        }
        message
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn belaya_recovers_only_matching_confirmed_catches_once() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Catch");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("FishPoint-Catch_2026-12-25_20-03-16.csv");
        let mut csv = csv::WriterBuilder::new()
            .delimiter(b';')
            .from_path(&path)
            .unwrap();
        let mut header = vec![""; 28];
        header[2] = "Улов";
        header[4] = "Статус";
        header[27] = "Код водоёма";
        csv.write_record(header).unwrap();
        for (n, time, grams, status) in [
            ("188", "03:12:29.841", "1580", "Распознано"),
            ("189", "03:19:30.715", "1198", "Распознано"),
            ("194", "03:24:17.124", "1550", "Проверить"),
            ("195", "03:25:19.380", "1431", "Распознано"),
        ] {
            let stamp = format!("2026-12-26 {time}");
            let mut row = vec![""; 28];
            row[..5].copy_from_slice(&[n, &stamp, "Хариус европейский", grams, status]);
            csv.write_record(row).unwrap();
        }
        drop(csv);
        let original = fs::read(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let mut rec = Recorder::new(tmp.path().into(), true);
        rec.inbox = Some(rx);
        rec.sessions();
        let mut user = json!({"newYear2027":{"gamePoints":{"extra":19},"extra":[11]}});
        assert!(rec.restore(&mut user));
        let send = |count, water| {
            tx.send(vec![
                "visits".into(),
                format!("2026-12-26 03:18:07.236|2026-12-26 03:25:33.512|{count}|{water}"),
            ])
            .unwrap()
        };
        let small = "2026-12-26 03:19:30.715#189";
        let big = "2026-12-26 03:25:19.380#195";
        send(2, "belaya");
        send(3, "unknown");
        assert!(!rec.receive(&mut user));
        let mut conflict = user.clone();
        conflict["newYear2027"]["caught"][small]["water"] = json!("ladoga");
        send(3, "belaya");
        assert!(!rec.receive(&mut conflict));
        assert_eq!(conflict["newYear2027"]["caught"][big]["water"], "");
        send(3, "belaya");
        assert!(rec.receive(&mut user));
        let q = &user["newYear2027"];
        assert_eq!(q["extra"], json!([8, 11]));
        assert_eq!(q["gamePoints"]["extra"], 19);
        assert_eq!(
            q["caught"][big],
            json!({"water":"belaya","byLog":true,"labels":["Экстра №8"]})
        );
        assert_eq!(q["caught"][small]["labels"], json!(["Обычные №9"]));
        assert_eq!(q["progress"]["base"]["9"], json!(["Хариус европейский"]));
        assert_eq!(q["caught"]["2026-12-26 03:12:29.841#188"]["water"], "");
        assert!(q["caught"]["2026-12-26 03:24:17.124#194"].is_null());
        user["newYear2027"]["extra"] = json!([11]);
        send(3, "belaya");
        assert!(!rec.restore(&mut user));
        assert!(!rec.receive(&mut user));
        assert_eq!(user["newYear2027"]["extra"], json!([11]));
        assert_eq!(fs::read(path).unwrap(), original);
    }
}
