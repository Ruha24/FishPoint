use super::*;
use egui::{Event, Modifiers, Pos2, RawInput, Rect};
fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let update = Arc::new(Update::new(dir.path().join("test.exe")));
    let photos = Arc::new(Photos::new(dir.path()).unwrap());
    let mut app = App::new(
        dir.path().to_owned(),
        photos,
        update,
        Arc::default(),
        Instant::now(),
    )
    .unwrap();
    app.images = Images::inert();
    let raw = json!({"generatedAt":"2026-12-20T05:30:00Z",
        "waterbodies":[{"slug":"amber","name":"Янтарное","level":26},{"slug":"test","name":"Норвежское море","level":34}],
        "spots":[{"waterbody":"amber","waterbodyName":"Янтарное","id":"amber:57-116","coord":"57:116","level":26,
            "posts":[{"id":"q","species":["Линь"],"date":"2026-12-19T13:00:00Z","values":{"clip":{"text":"34"}},"media":["a","a","b"]},
                     {"id":"p","species":["Линь Квольсдорфский"],"date":"2026-12-20T05:00:00Z","values":{"bait":{"text":"Червь"}},"media":[]}]}]});
    app.model.db = Db::from_json(data::parse(&serde_json::to_vec(&raw).unwrap()).unwrap()).unwrap();
    app.model.revision = 1;
    (dir, app)
}

struct Window {
    ctx: Context,
    size: egui::Vec2,
    dpi: f32,
}
impl Window {
    fn new(w: f32, h: f32, dpi: f32) -> Self {
        let ctx = Context::default();
        configure(&ctx);
        Self {
            ctx,
            size: vec2(w, h),
            dpi,
        }
    }
    fn draw(&self, app: &mut App, events: Vec<Event>) -> Vec<(String, Rect)> {
        self.input(app, events, Vec::new())
    }

    fn input(
        &self,
        app: &mut App,
        events: Vec<Event>,
        dropped_files: Vec<egui::DroppedFile>,
    ) -> Vec<(String, Rect)> {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            dropped_files,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(self.dpi);
        let output = self.ctx.run(input, |ctx| app.draw(ctx));
        let mut labels = Vec::new();
        for clipped in output.shapes {
            if let egui::Shape::Text(t) = clipped.shape {
                let b = t.visual_bounding_rect();
                if t.galley.text().trim().is_empty() || !clipped.clip_rect.intersects(b) {
                    continue;
                }
                assert!(
                    b.right() <= self.size.x + 2. && b.left() >= -2.,
                    "{} {:?} {:?} {} {b:?}",
                    self.size.x,
                    app.page.tab,
                    app.page.screen,
                    t.galley.text()
                );
                labels.push((t.galley.text().to_owned(), b));
            }
        }
        labels
    }
    fn click(&self, app: &mut App, label: &str) {
        self.draw(app, vec![]);
        let labels = self.draw(app, vec![]);
        let pos = labels
            .iter()
            .find(|r| r.0 == label)
            .unwrap_or_else(|| panic!("{label} not found {labels:?}"))
            .1
            .center();
        assert!(pos.y < self.size.y, "{label} {pos:?}");
        self.click_at(app, pos);
    }

