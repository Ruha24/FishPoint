use super::*;
use serde_json::json;

const ROD: &str = "Westhill Wingate FF130XH";
const REEL: &str = "Beluga Tagara II 6000";
const LINE: &str = "Snake Invisible 7LB EMD 100m";

fn pair() -> Value {
    json!({"name":ROD,"reel":REEL})
}

fn sample(posts: Vec<Value>, filters: Value) -> (Vec<Build>, Listing) {
    let waters = [json!({"slug":"komarinoe","name":"Комариное","level":1})];
    let spots = [json!({"waterbody":"komarinoe","coord":"12:34","posts":posts})];
    let builds = index::index(&waters, &spots, &Value::Null);
    let user = json!({"filters":filters});
    let list = index::list(
        &builds,
        Query {
            waters: &waters,
            spots: &spots,
            user: &user,
            now: 10 * DAY,
            water: "komarinoe",
            facets: &Default::default(),
        },
    );
    (builds, list)
}

#[test]
fn all_guides_are_paired_and_the_guide_price_has_priority() {
    let data: Value = serde_json::from_slice(crate::web("guides.json").unwrap()).unwrap();
    let waters = data["waters"]
        .as_object()
        .unwrap()
        .keys()
        .map(|slug| json!({"slug":slug}))
        .collect::<Vec<_>>();
    let builds = index::index(&waters, &[], &Value::Null);
    assert_eq!(waters.len(), 18);
    assert_eq!(builds.len(), 69);
    assert!(
        builds
            .iter()
            .all(|b| b.parts[..2].iter().all(|r| !r.name.is_empty()))
    );
    assert_eq!(builds.iter().filter(|b| b.water == "losinoe").count(), 3);
    let (_, all) = sample(vec![], json!({"days":3}));
    assert_eq!(all.tips["komarinoe"], 2);
    let filters = json!({"level":"12","budget":"398","fish":["Карась серебряный"],"days":1});
    let (b, matched) = sample(vec![], filters.clone());
    assert_eq!(matched.groups.len(), 1);
    let kit = &b[matched.groups[0][0]];
    assert_eq!(kit.guide.as_ref().unwrap().id, "031");
    assert_eq!(kit.price, Some(39800));
    assert!(kit.parts[2].id.is_some());
    for (field, val) in [
        ("budget", json!("397.99")),
        ("fish", json!(["Лещ"])),
        ("level", json!("1")),
        ("buildSource", json!("posts")),
        ("q", json!("TeleStick TL13")),
    ] {
        let mut f = filters.clone();
        f[field] = val;
        assert!(sample(vec![], f).1.groups.is_empty(), "{field}");
    }
}

#[test]
fn no_incomplete_kits_in_filters_or_counts() {
    let mut posts = vec![
        json!({"rod":{"reel":REEL}}),
        json!({"rod":{"name":"Onega rods Soul Pole 7","type":"Маховое","line":LINE}}),
    ];
    for invalid in [
        "—",
        "На скрине",
        "Без катушки",
        "Не указана",
        "",
        "????",
        "Нет",
    ] {
        posts.push(json!({"rod":{"name":ROD,"reel":invalid}}));
    }
    let (_, listing) = sample(posts, json!({"buildSource":"posts"}));
    assert!(listing.totals.is_empty() && listing.choices.iter().all(Vec::is_empty));
    let p = json!({"rod":pair()});
    let t = json!({"values":{"rod":{"text":ROD},"reel":{"text":REEL}}});
    let (_, listing) = sample(vec![p, t], json!({"buildSource":"posts"}));
    assert_eq!(listing.groups.len(), 1);
    assert_eq!(listing.groups[0].len(), 2);
    assert_eq!(listing.totals["komarinoe"], 1);
}

