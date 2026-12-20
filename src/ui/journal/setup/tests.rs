use super::*;
use serde_json::json;

#[test]
fn switch_mount_preserves_compatible_parts_and_clears_others() {
    let mut bait = "Пресноводный криль 25".to_owned();
    let mut setup = Setup::from_row(
        &json!({"setup":{"rig":"Классическая волосяная","mount":HAIR[4].0,
        "bait2":"Лосось 20","dip":"Пикантный лосось","parts":{"rod":"Удилище","sinker":"70 г","float":"Поплавок"}}}),
    );
    assert_eq!(setup.parts.len(), 2);
    let snow = RIGS.iter().find(|r| r.name == "Снеговик").unwrap();
    setup.select(snow, SNOW[1].0, &mut bait);
    assert_eq!(bait, "Пресноводный криль 25");
    assert!(setup.bait2.is_empty());
    assert_eq!(setup.dip, "Пикантный лосось");
    assert_eq!(setup.kinds(), ["pellet", "popup"]);
    setup.bait2 = "Лосось Pop-Up 20".into();
    let pop = RIGS
        .iter()
        .find(|r| r.name == "Классический Pop-up")
        .unwrap();
    setup.select(pop, POP[0].0, &mut bait);
    assert_eq!(bait, "Лосось Pop-Up 20");
    assert!(setup.bait2.is_empty());
    let lure = RIGS
        .iter()
        .find(|r| r.name == "Искусственная приманка")
        .unwrap();
    setup.select(lure, LURE[0].0, &mut bait);
    assert!(bait.is_empty() && setup.dip.is_empty());
    assert_eq!(setup.parts.len(), 1);
    assert_eq!(setup.parts["rod"], "Удилище");
}

#[test]
fn every_mount_has_catalogs_and_roundtrips() {
    for r in RIGS {
        for &(name, kinds) in r.mounts {
            let mut setup = Setup::default();
            setup.select(r, name, &mut String::new());
            assert_eq!(setup.kinds(), kinds);
            for code in kinds {
                assert!(!catalog::choices(code).is_empty(), "{code}");
            }
            let mut item = json!({});
            setup.write(&mut item);
            assert!(Setup::from_row(&item) == setup);
        }
    }
    for (code, start) in [
        ("pellet", "Пресноводный криль 25"),
        ("boilie", "Лосось 20"),
        ("dip", "Пикантный лосось"),
    ] {
        assert!(
            catalog::choices(code)
                .iter()
                .any(|label| label.starts_with(start))
        );
    }
    assert!(
        catalog::choices("boilie")
            .iter()
            .all(|s| !s.contains("Pop"))
    );
    for kind in [
        "rod", "reel", "hook", "line", "leader", "leadcore", "float", "feeder", "sinker", "bell",
        "zig",
    ] {
        assert!(!catalog::choices(kind).is_empty(), "{kind}");
    }
}

#[test]
fn corn_slots_survive_changes_in_order_without_filling_blanks() {
    for name in [
        "Классический Pop-up",
        "Метод Pop-up",
        "Chod",
        "Hinged Stiff",
    ] {
        let r = RIGS.iter().find(|r| r.name == name).unwrap();
        let mut setup =
            Setup::from_row(&json!({"setup":{"rig":name,"mount":"2 иск. кукурузы","dip":"Слива"}}));
        let mut first = "Craft Baits Клубника".to_string();
        assert_eq!(setup.kinds(), ["corn", "corn"]);
        assert!(setup.bait2.is_empty());
        setup.bait2 = "Old Pal Банан".into();
        setup.select(r, "Pop-up + 2 иск. кукурузы", &mut first);
        assert!(first.is_empty());
        assert_eq!(setup.bait2, "Craft Baits Клубника");
        assert_eq!(setup.more, ["Old Pal Банан"]);
        first = "Pop-up 14".into();
        setup.select(r, "2 иск. кукурузы + 2 иск. кукурузы", &mut first);
        assert_eq!(first, "Craft Baits Клубника");
        assert_eq!(setup.bait2, "Old Pal Банан");
        assert_eq!(setup.more, ["", ""]);
        setup.more = vec!["Old Pal Банан".into(), "Old Pal Мидии".into()];
        let mut item = json!({"bait":first});
        setup.write(&mut item);
        let mut loaded = Setup::from_row(&item);
        assert_eq!(
            loaded.values(&first).collect::<Vec<_>>(),
            [
                "Craft Baits Клубника",
                "Old Pal Банан",
                "Old Pal Банан",
                "Old Pal Мидии"
            ]
        );
        assert!(loaded.summary(&first).contains("Old Pal Мидии"));
        loaded.select(r, "2 иск. кукурузы", &mut first);
        assert_eq!(loaded.bait2, "Old Pal Банан");
        assert!(loaded.more.is_empty());
        assert_eq!(loaded.dip, "Слива");
        loaded.select(r, "Pop-up", &mut first);
        assert!(loaded.bait2.is_empty() && first.is_empty());
    }
}

