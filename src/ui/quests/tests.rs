use super::*;

#[test]
fn legacy_catches_credit_both_rare_goals_once_and_retain_manual_marks() {
    let mut profile = json!({"newYear2027":{
        "extra":[3,6],
        "progress":{"extra":{
            "3":["Лещ","Судак","Густера","Окунь","Ёрш","Язь","Перловица","Ёрш-носарь"],
            "11":["Угорь"], "30":["Угорь"]
        },"base":{"12":["Угорь"]}}
    }});
    assert!(reconcile(&mut profile));
    for id in ["11", "30"] {
        assert_eq!(
            profile[FIELD]["progress"]["extra"][id],
            json!(["Угорь", "Ёрш-носарь"])
        );
        assert_eq!(
            profile[FIELD]["auto"]["extra"][id]["species"]["Ёрш-носарь"],
            "Экстра №3"
        );
    }
    assert_eq!(profile[FIELD]["extra"], json!([3, 6]));
    assert!(!reconcile(&mut profile));
    let mut imported = json!({});
    merge(&mut imported, &profile);
    merge(&mut imported, &profile);
    assert_eq!(imported, profile);
    imported[FIELD]["progress"]["extra"]["3"] = json!([]);
    reconcile(&mut imported);
    assert_eq!(imported[FIELD]["progress"]["extra"]["11"], json!(["Угорь"]));
    assert_eq!(imported[FIELD]["progress"]["extra"]["30"], json!(["Угорь"]));
    assert!(BOOKS[0].done(&imported, &BOOKS[0].quests[5]));
}

#[test]
fn only_proven_water_weight_and_gear_transfer() {
    let mut user = json!({"newYear2027":{"progress":{
        "extra":{"3":["Елец","Ёрш","Берш","Подуст"],"13":["Ёрш-носарь"],"2":["Краппи белый","Солнечник красноухий"]},
        "base":{"9":["Окунь","Судак"],"23":["Сомик канальный"]}
    }}});
    reconcile(&mut user);
    let data = &user[FIELD];
    assert_eq!(data["extra"], json!([1]));
    assert_eq!(data["base"], json!([3, 15]));
    assert_eq!(data["progress"]["extra"]["30"], json!(["Ёрш-носарь"]));
    assert!(data["progress"]["extra"]["11"].is_null());
    assert!(data["progress"]["base"]["2"].is_null());
    assert_eq!(
        data["progress"]["extra"]["10"],
        json!(["Краппи белый", "Солнечник красноухий", "Сомик канальный"])
    );
    assert!(!reconcile(&mut user));
}

#[test]
fn overlapping_sources_do_not_create_circular_credit_or_exceed_the_goal() {
    let mut user = json!({"newYear2027":{"progress":{
        "extra":{"3":["Ёрш-носарь"],"11":["Линь золотистый","Амур чёрный"]},
        "base":{"12":["Угорь","Сиг острожский"],"25":["Ёрш-носарь"]}
    }}});
    let data = &mut user[FIELD];
    data["progress"]["extra"]["30"] = json!(["Белуга каспийская"]);
    reconcile(&mut user);
    assert_eq!(user[FIELD]["extra"], json!([11, 30]));
    assert_eq!(arr(&user[FIELD]["progress"]["extra"]["30"]).len(), 5);
    user[FIELD]["progress"]["extra"]["3"] = json!([]);
    reconcile(&mut user);
    assert_eq!(user[FIELD]["progress"]["extra"]["11"][2], "Угорь");
    assert_eq!(user[FIELD]["extra"], json!([11, 30]));
    user[FIELD]["progress"]["base"]["12"] = json!([]);
    reconcile(&mut user);
    assert_eq!(user[FIELD]["progress"]["extra"]["11"][2], "Ёрш-носарь");
    assert_eq!(user[FIELD]["extra"], json!([11]));
    user[FIELD]["progress"]["base"]["25"] = json!([]);
    reconcile(&mut user);
    assert_eq!(user[FIELD]["extra"], json!([]));
    assert_eq!(
        user[FIELD]["progress"]["extra"]["30"],
        json!(["Белуга каспийская", "Линь золотистый", "Амур чёрный"])
    );
}

#[test]
fn a_single_confirmed_catch_can_finish_a_weight_goal_without_fabricating_grams() {
    let mut user =
        json!({"newYear2027":{"progress":{"base":{"27":["Сиг куорский"]},"extra":{"31":200}}}});
    reconcile(&mut user);
    assert_eq!(user[FIELD]["extra"], json!([31]));
    assert_eq!(user[FIELD]["progress"]["extra"]["31"], 200);
    user[FIELD]["progress"]["base"]["27"] = json!([]);
    reconcile(&mut user);
    assert_eq!(user[FIELD]["extra"], json!([]));
    assert_eq!(user[FIELD]["progress"]["extra"]["31"], 200);
}

