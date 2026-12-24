use super::*;

#[test]
fn pass_scan_merges_overlapping_pages_and_reads_completed_and_weight_cards() {
    let command = scan_command();
    let goals = |branch: &str| {
        command
            .split('\t')
            .find(|s| s.starts_with(branch))
            .unwrap()
            .split(',')
            .collect::<Vec<_>>()
    };
    assert_eq!(goals("base")[12], "12");
    assert_eq!(goals("extra")[32], "14");
    assert_eq!(goals("extra")[27], "g1000");
    let mut user = json!({});
    let read = |user: &mut Value, message: &str| {
        pass::read_card(
            user,
            &message.split('\t').map(String::from).collect::<Vec<_>>(),
        )
    };
    let first = "pass\tbase\t12\tsteps\t7\t12\tЁрш|44||||\tГолавль|400||||\tЛещ|900||||\tЛинь|500||||\tОкунь|320||||\tНалим|3227||||";
    let next = "pass\tbase\t12\tsteps\t7\t12\tНалим|3227|old_burg|Простая донная|Кусочки рыбы|63\tРотан|60||||";
    assert!(read(&mut user, first).is_some());
    assert!(read(&mut user, next).is_some());
    assert!(read(&mut user, next).is_none());
    assert_eq!(arr(&user[FIELD]["progress"]["base"]["12"]).len(), 7);
    assert_eq!(user[FIELD]["passFish"]["base"]["12"]["Налим"]["cm"], "63");
    let single = "pass\textra\t6\tdone\t1\t1\tДрейссена речная|59|vyunok|Простая донная||9";
    assert!(read(&mut user, single).is_some());
    assert!(read(&mut user, single).is_none());
    let weight = "pass\textra\t27\tgrams\t650\t1000\tСинец|300|vyunok|||\tСинец|350|vyunok|||";
    assert!(read(&mut user, weight).is_some());
    assert!(read(&mut user, weight).is_none());
    assert_eq!(user[FIELD]["progress"]["extra"]["27"], 650);
    assert_eq!(arr(&user[FIELD]["passRows"]["extra"]["27"]).len(), 2);
    let third = format!("{weight}\tСинец|300|vyunok|||").replace("650", "950");
    assert!(read(&mut user, &third).is_some());
    assert!(read(&mut user, &third).is_none());
    assert_eq!(arr(&user[FIELD]["passRows"]["extra"]["27"]).len(), 3);
    assert_eq!(user[FIELD]["progress"]["extra"]["27"], 950);
    assert_eq!(user[FIELD]["passRows"]["extra"]["6"][0]["grams"], 59);
    assert!(user[FIELD]["caught"].is_null());
}

fn filter(place: &str, species: &str) -> PointFilter {
    PointFilter {
        place: place.into(),
        species: species.into(),
        ..Default::default()
    }
}