#[test]
fn all_rigs_render_and_save_the_expected_number_of_positions() {
    let ctx = egui::Context::default();
    crate::ui::configure(&ctx);
    let mut total = 0;
    for r in RIGS.iter().filter(|r| !r.name.is_empty()) {
        let counts: &[usize] = match r.name {
            "Классическая волосяная" | "Метод классический" | "Карповая волосяная" => {
                &[1, 1, 2, 2, 2]
            }
            "Снеговик" => &[2, 2, 2, 2],
            "Классический Pop-up" | "Метод Pop-up" | "Chod" | "Hinged Stiff" => {
                &[1, 2, 2, 3, 2, 4]
            }
            "Maggot" => &[6, 11, 16],
            "Zig-Rig" => &[1, 2, 2],
            "Глухая"
            | "Скользящий поплавок"
            | "Болонская"
            | "Матчевая"
            | "Простая донная"
            | "Патерностер"
            | "Петлевая"
            | "Инлайн"
            | "Сбирулино с наживкой"
            | "Пилкерная"
            | "Донная морская"
            | "Донная морская с гремящим грузом" => &[1, 2],
            "Морской патерностер" => &[1, 2, 3],
            "Обезьянка" => &[1, 1],
            _ => &[1],
        };
        assert_eq!(r.mounts.len(), counts.len(), "{}", r.name);
        for (&(mount, slots), &count) in r.mounts.iter().zip(counts) {
            total += 1;
            assert_eq!(slots.len(), count, "{} {mount}", r.name);
            let mut first = String::new();
            let mut setup = Setup::default();
            setup.select(r, mount, &mut first);
            let names = (1..=count).map(|i| format!("N{i:02}")).collect::<Vec<_>>();
            first.clone_from(&names[0]);
            if count >= 2 {
                setup.bait2.clone_from(&names[1]);
            }
            assert_eq!(setup.more.len(), count.saturating_sub(2));
            if count > 2 {
                setup.more.clone_from_slice(&names[2..]);
            }
            if r.dip {
                setup.dip = "Дип 42".into();
            }
            for width in [382., 720.] {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 1450.),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.push_id((r.name, mount), |ui| setup.show(ui, &mut first));
                    });
                });
                let text = out
                    .shapes
                    .into_iter()
                    .filter_map(|s| {
                        if let egui::Shape::Text(t) = s.shape {
                            Some(t.galley.text().to_owned())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>();
                for v in &names {
                    assert_eq!(
                        text.iter().filter(|t| t.contains(v)).count(),
                        1,
                        "{} {mount} {v} {text:?}",
                        r.name
                    );
                }
                assert_eq!(text.iter().any(|t| t == "Дип 42"), r.dip);
            }
            let mut item = json!({"bait":first});
            setup.write(&mut item);
            let saved = Setup::from_row(&item);
            assert!(saved == setup, "{} {mount}", r.name);
            assert_eq!(
                saved
                    .values(item["bait"].as_str().unwrap())
                    .take(count)
                    .collect::<Vec<_>>(),
                names
            );
        }
    }
    println!(
        "{} rigs, {total} combinations including legacy",
        RIGS.len() - 1
    );
}

#[test]
fn matching_rig_prefers_filled_slots_and_does_not_change_models() {
    let free = Setup {
        first: "corn".into(),
        second: "corn".into(),
        bait2: "Old Pal Клубника".into(),
        ..Default::default()
    };
    let pop = RIGS
        .iter()
        .find(|r| r.name == "Классический Pop-up")
        .unwrap();
    assert_eq!(
        free.best_mount(pop, "Craft Baits Клубника"),
        "2 иск. кукурузы"
    );
    let zig = RIGS.iter().find(|r| r.name == "Zig-Rig").unwrap();
    assert_eq!(
        free.best_mount(zig, "Craft Baits Клубника"),
        "Пенка Zig-Rig + иск. кукуруза"
    );
    let mut setup = Setup::from_row(
        &json!({"setup":{"rig":"Zig-Rig","mount":ZIG[1].0,"bait2":"B","parts":{"size":"10","size2":"20"}}}),
    );
    assert_eq!(setup.parts.len(), 2);
    let mut first = "A".to_owned();
    setup.select(zig, ZIG[2].0, &mut first);
    assert_eq!(first, "A");
    assert!(setup.bait2.is_empty() && !setup.parts.contains_key("size2"));
    let sea = RIGS
        .iter()
        .find(|r| r.name == "Морской патерностер")
        .unwrap();
    setup.select(sea, PATERNOSTER[2].0, &mut first);
    setup.parts.insert("hook3".into(), "#3".into());
    setup.parts.insert("leader2".into(), "50 см".into());
    setup.select(sea, PATERNOSTER[1].0, &mut first);
    assert!(setup.parts.contains_key("leader2") && !setup.parts.contains_key("hook3"));
}