#[test]
fn all_multi_step_goals_have_choices_and_merge_separately() {
    let mut species = 0;
    let mut weights = 0;
    for book in BOOKS.iter() {
        for q in &book.quests {
            if q.species_goal > 0 {
                species += 1;
                assert!(q.choices.len() >= q.species_goal, "{}", q.title);
                assert_eq!(q.grams_goal, 0);
            }
            if q.grams_goal > 0 {
                weights += 1;
            }
        }
    }
    assert_eq!((species, weights), (25, 4));
    let mut user = json!({"newYear2027":{"progress":{"extra":{"3":["Ёрш","Налим"],"27":630}}}});
    let inc = json!({"newYear2027":{"progress":{"extra":{"3":["Ерш","Дрейссена","Пескарь","Акула"],"27":230},"base":{"21":["Карп чешуйчатый","Карп зеркальный"]}}}});
    merge(&mut user, &inc);
    merge(&mut user, &inc);
    let progress = &user[FIELD]["progress"];
    assert_eq!(
        progress["extra"]["3"],
        json!(["Ёрш", "Налим", "Дрейссена речная", "Пескарь обыкновенный"])
    );
    assert_eq!(progress["extra"]["27"], 630);
    assert_eq!(BOOKS[1].progress(&user), (2, 1));
    assert_eq!(user[FIELD]["extra"], json!([6]));
    assert_eq!(BOOKS[0].progress(&user), (1, 1));
}

#[test]
fn already_caught_species_are_excluded_from_mixed_posts() {
    let db = Db::from_json(json!({"waterbodies":[],"spots":[
        {"waterbody":"vyunok","coord":"1:2","posts":[
            {"id":"a","date":"2026-12-23T09:00:00Z","species":["Пескарь","Ёрш"]},
            {"id":"b","date":"2026-12-23T08:00:00Z","species":["Ёрш","Белоглазка"]}]}
    ]}))
    .unwrap();
    let q = &BOOKS[0].quests[2];
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-23T10:00:00Z")
        .unwrap()
        .timestamp_millis();
    let result = matching::find(
        &db,
        q,
        "",
        "",
        now,
        &[json!("Пескарь обыкновенный"), json!("Ёрш")],
    );
    assert_eq!(result.points[0].pi, 1);
    assert_eq!(result.points[0].fish, "Белоглазка");
    assert_eq!(result.species.len(), 1);
    assert_eq!(result.fresh, 1);
}

