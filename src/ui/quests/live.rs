//! Только распознанные поимки. Не подменяем место ловли открытой картой
//! и не выводим трофейность, берег или тип катушки из одного веса рыбы.
use super::*;
use crate::ui::capture::Row;

pub(super) fn natural(name: &str) -> bool {
    matches!(
        name,
        "червь"
            | "червь навозный"
            | "опарыш"
            | "мотыль"
            | "выползок"
            | "кузнечик"
            | "ручейник"
            | "ручейник обыкновенный"
            | "муха"
            | "сверчок"
            | "зерна кукурузы"
            | "зерна пшеницы"
            | "майский жук"
            | "личинка майского жука"
            | "личинка поденки"
            | "личинка короеда"
            | "личинка веснянки"
            | "пиявка"
            | "бокоплав пресноводный"
            | "поденка"
            | "жук навозный"
    )
}

fn equipment(book: &Book, q: &Quest, row: &Row) -> bool {
    if q.any_gear {
        return true;
    }
    if q.trophy || q.night || q.method == "shore" {
        return false;
    }
    let rod = row.field(6).split('_').next().unwrap_or_default();
    let spin = matches!(rod, "spin" | "cast");
    let bottom = matches!(rod, "picker" | "feeder" | "carp");
    let float = matches!(rod, "tele" | "bolo" | "match");
    let model = row
        .field(6)
        .rsplit('_')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    let light = model.ends_with("UL") || (model.ends_with('L') && !model.ends_with("ML"));
    let bait = norm(row.field(7));
    let rig = norm(row.field(11));
    let parts: Vec<_> = bait.split('+').map(str::trim).collect();
    let has = |value: &str| parts.contains(&value);
    // Условие "способ ловли" шире, чем разрешённые удилища у ряда заданий.
    // Для непроверяемых параметров оставляем штатные ручные отметки.
    match (book.key.as_str(), q.number) {
        ("extra", 2 | 42) | ("base", 29) => float,
        ("extra", 3) => bottom,
        ("extra", 14) => rod == "tele" && row.line_at_most(3000),
        ("extra", 18) => (float || bottom || spin) && light && row.line_at_most(5000),
        ("extra", 20) => spin && row.line_at_most(10000),
        ("extra", 32) => rod == "tele" && row.line_at_most(1500),
        ("extra", 5 | 27) => matches!(rod, "tele" | "bolo"),
        ("extra", 7 | 12 | 35) | ("base", 2 | 16) => spin,
        ("extra", 13) => spin && light,
        ("extra", 17) => rod == "tele" && model.ends_with("UL"),
        ("extra", 21) | ("base", 21) => rod == "picker",
        ("extra", 22) => rod == "cast",
        ("extra", 23) => rod == "bolo",
        ("extra", 24) => rod == "spin" && model.ends_with("UL"),
        ("extra", 34) => q.bait.split('|').any(|p| bait.contains(p)),
        ("extra", 38) => light && q.bait.split('|').any(|p| bait.contains(p)),
        ("extra", 39) | ("base", 7 | 11 | 14) => rod == "tele",
        ("base", 1) => has("мотыль"),
        ("base", 5) => float && has("ручейник"),
        ("base", 17) => parts.iter().all(|p| natural(p)),
        ("base", 18) => light && q.bait.split('|').any(|p| p != "zeiman" && bait.contains(p)),
        ("base", 22) => {
            matches!(rod, "feeder" | "picker")
                && parts.iter().any(|name| {
                    name.starts_with("личинка ")
                        || matches!(*name, "мотыль" | "опарыш" | "ручейник" | "кастер")
                })
        }
        ("base", 23) => spin && rig == "джиг с опушкой",
        ("base", 24) => {
            matches!(rod, "feeder" | "picker")
                && model.ends_with('M')
                && !model.ends_with("LM")
                && !model.ends_with("HM")
        }
        ("base", 27) => q.rig.split('|').any(|p| p == rig),
        _ => false,
    }
}

pub(super) fn remember(user: &mut Value, id: &str, receipt: Value) {
    if !user[FIELD].is_object() {
        user[FIELD] = json!({});
    }
    if !user[FIELD]["caught"].is_object() {
        user[FIELD]["caught"] = json!({});
    }
    let old = &mut user[FIELD]["caught"][id];
    if !old.is_object() || (s(&old["water"]).is_empty() && !s(&receipt["water"]).is_empty()) {
        *old = receipt;
    }
}