#[test]
fn overview_keeps_game_points_separate_and_only_imports_visible_tasks() {
    let read = |profile: &mut Value, line: &str| {
        read_card(
            profile,
            &line.split('\t').map(str::to_owned).collect::<Vec<_>>(),
        )
    };
    let mut profile = json!({});
    let page = "season\textra\t1\t90\t0\t11\t3|1|43\t6|1|180";
    assert!(read(&mut profile, page).is_some());
    assert_eq!(profile[FIELD]["extra"], json!([6]));
    assert_eq!(profile[FIELD]["passCount"]["extra"]["3"], 2);
    assert!(profile[FIELD]["progress"]["extra"]["3"].is_null());
    assert!(profile[FIELD]["caught"].is_null());
    assert!(read(&mut profile, page).is_none());
    assert!(read(&mut profile, "season\tbase\t12\t55\t3\t7").is_some());
    assert_eq!(BOOKS[1].game_points(&profile), Some(12));
    assert_eq!(BOOKS[1].progress(&profile), (0, 0));
    assert_eq!(BOOKS[0].game_points(&profile), Some(1));
    assert!(read(&mut profile, "season\textra\t13\t90\t3\t11\t32|3|180").is_some());
    assert_eq!(profile[FIELD]["extra"], json!([6, 32]));
    assert_eq!(profile[FIELD]["passCount"]["extra"]["32"], 14);
    assert_eq!(BOOKS[0].progress(&profile), (4, 2));
    assert_eq!(BOOKS[0].game_points(&profile), Some(13));
    let saved = profile.clone();
    for bad in [
        "season\textra\t13\t55\t3\t7",
        "season\tbase\t12\t55\t2\t7",
        "season\tbase\t56\t55\t7\t7",
        "season\tbase\t12\t55\t3\t7\t30|3|180",
        "season\textra\t0\t90\t0\t11\t1|1|180",
        "season\textra\t1\t90\t0\t11\t1|2|180",
        "season\textra\t1\t90\t0\t11\t1|1|181",
    ] {
        assert!(read(&mut profile, bad).is_none());
        assert_eq!(profile, saved);
    }
}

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
            {"id":"a","date":"2026-12-23T09:00:00Z","species":["Пескарь","Ёрш"],"values":{"method":"Донная ловля"}},
            {"id":"b","date":"2026-12-23T08:00:00Z","species":["Ёрш","Белоглазка"],"values":{"rig":"Патерностер"}}]}
    ]}))
    .unwrap();
    let q = &BOOKS[0].quests[2];
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-23T10:00:00Z")
        .unwrap()
        .timestamp_millis();
    let result = matching::find(
        &db,
        q,
        &filter("", ""),
        now,
        &[json!("Пескарь обыкновенный"), json!("Ёрш")],
        &Value::Null,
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
    let find = |n: usize, w: &str, f: &str| {
        matching::find(
            &db,
            &BOOKS[0].quests[n - 1],
            &filter(w, f),
            now,
            &[],
            &Value::Null,
        )
    };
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
    let r = matching::find(&db, q, &filter("vyunok", ""), ms, &[], &Value::Null);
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
        matching::find(&db, q, &filter("vyunok", "Язь"), ms, &[], &Value::Null)
            .points
            .is_empty()
    );
    assert!(
        matching::find(
            &db,
            &BOOKS[1].quests[6],
            &filter("vyunok", ""),
            ms,
            &[],
            &Value::Null
        )
        .points
        .is_empty()
    );
    assert_eq!(
        matching::find(
            &db,
            &BOOKS[0].quests[2],
            &filter("vyunok", "Язь"),
            ms,
            &[],
            &Value::Null
        )
        .fresh,
        1
    );
}