#[test]
fn same_photo_priority_and_hash_after_reorder() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let mut p = json!({"media":[format!("/media/{b}.jpg"),"",format!("/media/{a}.jpg")],"rod":{"name":ROD,"line":LINE}});
    let mut local = json!({a.clone():{"reel":REEL,"line":LINE,"hook":"S4"}});
    p["rod"] = best_rig(&p, &local).unwrap();
    assert!(!rig::has_pair(&p));
    local[&a] = pair();
    p["rod"] = best_rig(&p, &local).unwrap();
    assert!(rig::has_pair(&p));
    assert_eq!(p["rod"]["photo"], 2);
    p["media"] = json!([format!("/media/{a}.jpg")]);
    assert_eq!(best_rig(&p, &Value::Null).unwrap()["photo"], 0);
    p["media"] = json!([]);
    assert!(best_rig(&p, &local).is_none());
    p["rod"] = json!({"name":ROD});
    p["values"]["reel"]["text"] = REEL.into();
    assert!(rig::has_pair(&p));
    let parts = rig::parts(&p);
    assert!(parts[0].source == Source::Photo && parts[1].source == Source::Post);
}

#[test]
fn line_is_optional_and_other_unknown_components_exclude_budgets() {
    let mut p = json!({"rod":pair()});
    let (sum, n, price) = index::quote(&rig::parts(&p));
    assert_eq!(n, 2);
    assert_eq!(price, Some(sum));
    assert!(sum > 0);
    for blank in ["?", "На скрине", "—", ""] {
        p["rod"]["line"] = blank.into();
        assert_eq!(index::quote(&rig::parts(&p)).2, price);
    }
    p["rod"]["line"] = LINE.into();
    let parts = rig::parts(&p);
    let full = sum + shop::item(parts[2].id).unwrap().price;
    assert_eq!(index::quote(&parts).2, Some(full));
    let mut calc = Calculator::new("test", &parts);
    assert_eq!(calc.total(), (3, full));
    calc.selected[2] = None;
    assert_eq!(calc.total(), (2, sum));
    assert_eq!(index::quote(&parts).2, Some(full));
    p["rod"]["hook"] = "?".into();
    assert_eq!(index::quote(&rig::parts(&p)).2, None);
    assert_eq!(index::budget(&money(1_002_455)), Some(1_002_455));
    assert_eq!(index::budget("0,001"), None);
}

#[test]
fn detail_deduplication_and_filters() {
    let mut p = json!({"rod":pair(),"species":["Лещ"],"country":"ru","_ts":8*DAY,
        "values":{"bait":{"text":"Orig Popper 4-F006 + Мотыль"},"leader":{"text":"Плетёный шнур, 6.8 кг, 60 см"}}});
    p["rod"]["leader"] = "Плетёный шнур 6,8 кг".into();
    p["rod"]["lure"] = "Ylin-Uistin Orig Popper 4-F006".into();
    p["rod"]["extras"] = json!(["Бусина", "Бусина"]);
    let (b, l) = sample(
        vec![p.clone()],
        json!({"q":"бусина 12:34","fish":["Лещ"],"countries":["ru"],"days":3}),
    );
    assert_eq!(l.groups.len(), 1);
    let kit = &b[l.groups[0][0]];
    assert_eq!(kit.facets[3], "5–10 кг");
    assert_eq!(kit.parts[3].note, "60 см");
    assert_eq!(kit.details.iter().filter(|p| p.kind == "extras").count(), 1);
    assert_eq!(
        kit.details.iter().find(|p| p.kind == "bait").unwrap().name,
        "Мотыль"
    );
    for mut filters in [
        json!({"countries":["de"]}),
        json!({"days":1}),
        json!({"level":"1"}),
        json!({"fish":["Щука"]}),
    ] {
        filters["buildSource"] = "posts".into();
        assert!(sample(vec![p.clone()], filters).1.groups.is_empty());
    }
}