// Повторное чтение CSV для №32 не должно повторно начислять вес, менять
// водоём или затирать ручную правку уже обработанного вида.
pub(in crate::ui) fn credit_pole(user: &mut Value, row: &Row, water: &str) -> Option<String> {
    let book = &BOOKS[0];
    let q = &book.quests[31];
    let id = row.id();
    let key = fish_key(row.field(2));
    if row.weight()? > 100
        || !row.field(6).starts_with("tele_")
        || !q.choices.contains_key(&key)
        || user[FIELD]["caught"][&id]["pole32"] == true
    {
        return None;
    }
    if !user[FIELD]["caught"][&id].is_object() {
        remember(user, &id, json!({"water":water,"labels":[]}));
    }
    user[FIELD]["caught"][&id]["pole32"] = json!(true);
    if book.done(user, q)
        || book.filled(user, q)
        || arr(book.entry(user, q))
            .iter()
            .any(|name| fish_key(s(name)) == key)
    {
        return None;
    }
    credit::strip(user);
    book.toggle(user, q, row.field(2));
    credit::apply(user);
    let label = book.label(q);
    let labels = &mut user[FIELD]["caught"][&id]["labels"];
    if let Some(list) = labels.as_array_mut()
        && !list.iter().any(|n| n == &label)
    {
        list.push(json!(label));
    }
    Some(label)
}

// При уточнении водоёма проверяем только задания с ограничением по месту.
pub(in crate::ui) fn credit_catch(user: &mut Value, row: &Row, water: &str) -> Vec<String> {
    let Some(grams) = row.weight() else {
        return vec![];
    };
    let id = row.id();
    let prior = &user[FIELD]["caught"][&id];
    let deferred = prior.is_object();
    if deferred && !s(&prior["water"]).is_empty() {
        return vec![];
    }
    let key = fish_key(row.field(2));
    // У золотистого линя оба известных водоёма подходят для №11.
    // Водоём поимки оставляем пустым. Для других видов справочник неполный.
    let tench = water.is_empty() && key == "линь золотистый";
    let labels = arr(&prior["labels"]);
    // У старых записей №30 уже учтён. Повторно начислять вес, возвращать
    // вручную снятую отметку №11 или повторять остальные задания нельзя.
    let repair = deferred && water.is_empty();
    if repair
        && (!tench
            || !labels.iter().any(|v| v == "Экстра №30")
            || labels.iter().any(|v| v == "Экстра №11"))
    {
        return vec![];
    }
    let mut labels = labels.to_vec();
    let mut added = Vec::new();
    credit::strip(user);
    for book in BOOKS.iter() {
        for q in &book.quests {
            let both_lakes_allowed = tench
                && book.key == "extra"
                && q.number == 11
                && q.allows("komarinoe")
                && q.allows("bear");
            if !(q.allows(water) || both_lakes_allowed)
                || deferred && q.waters.is_empty()
                || grams < q.min_grams
                || q.small && grams > 100
                || book.done(user, q)
                || book.filled(user, q)
            {
                continue;
            }
            if q.species_goal > 0 {
                if !q.choices.contains_key(&key)
                    || arr(book.entry(user, q))
                        .iter()
                        .any(|name| fish_key(s(name)) == key)
                {
                    continue;
                }
            } else {
                // В №20 годится любая рыба. Список видов нужен для подбора точек.
                let any_species = book.key == "extra" && q.number == 20;
                if !any_species && !q.fish.iter().any(|n| fish_key(n) == key) {
                    continue;
                }
            }
            if !equipment(book, q, row) {
                continue;
            }
            if q.species_goal > 0 {
                book.toggle(user, q, row.field(2));
            } else if q.grams_goal > 0 {
                let prev = book.entry(user, q).as_u64().unwrap_or_default();
                book.set_entry(user, q, json!(prev.saturating_add(grams as u64)));
            } else {
                book.mark(user, q, true);
            }
            added.push(book.label(q));
        }
    }
    credit::apply(user);
    labels.extend(added.iter().map(|name| json!(name)));
    if repair {
        if !added.is_empty() {
            user[FIELD]["caught"][&id]["labels"] = Value::Array(labels);
        }
        return added;
    }
    let mut receipt = json!({"water":water,"labels":labels});
    if user[FIELD]["caught"][&id]["pole32"] == true
        || row.field(6).starts_with("tele_") && grams <= 100 && row.line_at_most(1500)
    {
        receipt["pole32"] = json!(true);
    }
    remember(user, &id, receipt);
    added
}

#[cfg(test)]
mod tests {
    use super::*;
    fn catch(i: &str, name: &str, g: &str, rod: &str, bait: &str) -> Row {
        Row(csv::StringRecord::from(vec![
            i,
            "2026-12-23 06:19:33.673",
            name,
            g,
            "Распознано",
            "",
            rod,
            bait,
        ]))
    }