#[test]
fn float_carp_hair_is_a_pole_candidate_unless_other_tackle_is_known() {
    let post = json!({"values":{
        "method":{"text":"Поплавочная ловля"}, "rig":{"text":"Карповая волосяная"},
        "depth":{"text":"190 см"}, "bait":{"text":"Тесто медовое"}, "cast":{"text":"130%"}
    }});
    for q in BOOKS.iter().flat_map(|b| &b.quests) {
        if matches!(q.method.as_str(), "pole" | "pole_bolo") {
            let missing = gear::Choice::All.check(q, &post, &Value::Null).unwrap();
            assert!(missing.contains(&"тип удилища"));
        }
        if gear::Choice::options(q).contains(&gear::Choice::Pole) {
            let fixed = json!({"values":{"method":"Поплавочная ловля","rig":"Глухая"}});
            assert_eq!(
                gear::Choice::Pole.check(q, &post, &Value::Null),
                gear::Choice::Pole.check(q, &fixed, &Value::Null),
                "№{} {}",
                q.number,
                q.gear
            );
        }
    }
    let q = &BOOKS[0].quests[38];
    for (field, value) in [
        ("method", "Доночная ловля"),
        ("rig", "Классическая волосяная"),
        ("rod_type", "Матчевое"),
        ("rod_type", "Болонское"),
        ("clip", "8"),
        ("reel", "Adriatica 5000S"),
    ] {
        let mut bad = post.clone();
        bad["values"][field] = json!(value);
        assert!(gear::Choice::All.check(q, &bad, &Value::Null).is_none());
    }
    let mut photo = post;
    photo["rod"] = json!({"type":"Матчевое"});
    assert!(gear::Choice::All.check(q, &photo, &Value::Null).is_none());
    photo["rod"] = json!({"type":"Маховое", "rig":"Глухая"});
    assert_eq!(
        gear::Choice::All.check(q, &photo, &Value::Null),
        Some(vec![])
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
    let night = matching::find(
        &db,
        &BOOKS[1].quests[27],
        &filter("", ""),
        ms,
        &[],
        &Value::Null,
    );
    assert_eq!(
        (night.fresh, night.points[0].pi, night.points[0].count),
        (1, 1, 1)
    );
    let rodent = matching::find(
        &db,
        &BOOKS[0].quests[33],
        &filter("", ""),
        ms,
        &[],
        &Value::Null,
    );
    assert_eq!((rodent.fresh, rodent.points[0].pi), (0, 1));
    let surface = matching::find(
        &db,
        &BOOKS[0].quests[37],
        &filter("", ""),
        ms,
        &[],
        &Value::Null,
    );
    assert_eq!((surface.fresh, surface.points[0].pi), (1, 0));
    db.spots[0]["posts"][1]["values"]["gametime"] = json!("15:30");
    let day = matching::find(
        &db,
        &BOOKS[1].quests[27],
        &filter("", ""),
        ms,
        &[],
        &Value::Null,
    );
    assert_eq!(day.fresh, 0);
    assert!(day.points[0].other_gear);
}

#[test]
fn all_quest_gear_rules_accept_compatible_reports_and_reject_conflicts() {
    let rod = |name: &str| json!({"rod":{"type":name}});
    let values = |v: Value| json!({"values":v});
    let bait = |b: &str| values(json!({"bait":b}));
    let rig = |r: &str| values(json!({"rig":r}));
    let bottom = rig("Патерностер");
    let spin = rig("Джиговая");
    let pole = rig("Глухая");
    let picker = rod("Пикер");
    let feeder = rod("Фидер");
    let mut checked = std::collections::BTreeSet::new();
    let mut verify = |branch: usize, numbers: &[usize], good: &Value, bad: &Value| {
        for &n in numbers {
            let q = &BOOKS[branch].quests[n - 1];
            assert!(
                gear::Choice::All.check(q, good, &Value::Null).is_some(),
                "{} #{n} {}",
                branch,
                q.gear
            );
            assert!(
                gear::Choice::All.check(q, bad, &Value::Null).is_none(),
                "{} #{n} {}",
                branch,
                q.gear
            );
            assert!(
                gear::Choice::All
                    .check(q, &Value::Null, &Value::Null)
                    .is_none()
            );
            checked.insert((branch, n));
        }
    };
    verify(0, &[2, 5, 14, 17, 27, 32, 39, 42], &pole, &bottom);
    verify(0, &[3, 29], &bottom, &spin);
    verify(0, &[7, 12, 13, 20, 28, 35], &spin, &pole);
    verify(0, &[18], &rod_with_class("UL"), &rod_with_class("ML"));
    verify(0, &[21], &picker, &feeder);
    verify(0, &[22], &rod("Кастинговое"), &rod("Спиннинг"));
    verify(0, &[23], &rig("Болонская"), &pole);
    verify(0, &[24], &rod("Спиннинг"), &rod("Кастинговое"));
    verify(0, &[25], &feeder, &picker);
    verify(0, &[34], &bait("Mouse White 35"), &bait("Orig Popper"));
    verify(
        0,
        &[36],
        &json!({"comment":"Ловил с берега"}),
        &json!({"comment":"С лодки"}),
    );
    verify(0, &[37], &rod("Джерковое"), &rig("Оснастка с джеркбейтом"));
    verify(0, &[38], &bait("Balsa Walker"), &bait("Balsa Crank"));
    verify(0, &[41], &feeder, &rod("Карповое"));
    verify(
        1,
        &[1],
        &bait("Мотыль + Опарыш"),
        &bait("Искусственный мотыль"),
    );
    verify(1, &[2, 16], &spin, &bottom);
    verify(
        1,
        &[5],
        &values(json!({"rig":"Матчевая","bait":"Ручейник"})),
        &bait("Ручейник"),
    );
    verify(1, &[7, 11, 14, 29], &pole, &spin);
    verify(1, &[17], &bait("Зерно кукурузы"), &bait("Лосось (бойл)"));
    verify(1, &[18], &bait("Soturi 46g-010"), &bait("Zeiman Crank"));
    verify(1, &[21], &picker, &bottom);
    verify(
        1,
        &[22],
        &values(json!({"rod":"Пикер","bait":"Личинка подёнки"})),
        &values(json!({"rod":"Фидер","bait":"Бойл"})),
    );
    verify(1, &[23], &rig("Джиг с опушкой"), &spin);
    verify(1, &[24], &feeder, &rod("Карповое"));
    verify(1, &[27], &rig("Дропшот"), &rig("Искусственная приманка"));
    for (branch, book) in BOOKS.iter().enumerate() {
        for q in &book.quests {
            assert_eq!(checked.contains(&(branch, q.number)), q.gear_filter());
            if !q.gear_filter() {
                assert!(q.gear.starts_with("Любая снасть"));
                for post in [&spin, &bottom, &pole] {
                    assert!(gear::Choice::All.check(q, post, &Value::Null).is_some());
                }
            }
        }
    }
}

fn rod_with_class(class: &str) -> Value {
    json!({"rod":{"type":"Фидер","class":class}})
}

#[test]
fn gear_uses_local_photos_catalog_classes_lines_and_reel_limits() {
    let check =
        |n: usize, p: Value| gear::Choice::All.check(&BOOKS[0].quests[n - 1], &p, &Value::Null);
    let hash = "a".repeat(64);
    let p = json!({"media":[format!("/image/{hash}.jpg")],"values":{"method":"Донная ловля"}});
    let kits = json!({hash:{"name":"Kama Impuls P300"}});
    assert!(
        gear::Choice::All
            .check(&BOOKS[0].quests[20], &p, &kits)
            .is_some()
    );
    assert!(
        gear::Choice::All
            .check(&BOOKS[0].quests[24], &p, &kits)
            .is_none()
    );
    let kit = |reel: &str| json!({"rod":{"name":"Kama Fantazia FD370","reel":reel}});
    assert_eq!(check(25, kit("")).unwrap(), ["катушку"]);
    assert!(
        check(25, kit("Beluga Tagara II 3000 SHS"))
            .unwrap()
            .is_empty()
    );
    assert!(check(25, kit("Beluga Tagara II 4000 SHS")).is_none());
    assert!(check(29, kit("3500")).is_none());
    assert!(check(29, kit("4000")).is_some());
    assert!(check(41, kit("3000")).is_none());
    let cast = |reel: &str| json!({"rod":{"name":"Segun Ultima CST-M60UL","reel":reel}});
    assert!(
        check(28, cast("Низкопрофильная байткастовая"))
            .unwrap()
            .is_empty()
    );
    assert!(check(28, cast("Классическая байткастовая")).is_none());
    assert!(check(13, cast("")).unwrap().is_empty());
    assert!(check(13, json!({"rod":{"name":"Segun Ultima CST-M68ML"}})).is_none());
    assert!(
        check(
            32,
            json!({"rod":{"type":"Маховое","line":"1,6 кг","leader":"1 кг"}})
        )
        .is_none()
    );
    assert!(check(20,json!({"rod":{"name":"Express Fishing Corona S60L","line":"Simmons ExtraSilk - 22LB HK"}})).is_none());
    assert!(check(18, json!({"comment":"Класс L, леска 5,1 кг"})).is_none());
    assert!(
        check(18, json!({"comment":"Класс L, леска 5 кг"}))
            .unwrap()
            .is_empty()
    );
    assert!(check(25, json!({"comment":"Фидер, катушка 5000"})).is_none());
    assert!(check(5, json!({"rod":{"type":"Матчевое","rig":"Глухая"}})).is_none());
    assert!(
        check(
            3,
            json!({"values":{"method":"Доночная ловля","rig":"Джиговая"}})
        )
        .is_none()
    );
    assert!(
        check(
            3,
            json!({"values":{"method":"Доночная ловля"},"comment":"Поймал на мах"})
        )
        .is_none()
    );
}

#[test]
fn tackle_picker_only_offers_permitted_choices() {
    use gear::Choice::*;
    let options = |n: usize| gear::Choice::options(&BOOKS[0].quests[n - 1]);
    assert!(options(1).contains(&Bottom) && options(1).contains(&Pole));
    assert_eq!(options(2), [All, Pole, Bolo, Match]);
    assert_eq!(options(3), [All, Picker, Feeder, Carp]);
    assert_eq!(options(5), [All, Pole, Bolo]);
    assert_eq!(options(7), [All, Spin, Cast]);
    assert_eq!(options(41), [All, Picker, Feeder]);
    assert!(options(32).is_empty() && options(22).is_empty());
    assert!(
        Pole.check(
            &BOOKS[0].quests[2],
            &json!({"values":{"rig":"Глухая"}}),
            &Value::Null
        )
        .is_none()
    );
    let mut quests = Quests::default();
    quests.select(1);
    quests.points.tackle = Bottom;
    quests.select(2);
    assert_eq!(quests.points.tackle, All);
}

#[test]
fn tackle_picker_filters_posts_before_species_aggregation() {
    use gear::Choice::*;
    let ms = chrono::DateTime::parse_from_rfc3339("2026-12-23T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    let db=Db::from_json(json!({"waterbodies":[],"spots":[
        {"waterbody":"losinoe","coord":"12:34","posts":[
            {"id":"a","date":"2026-12-22T11:00:00Z","species":["Ёрш"],"values":{"rig":"Патерностер"}},
            {"id":"b","date":"2026-12-21T11:00:00Z","species":["Плотва обыкновенная"],"rod":{"type":"Фидер"}},
            {"id":"c","date":"2026-12-01T11:00:00Z","species":["Елец"],"values":{"rig":"Глухая"}}]},
        {"waterbody":"losinoe","coord":"12:35","posts":[
            {"id":"d","date":"2026-12-22T11:00:00Z","species":["Окунь"]}]}
    ]})).unwrap();
    let query = |tackle| {
        matching::find(
            &db,
            &BOOKS[0].quests[9],
            &PointFilter {
                tackle,
                ..filter("losinoe", "")
            },
            ms,
            &[],
            &Value::Null,
        )
    };
    let bottom = query(Bottom);
    assert_eq!((bottom.points.len(), bottom.fresh), (1, 1));
    assert_eq!((bottom.points[0].pi, bottom.points[0].count), (0, 2));
    assert_eq!(bottom.species.len(), 2);
    let pole = query(Pole);
    assert_eq!(
        (
            pole.points[0].pi,
            pole.points[0].count,
            pole.points[0].activity.recent
        ),
        (2, 1, 0)
    );
    assert_eq!(pole.species.into_iter().collect::<Vec<_>>(), ["Елец"]);
    assert_eq!(query(Feeder).points[0].pi, 1);
    assert!(query(Picker).points.is_empty());
    assert_eq!(query(All).points.len(), 2);
}