    fn click_at(&self, app: &mut App, pos: Pos2) {
        for pressed in [true, false] {
            self.draw(
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    }

    fn drop_journal_file(&self, app: &mut App, path: PathBuf) {
        self.input(
            app,
            vec![],
            vec![egui::DroppedFile {
                path: Some(path),
                ..Default::default()
            }],
        );
        let start = Instant::now();
        loop {
            let labels = self.draw(app, vec![]);
            if !labels.iter().any(|(t, _)| t == "Проверяем фото…") {
                assert!(labels.iter().any(|(t, _)| t == "Убрать фото"), "{labels:?}");
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(8));
            thread::sleep(Duration::from_millis(12));
        }
    }
}

#[test]
fn photo_in_journal_survives_restart_and_can_be_replaced_or_removed() {
    let (dir, mut app) = fixture();
    let w = Window::new(1360., 935., 1.25);
    let file = dir.path().join("Фото рыбалки.webp");
    let bytes = crate::web("waterbodies/amber.webp").unwrap();
    let first = crate::journal_photos::id(bytes);
    fs::write(&file, bytes).unwrap();
    app.navigate(Action::Tab("journal"));
    app.navigate(Action::Water("amber".into()));
    w.click(&mut app, "+ Записать рыбалку");
    w.draw(&mut app, vec![]);
    w.draw(&mut app, vec![]);
    w.drop_journal_file(&mut app, file.clone());
    assert!(!dir.path().join("journal-photos").exists());
    w.click(&mut app, "Отмена");
    w.click(&mut app, "Не сохранять");
    assert_eq!(app.model.user["journal"], json!([]));
    assert!(!dir.path().join("journal-photos").exists());
    w.click(&mut app, "+ Записать рыбалку");
    w.draw(&mut app, vec![]);
    w.drop_journal_file(&mut app, file.clone());
    fs::remove_file(&file).unwrap();
    w.click(&mut app, "Сохранить");
    app.model.save().unwrap();
    assert_eq!(
        crate::journal_photos::read(dir.path(), &first).unwrap(),
        bytes
    );
    let db = std::mem::take(&mut app.model.db);
    drop(app);
    let mut app = App::new(
        dir.path().into(),
        Arc::new(Photos::new(dir.path()).unwrap()),
        Arc::new(Update::new(dir.path().join("test.exe"))),
        Arc::default(),
        Instant::now(),
    )
    .unwrap();
    app.model.db = db;
    assert_eq!(app.model.user["journal"][0]["photo"], first);
    let key = format!("/journal/{first}");
    let w = Window::new(1280., 940., 1.);
    let start = Instant::now();
    loop {
        let labels = w.draw(&mut app, vec![]);
        if app.images.loaded(&key) {
            let (_, edit) = labels.iter().find(|(t, _)| t == "Изменить").unwrap();
            w.click_at(&mut app, egui::pos2(640., edit.top() - 98.));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{labels:?}");
        thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(&app.page.screen, Screen::JournalPhoto(name) if name==&key));
    w.click(&mut app, "Закрыть");
    w.click(&mut app, "Изменить");
    w.draw(&mut app, vec![]);
    let second = crate::web("waterbodies/kuori.webp").unwrap();
    fs::write(&file, second).unwrap();
    w.drop_journal_file(&mut app, file.clone());
    w.click(&mut app, "Сохранить");
    let user = &app.model.user;
    assert_eq!(
        user["journal"][0]["photo"],
        crate::journal_photos::id(second)
    );
    assert_eq!(arr(&user["journal"]).len(), 1);
    let mut imported = json!([]);
    assert_eq!(journal::merge(&mut imported, &user["journal"]), 1);
    assert_eq!(imported, user["journal"]);
    w.click(&mut app, "Изменить");
    w.click(&mut app, "Убрать фото");
    w.click(&mut app, "Сохранить");
    assert!(app.model.user["journal"][0].get("photo").is_none());
    assert_eq!(fs::read(file).unwrap(), second);
}

#[test]
fn routes_and_compact_posts() {
    let (_dir, mut app) = fixture();
    let win = Window::new(1440., 920., 1.);
    win.click(&mut app, "Янтарное");
    assert_eq!(app.page.water, "amber");
    win.click(&mut app, "Линь");
    assert!(matches!(&app.page.screen,Screen::Fish(f,None) if f=="Линь"));
    win.click(&mut app, "57:116   ·   Янтарное");
    assert!(matches!(app.page.screen, Screen::Post(0, 1, 0)));
    app.navigate(Action::Frame(2));
    assert!(matches!(app.page.screen, Screen::Post(0, 1, 1)));
    assert_eq!(
        data::value(&app.model.db.spots[0]["posts"][1], "clip"),
        "34"
    );
    app.navigate(Action::Gallery(1));
    app.back();
    app.back();
    assert!(matches!(app.page.screen, Screen::Fish(..)));
    app.navigate(Action::Grounds("amber".into(), "Линь".into()));
    win.click(&mut app, "Последний пост");
    assert!(matches!(app.page.screen, Screen::Post(0, 1, 0)));
    app.back();
    app.back();
    app.back();
    win.click(&mut app, "По точкам");
    assert_eq!(app.page.mode, "spots");
    win.click(&mut app, "57:116");
    assert!(matches!(app.page.screen, Screen::Spot(0)));
}

#[test]
fn navigation_and_database_time_are_unambiguous() {
    let (_dir, mut app) = fixture();
    let win = Window::new(1440., 800., 1.);
    let root = app.page.id;
    win.click(&mut app, "Янтарное");
    win.click(&mut app, "Линь");
    win.click(&mut app, "Янтарное");
    assert_eq!(app.page.water, "amber");
    assert!(matches!(app.page.screen, Screen::Root));
    win.click(&mut app, "Назад");
    assert!(matches!(app.page.screen, Screen::Fish(..)));
    win.click(&mut app, "Все водоёмы");
    assert!(app.page.water.is_empty() && app.history.is_empty());
    assert_eq!(app.page.id, root);
    for (tab, visible) in [
        ("spots", true),
        ("builds", false),
        ("cafe", false),
        ("journal", false),
    ] {
        app.navigate(Action::Tab(tab));
        let labels = win.draw(&mut app, vec![]);
        for key in ["База точек", "20.12 08:30"] {
            assert_eq!(labels.iter().any(|(t, _)| t == key), visible, "{tab} {key}");
        }
        for clock in ["МСК", "Игра"] {
            assert!(labels.iter().any(|(t, _)| t == clock));
        }
    }
}

#[test]
fn cafe_picker_aligns_counts_and_selects_waters() {
    for (width, height, dpi) in [(500., 480., 1.5), (1440., 920., 1.)] {
        let (_dir, mut app) = fixture();
        app.model.cafe = json!({"groups":[
            {"name":"оз. Янтарное","orders":[{"fish":"Щука","price":"25","expires":4102444800000_i64},{"fish":"Линь","price":"10","expires":1}]},
            {"name":"Норвежское море","orders":[{"fish":"Треска","price":"5","expires":4102444800000_i64},{"fish":"Пикша","price":"50","expires":4102444800000_i64}]}
        ]});
        app.model.user["filters"]["days"] = json!(7);
        app.model.user["filters"]["countries"] = json!(["RU"]);
        let win = Window::new(width, height, dpi);
        win.click(&mut app, "Кафе");
        win.click(&mut app, "Все водоёмы");
        win.draw(&mut app, vec![]);
        let labels = win.draw(&mut app, vec![]);
        let rect = |key: &str| {
            labels
                .iter()
                .rev()
                .find(|(t, _)| t == key)
                .unwrap_or_else(|| panic!("{key} {labels:?}"))
                .1
        };
        assert!(labels.iter().any(|(t, _)| t == "Фильтры"));
        for (lake, level, n) in [("Янтарное", "26", "1"), ("Норвежское море", "34", "2")]
        {
            assert!(rect(lake).right() < rect(level).left());
            assert!((rect("Заказы").center().x - rect(n).center().x).abs() < 2.);
            assert!((rect(n).center().y - rect(lake).center().y).abs() < 3.);
            assert!(rect(n).bottom() < height);
        }
        let menu_item = rect("Янтарное").center();
        win.click_at(&mut app, menu_item);
        assert_eq!(app.page.water, "amber");
        win.click(&mut app, "Янтарное");
        win.click(&mut app, "Все водоёмы");
        assert!(app.page.water.is_empty());
        assert_eq!(app.model.user["filters"]["days"], 7);
    }
}

#[test]
fn build_controls_apply_and_clear_budget() {
    for (width, dpi) in [(500., 2.), (760., 1.25), (1440., 1.)] {
        let (_dir, mut app) = fixture();
        let win = Window::new(width, 900., dpi);
        win.click(&mut app, "Сборки");
        win.click(&mut app, "NEREST");
        assert_eq!(app.model.user["filters"]["buildSource"], "guide");
        win.click(&mut app, "Любой");
        win.draw(&mut app, vec![Event::Text("123,45".into())]);
        win.click(&mut app, "Применить");
        assert_eq!(app.model.user["filters"]["budget"], "123.45");
        let labels = win.draw(&mut app, vec![]);
        let center = |key: &str| labels.iter().find(|(t, _)| t == key).unwrap().1.center().y;
        assert!((center("×") - center("Применить")).abs() < 3.);
        win.click(&mut app, "×");
        assert_eq!(app.model.user["filters"]["budget"], "");
        win.click(&mut app, "Игроки");
        assert_eq!(app.model.user["filters"]["buildSource"], "posts");
        win.click(&mut app, "Все");
        assert_eq!(app.model.user["filters"]["buildSource"], "");
    }
}

#[test]
fn shared_navigation_fits_long_names_and_active_filters() {
    let (_dir, mut app) = fixture();
    app.model.db.waters[1]["name"] = json!("Ладожский Архипелаг");
    app.model.user["filters"]["days"] = json!(14);
    app.model.user["filters"]["level"] = json!("34");
    for (width, dpi) in [
        (500., 1.25),
        (560., 2.),
        (760., 1.5),
        (960., 1.),
        (1366., 1.25),
    ] {
        let win = Window::new(width, 700., dpi);
        for tab in ["spots", "journal", "builds", "cafe"] {
            app.navigate(Action::Tab(tab));
            app.navigate(Action::Water("test".into()));
            win.draw(&mut app, vec![]);
            let labels = win.draw(&mut app, vec![]);
            let nav = labels
                .iter()
                .filter(|(t, _)| {
                    matches!(
                        t.as_str(),
                        "Назад"
                            | "Все водоёмы"
                            | "Ладожский Архипелаг"
                            | "Экспорт"
                            | "Импорт"
                            | "По рыбе"
                            | "По точкам"
                            | "Карта"
                            | "×"
                    ) || t.starts_with("Фильтры")
                })
                .collect::<Vec<_>>();
            assert!(nav.len() >= 3, "{tab} {nav:?}");
            for (i, (a, r)) in nav.iter().enumerate() {
                for (b, t) in &nav[i + 1..] {
                    assert!(!r.intersects(*t), "{width} {tab} {a} {r:?} / {b} {t:?}");
                }
            }
        }
        win.click(&mut app, "×");
        assert_eq!(app.model.user["filters"]["level"], "");
        assert_eq!(app.page.water, "test");
        app.model.user["filters"]["days"] = json!(14);
        app.model.user["filters"]["level"] = json!("34");
    }
}

#[test]
fn player_previews_align_and_keep_details_accessible() {
    let (_dir, mut app) = fixture();
    let posts = &mut app.model.db.spots[0]["posts"];
    let pair = json!({"name":"Westhill Wingate FF130XH","reel":"Beluga Tagara II 6000"});
    posts[0]["rod"] = pair.clone();
    posts[0]["media"] = json!(["a", "a", "b"]);
    posts[0]["rod"]["photo"] = json!(2);
    posts[0]["rod"]["leader"] = json!("Флюорокарбон 8,2 кг");
    posts[0]["rod"]["test"] = json!("7–30 г");
    posts[0]["species"] = json!(["Хариус западносибирский", "Ленок", "Горбуша"]);
    posts[1]["rod"] = pair;
    posts[1]["media"] = json!([]);
    posts[1]["species"] = json!([]);
    app.model.user["filters"]["days"] = json!(0);
    app.model.user["filters"]["buildSource"] = json!("posts");
    app.navigate(Action::Tab("builds"));
    app.navigate(Action::Water("amber".into()));
    for theme in ["inventory", "classic", "showcase"] {
        app.model.user["theme"]["cards"] = json!(theme);
        for (width, dpi) in [(945., 1.), (1440., 1.25), (1920., 2.)] {
            let win = Window::new(width, 980., dpi);
            win.draw(&mut app, vec![]);
            let labels = win.draw(&mut app, vec![]);
            for name in ["Подробнее", "Рассчитать"] {
                let buttons: Vec<_> = labels.iter().filter(|(t, _)| t == name).collect();
                assert_eq!(buttons.len(), 2);
                assert!(
                    (buttons[0].1.top() - buttons[1].1.top()).abs() < 1.,
                    "{theme} {width} {buttons:?}"
                );
            }
            assert!(labels.iter().any(|(t, _)| t == "+2"));
            assert!(
                labels
                    .iter()
                    .any(|(t, _)| t.starts_with("от ") && t.ends_with("серебра"))
            );
            assert!(
                labels
                    .iter()
                    .any(|(t, _)| !t.starts_with("от ") && t.ends_with("серебра"))
            );
            assert!(!labels.iter().any(|(t, _)| t.contains("Учтено")
                || t.contains("с фото")
                || t.contains("Флюорокарбон")));
        }
    }
    let win = Window::new(1440., 1150., 1.);
    win.click(&mut app, "Рассчитать");
    win.click(&mut app, "Закрыть расчёт");
    win.click(&mut app, "Подробнее");
    let labels = win.draw(&mut app, vec![]);
    assert!(labels.iter().any(|(t, _)| t == "Открыть пост"));
    assert!(labels.iter().any(|(t, _)| t.contains("Удилище · с фото")));
    win.click(&mut app, "Все сборки");
    win.click(&mut app, "Фото снасти");
    assert!(matches!(app.page.screen, Screen::Post(0, 0, 1)));
    app.back();
    win.click(&mut app, "57:116");
    assert!(matches!(app.page.screen, Screen::Spot(0)));
}

#[test]
fn layout() {
    let (_dir, mut app) = fixture();
    if let Some(path) = std::env::var_os("FISHPOINT_TEST_DB") {
        let raw = data::parse(&fs::read(path).unwrap()).unwrap();
        app.model.db = Db::from_json(raw).unwrap();
    }
    let si = app
        .model
        .db
        .spots
        .iter()
        .position(|a| {
            a["waterbody"] == "amber" && a["posts"].as_array().is_some_and(|p| !p.is_empty())
        })
        .unwrap();
    let fish = s(&app.model.db.spots[si]["posts"][0]["species"][0]).to_owned();
    for (width, height, dpi) in [
        (500., 600., 1.),
        (540., 800., 2.),
        (600., 750., 1.25),
        (720., 630., 1.5),
        (860., 680., 1.),
        (900., 720., 1.25),
        (1024., 768., 1.),
        (1060., 720., 1.5),
        (1280., 720., 1.),
        (1366., 768., 1.),
        (1440., 920., 1.25),
        (1920., 1080., 1.5),
        (2560., 1440., 2.),
    ] {
        let win = Window::new(width, height, dpi);
        app.navigate(Action::Tab("spots"));
        for act in [
            Action::None,
            Action::Water("amber".into()),
            Action::Mode("spots"),
            Action::Mode("map"),
            Action::Mode("fish"),
            Action::Fish(fish.clone()),
            Action::Grounds("amber".into(), fish.clone()),
            Action::Spot(si),
            Action::Post(si, 0, 0),
            Action::Tab("journal"),
            Action::Tab("cafe"),
            Action::Tab("builds"),
            Action::Water("amber".into()),
        ] {
            app.navigate(act);
            win.draw(&mut app, vec![]);
            let labels = win.draw(&mut app, vec![]);
            assert!(labels.iter().any(|(t, r)| t == "FishPoint" && r.top() > 0.));
            if app.page.water.is_empty() && app.page.tab == "spots" {
                assert!(
                    labels
                        .iter()
                        .any(|(t, r)| t.ends_with("ур.") && r.top() < height),
                    "{width}: {labels:?}"
                );
            }
            if app.page.water == "amber"
                && app.page.mode == "fish"
                && app.page.tab == "spots"
                && matches!(app.page.screen, Screen::Root)
            {
                assert!(
                    labels
                        .iter()
                        .any(|(t, r)| t.contains("Виды рыб") && r.top() < height)
                );
            }
        }
    }
}

#[test]
fn theme_filters_and_favorites_round_trip() {
    let (dir, mut app) = fixture();
    let win = Window::new(1440., 768., 1.25);
    win.click(&mut app, "Оформление");
    win.click(&mut app, "Графит");
    win.click(&mut app, "Витрина");
    win.click(&mut app, "Сохранить");
    assert_eq!(app.model.user["theme"]["cards"], "showcase");
    assert_eq!(app.model.user["theme"]["panels"], "graphite");
    win.click(&mut app, "Оформление");
    win.click(&mut app, "Хаки");
    app.back();
    win.draw(&mut app, vec![]);
    assert_eq!(app.model.user["theme"]["panels"], "graphite");
    win.click(&mut app, "Фильтры");
    win.click(&mut app, "7 дней");
    win.click(&mut app, "Готово");
    assert_eq!(app.model.user["filters"]["days"], 7);
    app.navigate(Action::Water("amber".into()));
    app.navigate(Action::Spot(0));
    win.click(&mut app, "☆  В избранное");
    app.model.save().unwrap();
    let profile = Profile::new(dir.path()).read().unwrap().unwrap();
    assert_eq!(profile["favs"], json!(["amber:57-116"]));
    assert_eq!(profile["theme"]["cards"], "showcase");
    assert_eq!(profile["filters"]["days"], 7);
    assert_eq!(profile["filters"]["wbs"], json!(["amber"]));
}

#[test]
fn no_web_ui_or_embedded_runtime() {
    for name in [
        "index.html",
        "style.css",
        "app.js",
        "journal.js",
        "photo-zoom.js",
    ] {
        assert!(crate::web(name).is_none());
    }
    for name in [
        "guides.json",
        "waterbodies/amber.webp",
        "shop.json",
        "dawn.jpg",
        "icon.ico",
    ] {
        assert!(crate::web(name).is_some());
    }
}

#[test]
fn preview_never_leaks_into_autosave() {
    let (dir, mut app) = fixture();
    let win = Window::new(1440., 730., 1.5);
    let initial = app.model.user["theme"].clone();
    win.click(&mut app, "Оформление");
    win.click(&mut app, "Хаки");
    win.click(&mut app, "Север");
    win.draw(&mut app, vec![]);
    assert_eq!(
        win.ctx.style().visuals.panel_fill,
        appearance::palette("khaki").bg
    );
    app.model.save().unwrap();
    let saved = Profile::new(dir.path()).read().unwrap().unwrap();
    assert_eq!(saved["theme"], initial);
    win.click(&mut app, "Отмена");
    win.draw(&mut app, vec![]);
    assert_eq!(win.ctx.style().visuals.panel_fill, BG);
    assert_eq!(app.model.user["theme"], initial);
    win.click(&mut app, "Оформление");
    win.click(&mut app, "Как раньше");
    win.click(&mut app, "Сохранить");
    app.model.save().unwrap();
    let saved = Profile::new(dir.path()).read().unwrap().unwrap();
    assert_eq!(
        saved["theme"],
        json!({"cards":"classic","scene":"classic","panels":"classic"})
    );
}

#[test]
fn header_and_theme_fit_at_breakpoints() {
    let (_dir, mut app) = fixture();
    for (width, height, dpi) in [
        (500., 480., 2.),
        (680., 520., 1.5),
        (959., 600., 1.25),
        (960., 600., 1.75),
        (1049., 610., 1.),
        (1050., 610., 1.5),
        (1250., 720., 1.25),
        (1400., 790., 1.),
    ] {
        let w = Window::new(width, height, dpi);
        w.draw(&mut app, vec![]);
        let labels = w.draw(&mut app, vec![]);
        let header = labels
            .iter()
            .filter(|(_, r)| r.center().y < 51.)
            .collect::<Vec<_>>();
        for (i, (a, r)) in header.iter().enumerate() {
            for (b, t) in &header[i + 1..] {
                assert!(!r.intersects(*t), "{width} {a} {r:?} / {b} {t:?}");
            }
        }
        app.pages.chrome.open_theme(&app.model.user["theme"]);
        w.draw(&mut app, vec![]);
        let labels = w.draw(&mut app, vec![]);
        for key in ["Сохранить", "Отмена", "Как раньше", "Витрина"] {
            assert!(
                labels.iter().any(|(t, r)| t == key && r.bottom() < height),
                "{width} {key}"
            );
        }
        app.back();
    }
}

#[test]
fn search_and_feed_copy_do_not_navigate() {
    let (_dir, mut app) = fixture();
    let w = Window::new(1440., 800., 1.25);
    w.click(&mut app, "Рыба, наживка, координаты…");
    w.draw(&mut app, vec![Event::Text("Линь".into())]);
    assert_eq!(app.model.user["filters"]["q"], "Линь");
    w.click(&mut app, "×");
    assert_eq!(app.model.user["filters"]["q"], "");
    app.navigate(Action::Water("amber".into()));
    app.navigate(Action::Fish("Линь".into()));
    w.click(&mut app, "Копировать");
    assert!(matches!(app.page.screen, Screen::Fish(..)));
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|(text, _)| text.contains("57:116"))
    );
}