    #[test]
    fn line_goals_use_the_main_line_and_the_catch_location() {
        let row = |id: &str, fish: &str, grams: &str, rod: &str, line: &str| {
            Row(csv::StringRecord::from(vec![
                id,
                "2026-12-23 06:19:33.673",
                fish,
                grams,
                "Распознано",
                "",
                rod,
                "",
                "",
                "",
                "",
                "",
                "",
                line,
                "1 кг",
            ]))
        };
        let mut user = json!({});
        let both = row(
            "1",
            "Окунь",
            "100",
            "tele_1_TL16",
            "Express Fishing Super Line - 3lb",
        );
        assert_eq!(
            credit_catch(&mut user, &both, "kuori"),
            ["Экстра №14", "Экстра №32"]
        );
        assert!(credit_catch(&mut user, &both, "kuori").is_empty());
        let r = row(
            "2",
            "Ёрш",
            "98",
            "tele_1_TL16",
            "Simmons ExtraSilk - 6.5LB BL",
        );
        assert_eq!(credit_catch(&mut user, &r, "kuori"), ["Экстра №14"]);
        let r = row("3", "Линь", "99", "tele_1_TL16", "3.01 кг");
        assert!(credit_catch(&mut user, &r, "kuori").is_empty());
        let r = row("4", "Окунь", "1000", "spin_1_S68ML", "4 кг");
        credit_catch(&mut user, &r, "sura");
        assert!(user[FIELD]["progress"]["extra"]["18"].is_null());
        let r = row("5", "Окунь", "999", "spin_1_S60UL", "4 кг");
        credit_catch(&mut user, &r, "sura");
        assert!(user[FIELD]["progress"]["extra"]["18"].is_null());
        let r = row(
            "6",
            "Окунь",
            "1000",
            "spin_1_S60UL",
            "Syberia Hybrid - 11LB 350M Green",
        );
        credit_catch(&mut user, &r, "");
        assert!(user[FIELD]["progress"]["extra"]["18"].is_null());
        assert_eq!(credit_catch(&mut user, &r, "sura"), ["Экстра №18"]);
        let r = row(
            "7",
            "Судак",
            "4000",
            "cast_1_CF70M",
            "Simmons ExtraSilk - 22LB HK",
        );
        credit_catch(&mut user, &r, "donets");
        assert!(!arr(&user[FIELD]["extra"]).contains(&json!(20)));
        let r = row(
            "8",
            "Судак",
            "4000",
            "spin_1_S78H",
            "Syberia Hybrid - 22LB 110M Green",
        );
        assert_eq!(credit_catch(&mut user, &r, "donets"), ["Экстра №20"]);
        let r = row("9", "Окунь", "4000", "cast_1_CF70M", "10 кг");
        assert_eq!(credit_catch(&mut json!({}), &r, "donets"), ["Экстра №20"]);
        for (i, line) in ["", "Неоднозначно", "Проверяется", "0.1 мм", "8 кг"]
            .iter()
            .enumerate()
        {
            let r = row(&(i + 10).to_string(), "Лещ", "99", "tele_1_TL16", line);
            assert!(credit_catch(&mut user, &r, "kuori").is_empty());
        }
        assert_eq!(user[FIELD]["progress"]["extra"]["32"], json!(["Окунь"]));
        assert_eq!(
            user[FIELD]["progress"]["extra"]["14"],
            json!(["Окунь", "Ёрш"])
        );
    }

    #[test]
    fn golden_tench_without_location_counts_only_for_eligible_waters() {
        let row = catch("32", "Линь золотистый", "431", "feeder_10126_FD370", "");
        for lake in ["", "komarinoe", "bear", "kuori"] {
            let mut user = json!({"newYear2027":{"progress":{"extra":{
                "11":["Угорь","Ёрш-носарь"],"30":["Угорь","Ёрш-носарь"]
            }}}});
            let labels = credit_catch(&mut user, &row, lake);
            assert_eq!(labels.contains(&"Экстра №11".to_owned()), lake != "kuori");
            assert_eq!(
                arr(&user[FIELD]["extra"]).contains(&json!(11)),
                lake != "kuori"
            );
            assert_eq!(user[FIELD]["caught"][row.id()]["water"], lake);
            assert_eq!(arr(&user[FIELD]["progress"]["extra"]["30"]).len(), 3);
            assert!(labels.contains(&"Экстра №30".to_owned()));
            let saved = user.clone();
            assert!(credit_catch(&mut user, &row, lake).is_empty());
            assert_eq!(user, saved);
        }
        for name in ["Линь", "Угорь", "Ёрш-носарь"] {
            let mut user = json!({});
            credit_catch(&mut user, &catch("1", name, "431", "feeder_1", ""), "");
            assert!(user[FIELD]["progress"]["extra"]["11"].is_null());
        }
    }