#[test]
fn all_pass_items_have_individual_images() {
    let atlas = image::load_from_memory(include_bytes!("prizes.png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(atlas.dimensions(), (512, 256));
    let mut sprites = std::collections::BTreeSet::new();
    for book in BOOKS.iter() {
        assert!(book.gifts.windows(2).all(|p| p[0].points < p[1].points));
        for gift in &book.gifts {
            assert!(!gift.items.is_empty());
            for (i, title) in gift.items.iter().enumerate() {
                assert!(!title.is_empty());
                let id = (gift.first + i) as u32;
                let icon =
                    image::imageops::crop_imm(&atlas, id % 8 * 64, id / 8 * 64, 64, 64).to_image();
                assert!(icon.pixels().filter(|p| p[3] > 0).count() > 60, "{title}");
                assert!(sprites.insert(id));
            }
        }
    }
    assert_eq!(sprites.len(), 32);
}

#[test]
fn routes_and_rewards_match_game() {
    for (i, b) in BOOKS.iter().enumerate() {
        let mut user = json!({});
        let mut route = vec![];
        for (j, q) in b.quests.iter().enumerate() {
            assert_eq!(q.number, j + 1);
            assert_eq!(
                q.points,
                if j < 9 {
                    1
                } else if j < [27, 23][i] {
                    2
                } else {
                    3
                }
            );
            if q.route > 0 {
                route.push(q.route);
                b.mark(&mut user, q, true);
            }
        }
        route.sort();
        assert_eq!(route, (1..=[31, 20][i]).collect::<Vec<_>>());
        assert_eq!(b.progress(&user).0, [62, 36][i]);
        assert_eq!(b.gifts.last().unwrap().points, [62, 36][i]);
        assert_eq!(b.gifts.len(), [11, 7][i]);
        for q in &b.quests {
            b.mark(&mut user, q, true);
        }
        assert_eq!(b.progress(&user), [(90, 42), (55, 29)][i]);
        assert_eq!(BOOKS[1 - i].progress(&user), (0, 0));
    }
}
#[test]
fn merge_marks_valid_quests_without_erasing_local_ones() {
    let mut profile = json!({"newYear2027":{"extra":[6]}});
    let source = json!({"newYear2027":{"extra":[1,1,77],"base":[1,30,"9"]}});
    merge(&mut profile, &source);
    merge(&mut profile, &source);
    assert_eq!(profile[FIELD], json!({"extra":[1,6],"base":[1]}));
}
#[test]
fn only_relevant_posts_contribute_to_date_and_activity() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-23T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    let db=Db::from_json(json!({"waterbodies":[],"spots":[
        {"waterbody":"vyunok","coord":"1:2","posts":[
            {"id":"a","date":"2026-12-23T11:00:00Z","species":["Судак светлопёрый"]},
            {"id":"b","date":"2026-11-20T01:00:00Z","species":["Судак"]}]},
        {"waterbody":"belaya","coord":"1:2","posts":[{"id":"c","date":"2026-12-22T11:00:00Z","species":["Судак"]}]},
        {"waterbody":"kuori","coord":"8:9","posts":[{"id":"d","date":"2026-12-22T11:00:00Z","species":["Судак"]}]},
        {"waterbody":"belaya","coord":"3:5","posts":[{"id":"e","date":"2027-01-02T11:00:00Z","species":["Судак"]}]},
        {"waterbody":"belaya","coord":"3:5","map":{"fx":-1,"fy":0.5},"posts":[{"id":"f","date":"2026-12-22T11:00:00Z","species":["Судак"]}]},
        {"waterbody":"vyunok","coord":"2:3","posts":[
          {"id":"g","date":"2026-12-23T10:00:00Z","species":["Елец"],"values":{"method":"Поплавочная ловля"}},
          {"id":"h","date":"2026-12-21T10:00:00Z","species":["Елец"],"values":{"method":"Доночная ловля"}}]}
    ]})).unwrap();
    let find =
        |n: usize, w: &str, f: &str| matching::find(&db, &BOOKS[0].quests[n - 1], w, f, now, &[]);
    let r = find(1, "", "");
    assert_eq!(r.fresh, 1);
    assert_eq!(
        r.points.iter().map(|p| (p.si, p.pi)).collect::<Vec<_>>(),
        [(1, 0), (0, 1)]
    );
    assert_eq!(find(1, "vyunok", "").fresh, 0);
    let filtered = find(3, "", "Елец");
    assert_eq!(filtered.points.len(), 1);
    assert_eq!(filtered.points[0].pi, 1);
    assert_eq!(filtered.points[0].count, 1);
    assert_eq!(find(9, "", "").fresh, 0);
}
#[test]
fn pole_reports_exclude_bottom_even_from_alternatives_and_species() {
    let ms = chrono::DateTime::parse_from_rfc3339("2026-12-23T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    let db=Db::from_json(json!({"waterbodies":[],"spots":[
        {"waterbody":"vyunok","coord":"99:121","posts":[
            {"id":"a","date":"2026-12-21T11:00:00Z","species":["Ёрш"],"values":{"rig":{"text":"Патерностер"},"clip":"10"}}]},
        {"waterbody":"vyunok","coord":"72:85","posts":[
            {"id":"b","date":"2026-12-22T11:00:00Z","species":["Елец"],"values":{"method":"Поплавочная ловля","rig":"Глухая"},"comment":"Донная ловля"}]},
        {"waterbody":"vyunok","coord":"98:119","posts":[
            {"id":"c","date":"2026-12-22T11:00:00Z","species":["Язь"],"values":{"method":"Поплавочная ловля","depth":"280 см"}}]},
        {"waterbody":"vyunok","coord":"92:114","posts":[
            {"id":"d","date":"2026-12-22T11:00:00Z","species":["Язь"],"values":{"method":"Доночная ловля"}},
            {"id":"e","date":"2026-12-05T11:00:00Z","species":["Лягушка"],"values":{"rig":"Глухая"}}]},
        {"waterbody":"vyunok","coord":"119:116","posts":[
            {"id":"f","date":"2026-12-21T11:00:00Z","species":["Густера"],"values":{"method":"Поплавочная ловля"},"comment":"Ловлю на мах."}]},
        {"waterbody":"vyunok","coord":"91:100","posts":[
            {"id":"g","date":"2026-12-21T11:00:00Z","species":["Синец"],"values":{"method":"Поплавочная ловля","rig":"Матчевая"}}]},
        {"waterbody":"vyunok","coord":"106:99","posts":[
            {"id":"h","date":"2026-12-21T11:00:00Z","species":["Окунь"],"values":{"clip":"12"},"comment":"В чате ловят на мах"}]}
    ]})).unwrap();
    let q = &BOOKS[0].quests[31];
    let r = matching::find(&db, q, "vyunok", "", ms, &[]);
    assert_eq!(r.fresh, 1);
    assert_eq!(
        r.points
            .iter()
            .map(|p| (p.si, p.pi, p.count, p.other_gear))
            .collect::<Vec<_>>(),
        [(4, 0, 1, false), (3, 1, 1, false)]
    );
    assert_eq!(
        r.species.into_iter().collect::<Vec<_>>(),
        ["Густера", "Лягушка"]
    );
    assert!(
        matching::find(&db, q, "vyunok", "Язь", ms, &[])
            .points
            .is_empty()
    );
    assert!(
        matching::find(&db, &BOOKS[1].quests[6], "vyunok", "", ms, &[])
            .points
            .is_empty()
    );
    assert_eq!(
        matching::find(&db, &BOOKS[0].quests[2], "vyunok", "Язь", ms, &[]).fresh,
        1
    );
}