#[test]
fn native_cards_calculator_and_post_list_fit_window() {
    use crate::ui::{Db, Images, configure};
    use egui::{Context, Pos2, RawInput, Rect};
    let p = json!({"id":"p","source":"rf4map","species":["Карась серебряный","Лещ"],
        "rod":{"name":ROD,"reel":REEL,"line":LINE,"leader":"Плетёный шнур 6,8 кг, 60 см",
            "hook":"Berserk Hooks Rage MR Series S 5/0 + Cobra SW Aberdeen S 3/0",
            "lure":"Ylin-Uistin Orig Popper 4-F006","photo":0},
        "media":["/test.jpg"],"values":{"bait":{"text":"Orig Popper 4-F006 + Мотыль"}},
        "_ts":8*DAY});
    let db = Db {
        waters: vec![json!({"slug":"komarinoe","name":"Комариное","level":1})],
        spots: vec![
            json!({"waterbody":"komarinoe","waterbodyName":"Комариное","coord":"12:34","posts":[p]}),
        ],
        ..Default::default()
    };
    let mut builds = Builds::default();
    let mut user = json!({"filters":{"days":7,"budget":"50000"}});
    let mut images = Images::inert();
    let themes = ["inventory", "classic", "showcase"].map(|key| json!({"cards":key}));
    let mut v = View {
        theme: &Value::Null,
        db: &db,
        user: &mut user,
        images: &mut images,
        water: "komarinoe",
        now: 10 * DAY,
        dirty: false,
        rigs: &Value::Null,
        cafe: &Value::Null,
        revision: 1,
        page: 1,
        action: Action::None,
    };
    for (width, scale) in [
        (500., 1.0),
        (540., 1.5),
        (768., 1.25),
        (840., 1.),
        (1024., 1.5),
        (1366., 1.25),
        (1920., 2.),
    ] {
        let ctx = Context::default();
        configure(&ctx);
        let mut heights = Vec::new();
        for selection in &themes {
            v.theme = selection;

            for mode in 0..4 {
                builds.reset();
                v.user["filters"]["buildSource"] = if mode == 0 {
                    "guide".into()
                } else {
                    "posts".into()
                };
                v.user["filters"]["budget"] = if mode == 0 { "50000".into() } else { "".into() };
                v.page += 1;
                builds.refresh(&v);
                assert!(!builds.listing.groups.is_empty());
                if mode == 2 {
                    let b = &builds.all[builds.listing.groups[0][0]];
                    builds.calc = Some(Calculator::new(&b.key, &b.parts));
                } else if mode == 3 {
                    builds.open = Some("p".into());
                }
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 1800.));
                let mut input = RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let right = ui.max_rect().right();
                        builds.show(ui, &mut v);
                        assert!(
                            ui.min_rect().right() <= right + 2.,
                            "Переполнение на ширине {width}, режим {mode} · {} > {right}",
                            ui.min_rect().right()
                        );
                    });
                });
                let mut labels = Vec::new();
                for shape in &out.shapes {
                    if let egui::Shape::Text(text) = &shape.shape {
                        let label = text.galley.text();
                        if label.trim().is_empty() {
                            continue;
                        }
                        let bounds = text.visual_bounding_rect();
                        if mode == 1 && label == "Подробнее" {
                            heights.push(bounds.top());
                        }
                        assert!(
                            bounds.left() >= -2. && bounds.right() <= width + 2.,
                            "{label} выходит за границу {width} в режиме {mode} · {bounds:?}"
                        );
                        labels.push(label);
                    }
                }
                let expected = match mode {
                    0 => "Comfort FD390",
                    1 => "Фото снасти",
                    2 => "Вернуть исходные модели",
                    _ => "Открыть пост",
                };
                assert!(
                    labels.iter().any(|label| label.contains(expected)),
                    "На ширине {width} не видно «{expected}»"
                );
            }
        }
        assert_eq!(heights.len(), 3);
        assert!(
            heights[0] < heights[1] && heights[1] < heights[2],
            "Высоты карточек при ширине {width} · {heights:?}"
        );
    }
}

#[test]
fn theme_grids_fit_narrow_and_wide_windows() {
    let columns = |width| {
        [Cards::Inventory, Cards::Classic, Cards::Showcase].map(|style| style.columns(width))
    };
    assert_eq!(columns(460.), [1, 1, 1]);
    assert_eq!(columns(730.), [2, 1, 1]);
    assert_eq!(columns(805.), [2, 2, 1]);
    assert_eq!(columns(1100.), [3, 2, 2]);
    assert_eq!(columns(1840.), [5, 4, 4]);
}