#[test]
fn feeder_filter_excludes_incompatible_gear_before_choosing_latest() {
    let ms = chrono::DateTime::parse_from_rfc3339("2026-12-23T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    let db=Db::from_json(json!({"waterbodies":[],"spots":[
        {"waterbody":"old_burg","coord":"21:67","posts":[
            {"id":"a","date":"2026-12-22T11:00:00Z","species":["Амур белый"],"rod":{"type":"Фидер","reel":"6000"}},
            {"id":"b","date":"2026-12-01T11:00:00Z","species":["Карп чешуйчатый"],"rod":{"type":"Фидер","reel":"2000"}}]},
        {"waterbody":"old_burg","coord":"12:34","posts":[
            {"id":"c","date":"2026-12-21T11:00:00Z","species":["Амур чёрный"],"rod":{"type":"Пикер","reel":"2000"}}]}
    ]})).unwrap();
    let r = matching::find(
        &db,
        &BOOKS[0].quests[24],
        &filter("old_burg", ""),
        ms,
        &[],
        &Value::Null,
    );
    assert_eq!((r.fresh, r.points.len()), (0, 1));
    assert_eq!((r.points[0].pi, r.points[0].count), (1, 1));
    assert_eq!(
        r.species.into_iter().collect::<Vec<_>>(),
        ["Карп чешуйчатый"]
    );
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
            let matches = matching::find(
                &db,
                q,
                &filter("", ""),
                Utc::now().timestamp_millis(),
                &[],
                &Value::Null,
            );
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