#[test]
fn trophy_time_lure_and_recent_archive_are_distinct() {
    let ms = chrono::DateTime::parse_from_rfc3339("2026-12-23T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    let mut db=Db::from_json(json!({"waterbodies":[],"spots":[
        {"coord":"7:11","waterbody":"vyunok","posts":[
            {"id":"a","date":"2026-12-23T06:00:00Z","flags":["трофей"],"species":["Уклейка"],"values":{"gametime":"05:00"}},
            {"id":"b","date":"2026-12-23T05:10:00Z","flags":["трофей"],"species":["Уклейка"],"values":{"gametime":"23:30"}},
            {"id":"c","date":"2026-12-22T09:00:00Z","species":["Уклейка"],"values":{"gametime":"00:00"}}]},
        {"coord":"5:12","waterbody":"tunguska","posts":[
            {"id":"d","date":"2026-12-23T09:00:00Z","species":["Ленок острорылый"],"values":{"bait":"Orig Popper 4-F006"}},
            {"id":"e","date":"2026-12-10T09:00:00Z","species":["Ленок острорылый"],"values":{"bait":"Mouse White 35"}}]}
    ]})).unwrap();
    let night = matching::find(&db, &BOOKS[1].quests[27], "", "", ms, &[]);
    assert_eq!(
        (night.fresh, night.points[0].pi, night.points[0].count),
        (1, 1, 1)
    );
    let rodent = matching::find(&db, &BOOKS[0].quests[33], "", "", ms, &[]);
    assert_eq!((rodent.fresh, rodent.points[0].pi), (0, 1));
    let surface = matching::find(&db, &BOOKS[0].quests[37], "", "", ms, &[]);
    assert_eq!((surface.fresh, surface.points[0].pi), (1, 0));
    db.spots[0]["posts"][1]["values"]["gametime"] = json!("15:30");
    let day = matching::find(&db, &BOOKS[1].quests[27], "", "", ms, &[]);
    assert_eq!(day.fresh, 0);
    assert!(day.points[0].other_gear);
}

#[test]
fn catalog_matches_snapshot_when_available() {
    let Some(path) = std::env::var_os("FISHPOINT_TEST_DB") else {
        return;
    };
    let db = Db::from_json(data::parse(&std::fs::read(path).unwrap()).unwrap()).unwrap();
    for b in BOOKS.iter() {
        for q in &b.quests {
            assert!(q.waters.iter().all(|w| !db.name(w).is_empty()));
            let matches = matching::find(&db, q, "", "", Utc::now().timestamp_millis(), &[]);
            eprintln!(
                "{} #{} {} / {} points",
                b.key,
                q.number,
                matches.fresh,
                matches.points.len()
            );
            for p in &matches.points {
                let spot = &db.spots[p.si];
                if q.method == "pole" {
                    let post = &spot["posts"][p.pi];
                    assert!(!p.other_gear);
                    assert!(!matches!(
                        data::value(post, "method"),
                        "Донная ловля" | "Доночная ловля"
                    ));
                    assert!(!matches!(
                        data::value(post, "rig"),
                        "Патерностер" | "Простая донная" | "Болонская" | "Матчевая"
                    ));
                }
                assert!(q.allows(s(&spot["waterbody"])));
                assert!(!p.fish.is_empty());
                assert_eq!(
                    p.activity.latest,
                    spot["posts"][p.pi]["_ts"].as_i64().unwrap()
                );
            }
        }
    }
}