    #[test]
    fn deferred_and_shared_credit() {
        let mut user = json!({});
        let r = catch("1", "Ёрш-носарь", "117", "feeder_1_FD370", "Червь");
        credit_catch(&mut user, &r, "");
        assert!(user[FIELD]["progress"]["extra"]["3"].is_null());
        assert_eq!(
            user[FIELD]["progress"]["extra"]["30"],
            json!(["Ёрш-носарь"])
        );
        credit_catch(&mut user, &r, "vyunok");
        for id in ["3", "11", "30"] {
            assert_eq!(user[FIELD]["progress"]["extra"][id], json!(["Ёрш-носарь"]));
        }
        let snapshot = user.clone();
        credit_catch(&mut user, &r, "old_burg");
        assert_eq!(snapshot, user);
        assert!(!reconcile(&mut user));
        let other = catch("2", "Ерш-носарь", "123", "feeder_1_FD370", "Червь");
        credit_catch(&mut user, &other, "vyunok");
        assert_eq!(arr(&user[FIELD]["progress"]["extra"]["3"]).len(), 1);
    }

    #[test]
    fn weight_once_even_after_restart_and_manual_adjustment() {
        let mut user = json!({"newYear2027":{"progress":{"extra":{"27":200}}}});
        let r = catch("1", "Синец", "600", "bolo_1", "");
        credit_catch(&mut user, &r, "vyunok");
        let mut saved: Value = serde_json::from_slice(&serde_json::to_vec(&user).unwrap()).unwrap();
        reconcile(&mut saved);
        credit_catch(&mut saved, &r, "vyunok");
        assert_eq!(saved[FIELD]["progress"]["extra"]["27"], 800);
        let mut imported = json!({});
        merge(&mut imported, &saved);
        credit_catch(&mut imported, &r, "vyunok");
        assert_eq!(imported[FIELD]["progress"]["extra"]["27"], 800);
        credit_catch(
            &mut saved,
            &catch("2", "Синец", "210", "spin_1", ""),
            "vyunok",
        );
        assert_eq!(saved[FIELD]["progress"]["extra"]["27"], 800);
        credit_catch(
            &mut saved,
            &catch("3", "Синец", "200", "tele_1", ""),
            "vyunok",
        );
        assert_eq!(saved[FIELD]["progress"]["extra"]["27"], 1000);
        assert!(arr(&saved[FIELD]["extra"]).contains(&json!(27)));
    }

    #[test]
    fn boundaries_and_ambiguous_events() {
        let mut user = json!({});
        let r = Row(csv::StringRecord::from(vec![
            "1",
            "2026-12-23 06:19:33.673",
            "Окунь",
            "1599",
            "Проверить",
        ]));
        assert!(credit_catch(&mut user, &r, "belaya").is_empty());
        assert_eq!(user, json!({}));
        credit_catch(&mut user, &catch("2", "Окунь", "1599", "", ""), "vyunok");
        credit_catch(&mut user, &catch("3", "Окунь", "799", "", ""), "belaya");
        assert!(!arr(&user[FIELD]["base"]).contains(&json!(15)));
        credit_catch(&mut user, &catch("4", "Окунь", "800", "", ""), "belaya");
        assert!(arr(&user[FIELD]["base"]).contains(&json!(15)));
        credit_catch(
            &mut user,
            &catch("5", "Ёрш", "100", "feeder_1", "Мотыль"),
            "komarinoe",
        );
        assert_eq!(arr(&user[FIELD]["progress"]["base"]["1"]).len(), 1);
        assert!(user[FIELD]["progress"]["base"]["25"].is_null());
        credit_catch(
            &mut user,
            &catch("6", "Окунь белый", "101", "", ""),
            "losinoe",
        );
        assert!(user[FIELD]["progress"]["base"]["6"].is_null());
        credit_catch(
            &mut user,
            &catch("7", "Окунь белый", "100", "", ""),
            "losinoe",
        );
        assert_eq!(arr(&user[FIELD]["progress"]["base"]["6"]).len(), 1);
        credit_catch(&mut user, &catch("8", "Дрейссена", "47", "", ""), "");
        assert!(arr(&user[FIELD]["extra"]).contains(&json!(6)));
    }
}
