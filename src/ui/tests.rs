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
                assert!(
                    self.draw(app, vec![])
                        .iter()
                        .any(|(t, _)| t == "Убрать фото"),
                    "{labels:?}"
                );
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
    assert!(
        matches!(&app.page.screen, Screen::JournalPhoto(names,0) if names==std::slice::from_ref(&key))
    );
    w.click(&mut app, "Закрыть");
    w.click(&mut app, "Изменить");
    w.draw(&mut app, vec![]);
    let second = crate::web("waterbodies/kuori.webp").unwrap();
    fs::write(&file, second).unwrap();
    w.drop_journal_file(&mut app, file.clone());
    w.click(&mut app, "Сохранить");
    let second_key = crate::journal_photos::id(second);
    assert_eq!(
        app.model.user["journal"][0]["photos"],
        json!([first, second_key])
    );
    w.draw(&mut app, vec![]);
    let labels = w.draw(&mut app, vec![]);
    let edit = labels.iter().find(|(t, _)| t == "Изменить").unwrap().1;
    w.click_at(&mut app, egui::pos2(950., edit.top() - 98.));
    assert!(
        matches!(&app.page.screen,Screen::JournalPhoto(keys,1) if keys==&[key,format!("/journal/{second_key}")])
    );
    w.click(&mut app, "←");
    assert!(matches!(&app.page.screen, Screen::JournalPhoto(_, 0)));
    w.click(&mut app, "Закрыть");
    let export = dir.path().join("test.json");
    crate::journal_photos::export(dir.path(), &export, &app.model.user).unwrap();
    let target = tempfile::tempdir().unwrap();
    let imported = crate::journal_photos::import(target.path(), &export).unwrap();
    assert_eq!(imported["journal"], app.model.user["journal"]);
    assert_eq!(
        crate::journal_photos::read(target.path(), &second_key).unwrap(),
        second
    );
    w.click(&mut app, "Изменить");
    w.click(&mut app, "Убрать фото");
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
fn release_banner_shows_the_version_before_and_after_download() {
    use crate::update::Status;
    let (_dir, mut app) = fixture();
    for (width, dpi) in [
        (500., 2.),
        (768., 1.),
        (1090., 1.25),
        (1210., 1.),
        (1440., 1.),
        (1914., 1.),
    ] {
        let win = Window::new(width, 800., dpi);
        for state in [
            Status::Current,
            Status::Downloading("1.10.13".into()),
            Status::Error(Some("1.10.13".into())),
            Status::Ready("1.10.13".into()),
        ] {
            app.model.update.set_status(state.clone());
            let rows = win.draw(&mut app, vec![]);
            let labels = |text: &str| rows.iter().any(|(t, _)| t == text);
            if state == Status::Current {
                assert!(labels(if width < 1090. {
                    "Версия"
                } else {
                    "Обновления"
                }));
                assert!(!rows.iter().any(|(t, _)| t.contains("1.10.13")));
                continue;
            }
            assert!(labels(if width < 1090. {
                "↑ 1.10.13"
            } else {
                "Новая 1.10.13"
            }));
            let title = rows
                .iter()
                .find(|(t, _)| t.starts_with("Вышла") && t.ends_with("1.10.13"))
                .unwrap_or_else(|| panic!("{width} {state:?} {rows:?}"))
                .1;
            let control = match state {
                Status::Downloading(_) => "Загружаем обновление…",
                Status::Ready(_) => "Установить и перезапустить",
                _ => "Повторить загрузку",
            };
            let action = rows.iter().find(|(s, _)| s == control).unwrap().1;
            assert!(
                title.right() < action.left(),
                "{width} {title:?} {action:?}"
            );
            assert_eq!(
                labels("Установить и перезапустить"),
                matches!(state, Status::Ready(_))
            );
            assert!(!app.model.restart.load(Ordering::Acquire));
        }
    }
}

#[test]
fn hidden_release_stays_in_header_and_restart_requires_a_click() {
    use crate::update::Status;
    let (_dir, mut app) = fixture();
    let win = Window::new(1440., 920., 1.);
    app.model.update.set_status(Status::Ready("1.10.1".into()));
    win.click(&mut app, "×");
    win.click(&mut app, "Новогодние задания");
    assert!(
        !win.draw(&mut app, vec![])
            .iter()
            .any(|(t, _)| t.starts_with("Вышла"))
    );
    win.click(&mut app, "Новая 1.10.1");
    assert!(!app.model.restart.load(Ordering::Acquire));
    win.click(&mut app, "Установить и перезапустить");
    assert!(app.model.restart.load(Ordering::Acquire));
}

#[test]
fn ready_banner_can_install_directly() {
    use crate::update::Status;
    let (_dir, mut app) = fixture();
    let win = Window::new(500., 680., 1.5);
    app.model.update.set_status(Status::Ready("1.10.1".into()));
    win.click(&mut app, "Установить и перезапустить");
    assert!(app.model.restart.load(Ordering::Acquire));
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
        if matches!(tab, "cafe" | "journal") {
            assert!(!labels.iter().any(|(t, _)| t == "Назад"), "{tab}");
        }
        for key in ["База точек", "20.12 08:30"] {
            assert_eq!(labels.iter().any(|(t, _)| t == key), visible, "{tab} {key}");
        }
        for clock in ["МСК", "Игра"] {
            assert!(labels.iter().any(|(t, _)| t == clock));
        }
    }
}

#[test]
fn catch_tab_opens_with_unknown_location() {
    let (_dir, mut app) = fixture();
    for width in [1440., 500.] {
        let w = Window::new(width, 800., 1.25);
        w.click(&mut app, "Улов");
        let labels = w.draw(&mut app, vec![]);
        for label in [
            "Запись улова",
            "Водоём для заданий",
            "Не указан",
            "Только Player.log",
        ] {
            assert!(labels.iter().any(|(t, _)| t == label), "{label} {labels:?}");
        }
        w.click(&mut app, "Только Player.log");
        assert_eq!(app.model.user["waterLogOnly"], width != 1440.);
        w.click(&mut app, "Новогодние задания");
        assert_eq!(app.page.tab, "quests");
    }
}

#[test]
fn wide_headers_stay_compact_at_different_heights() {
    let (_dir, mut app) = fixture();
    app.model.cafe = json!({"groups":[
        {"name":"оз. Янтарное","orders":[{"fish":"Щука","price":"25","expires":4102444800000_i64}]}
    ]});
    for (width, height, dpi, scene) in [
        (1366., 720., 1.25, "north"),
        (1904., 1020., 1., "dawn"),
        (1904., 1440., 2., "classic"),
        (1920., 1440., 1.5, "north"),
    ] {
        app.model.user["theme"]["scene"] = json!(scene);
        let win = Window::new(width, height, dpi);
        for (tab, keys, row) in [
            ("cafe", &["Все водоёмы", "Фильтры"][..], 33.),
            ("journal", &["Экспорт", "Импорт"], 33.),
            (
                "builds",
                &[
                    "Все",
                    "NEREST",
                    "Игроки",
                    "Бюджет до",
                    "Применить",
                    "Фильтры",
                ],
                106.,
            ),
            ("spots", &["Избранное", "Фильтры"], 106.),
        ] {
            app.navigate(Action::Tab(tab));
            win.draw(&mut app, vec![]);
            let labels = win.draw(&mut app, vec![]);
            let center = |key: &str| {
                labels
                    .iter()
                    .find(|(t, _)| t == key)
                    .unwrap_or_else(|| panic!("{key} {labels:?}"))
                    .1
                    .center()
                    .y
            };
            for key in keys {
                let y = center(key);
                assert!((y - row).abs() < 4., "{width} {height} {tab} {key} {y}");
            }
            if tab == "builds" {
                let players = labels.iter().find(|(t, _)| t == "Игроки").unwrap().1;
                let budget = labels.iter().find(|(t, _)| t == "Бюджет до").unwrap().1;
                assert!((0.0..80.0).contains(&(budget.left() - players.right())));
            }
            if tab == "cafe" {
                assert!((center("Заказы кафе") - center("Действующих заказов · 1")).abs() < 4.);
            }
        }
    }
}

#[test]
fn cafe_toolbar_stays_inside_header_and_sorts_orders() {
    for (width, dpi) in [(500., 1.5), (768., 1.25), (1904., 1.)] {
        let (_dir, mut app) = fixture();
        let now = chrono::Utc::now().timestamp_millis();
        app.model.cafe = json!({
            "sharedAt": now, "refreshAt": now + 3_600_000,
            "groups":[{"name":"оз. Янтарное","orders":[
                {"fish":"Линь","price":"25","expires":now + 600_000},
                {"fish":"Щука","price":"10","expires":now + 900_000}
            ]}]
        });
        let win = Window::new(width, 800., dpi);
        win.click(&mut app, "Кафе");
        win.draw(&mut app, vec![]);
        let labels = win.draw(&mut app, vec![]);
        let header =
            egui::containers::panel::PanelState::load(&win.ctx, egui::Id::new("navigation"))
                .unwrap()
                .rect;
        for key in [
            "FishPoint",
            "Заказы кафе",
            "По награде",
            "Действующих заказов · 2",
            "До сбора",
        ] {
            assert!(
                labels
                    .iter()
                    .any(|(t, r)| t.starts_with(key) && header.contains_rect(*r)),
                "{width} {key} {header:?} {labels:?}"
            );
        }
        assert!(
            labels
                .iter()
                .any(|(t, r)| t == "оз. Янтарное" && r.top() > header.bottom())
        );
        win.click(&mut app, "По награде ↑");
        win.click(&mut app, "Сначала срочные");
        assert_eq!(app.model.user["filters"]["cafeSort"], "time");
        let labels = win.draw(&mut app, vec![]);
        let position = |name| labels.iter().find(|(t, _)| t == name).unwrap().1.min;
        let first = position("Линь");
        let next = position("Щука");
        assert!(first.y < next.y || first.x < next.x);
    }
}

#[test]
fn cafe_picker_aligns_counts_and_selects_waters() {
    for (width, height, dpi) in [(500., 480., 1.5), (768., 560., 1.25), (1440., 920., 1.)] {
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
            assert_eq!(
                nav.iter().any(|(t, _)| t == "Назад"),
                matches!(tab, "spots" | "builds"),
                "{tab} {nav:?}"
            );
            assert!(
                nav.len() >= if tab == "cafe" { 2 } else { 3 },
                "{tab} {nav:?}"
            );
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

#[test]
fn completed_quests_stay_green_when_selected_in_every_theme() {
    for theme in ["classic", "graphite", "khaki"] {
        let (_dir, mut app) = fixture();
        app.navigate(Action::Tab("quests"));
        let w = Window::new(1440., 920., 1.);
        app.model.user["theme"]["panels"] = json!(theme);
        let palette = appearance::palette(theme);
        let borders = |app: &mut App| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, w.size)),
                ..Default::default()
            };
            w.ctx
                .run(input, |ctx| app.draw(ctx))
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Rect(r) if r.fill == Color32::from_rgb(15, 69, 45) => {
                        Some(r.stroke.color)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(borders(&mut app).is_empty());
        w.click(&mut app, "№1");
        let selected = borders(&mut app);
        assert_eq!(selected.len(), 2, "{theme}: список и подробности");
        assert!(selected.contains(&palette.accent));
        w.click(&mut app, "3 вида от 650 г каждый");
        let inactive = borders(&mut app);
        assert_eq!(inactive.len(), 1);
        assert!(!inactive.contains(&palette.accent));
        w.click(&mut app, "№1");
        assert_eq!(app.model.user["newYear2027"]["extra"], json!([]));
        assert!(borders(&mut app).is_empty());
    }
}

#[test]
fn new_year_tabs_checklist_post_and_return() {
    let (dir, mut app) = fixture();
    app.model.db = Db::from_json(json!({
        "waterbodies":[{"slug":"vyunok","name":"Вьюнок"}],
        "spots":[{"waterbody":"vyunok","waterbodyName":"Вьюнок","id":"v","coord":"95:104",
          "posts":[{"id":"s","date":Utc::now().to_rfc3339(),"species":["Судак"],"values":{"bait":"Твистер"},"media":[]}]}]
    })).unwrap();
    let win = Window::new(1440., 920., 1.25);
    win.click(&mut app, "Новогодние задания");
    win.click(&mut app, "№1");
    assert_eq!(app.model.user["newYear2027"]["extra"], json!([1]));
    win.click(&mut app, "Обычные · 29");
    win.click(&mut app, "№1");
    win.click(&mut app, "Экстра · 42");
    win.click(&mut app, "Выполнено");
    assert_eq!(app.model.user["newYear2027"]["extra"], json!([]));
    win.click(&mut app, "Последний пост");
    assert!(matches!(app.page.screen, Screen::Post(0, 0, _)));
    win.click(&mut app, "Назад");
    assert_eq!(app.page.tab, "quests");
    win.click(&mut app, "3 вида от 650 г каждый");
    let labels = win.draw(&mut app, vec![]);
    assert!(labels.iter().any(|(s, _)| s == "№2    +1"));
    app.model.save().unwrap();
    let profile = data::prepare_user(Profile::new(dir.path()).read().unwrap().unwrap());
    assert_eq!(profile["newYear2027"]["base"], json!([1]));
    assert_eq!(Page::root(&profile, 0).tab, "quests");
}

#[test]
fn new_year_full_catalog_on_real_snapshot() {
    let Some(path) = std::env::var_os("FISHPOINT_TEST_DB") else {
        return;
    };
    let (_dir, mut app) = fixture();
    app.model.db = Db::from_json(data::parse(&fs::read(path).unwrap()).unwrap()).unwrap();
    app.navigate(Action::Tab("quests"));
    for (width, height) in [(500., 600.), (960., 720.), (1440., 900.)] {
        let w = Window::new(width, height, 1.25);
        for (branch, count) in [("Экстра · 42", 42), ("Обычные · 29", 29)] {
            w.click(&mut app, branch);
            for n in 1..=count {
                w.click(&mut app, "№, рыба или снасть…");
                w.draw(&mut app, vec![Event::Text(n.to_string())]);
                w.click(&mut app, "Где ловить");
                let labels = w.draw(&mut app, vec![]);
                assert!(
                    labels
                        .iter()
                        .any(|(s, _)| s.starts_with(&format!("№{n}    +"))),
                    "{branch} {n} {width}"
                );
                if width < 950. {
                    w.click(&mut app, "К заданиям");
                }
                w.click(&mut app, "×");
            }
        }
    }
}

#[test]
fn earlier_keepnet_fish_require_confirmation_in_quest_32() {
    let (_dir, mut app) = fixture();
    let fields = |s: &str| s.split('\t').map(str::to_owned).collect::<Vec<_>>();
    app.recorder.recovery.receive(&fields("history\t15\t15"));
    app.recorder
        .recovery
        .receive(&fields("keepnet\tЁрш|47\tОкунь|110"));
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1450., 1100., 1.25);
    w.ctx.style_mut(|s| s.animation_time = 0.);
    w.click(&mut app, "№, рыба или снасть…");
    w.draw(&mut app, vec![Event::Text("32".into())]);
    let labels = w.draw(&mut app, vec![]);
    assert!(labels.iter().any(|(s, _)| s.starts_with("Виды  0 / 14")));
    assert!(!labels.iter().any(|(s, _)| s.starts_with("+ Окунь")));
    w.click(&mut app, "+ Ёрш · 47 г");
    let labels = w.draw(&mut app, vec![]);
    assert!(labels.iter().any(|(s, _)| s.starts_with("Виды  1 / 14")));
    assert!(!labels.iter().any(|(s, _)| s.starts_with("+ Ёрш")));
    assert!(app.model.user["newYear2027"]["caught"].is_null());
    let pass = fields("pass\textra\t32\tsteps\t3\t14");
    assert!(quests::read_card(&mut app.model.user, &pass).is_some());
    let labels = w.draw(&mut app, vec![]);
    assert!(labels.iter().any(|(s, _)| s.starts_with("Виды  3 / 14")));
    assert!(
        labels
            .iter()
            .any(|(s, _)| s.contains("Известно названий · 1"))
    );
    assert!(quests::read_card(&mut app.model.user, &pass).is_none());
}

#[test]
fn exact_pass_steps_correct_false_completion_in_list_and_details_after_restart() {
    let (dir, mut app) = fixture();
    app.model.user["newYear2027"] = json!({
        "extra":[1,2,3,4,6,10,11,15,30,32], "base":[3],
        "gamePoints":{"extra":15}, "passCount":{"extra":{"10":12}},
        "progress":{"extra":{"10":["Доросома северная","Солнечник синежаберный","Окунь малоротый",
            "Солнечник красноухий","Сомик канальный","Вармоус","Горбыль речной","Окунь большеротый",
            "Краппи чёрный","Окунь белый","Краппи белый"]}},
        "auto":{"extra":{"10":{"species":{"Краппи белый":"Обычные №3"}}}}
    });
    let read = |user: &mut Value, line: &str| {
        quests::read_card(
            user,
            &line.split('\t').map(str::to_owned).collect::<Vec<_>>(),
        )
    };
    let card =
        "pass\textra\t10\tsteps\t11\t12\tДоросома северная|715|losinoe|Глухая|Червь навозный|35";
    assert!(read(&mut app.model.user, card).is_some());
    assert!(read(&mut app.model.user, card).is_none());
    let list = "season\textra\t15\t90\t4\t11\t10|2|180";
    assert!(read(&mut app.model.user, list).is_none());
    app.model.save().unwrap();
    app.model.user = data::prepare_user(Profile::new(dir.path()).read().unwrap().unwrap());
    assert!(!quests::reconcile(&mut app.model.user));
    let state = &app.model.user["newYear2027"];
    assert_eq!(state["passCount"]["extra"]["10"], 11);
    assert_eq!(state["extra"], json!([1, 2, 3, 4, 6, 11, 15, 30, 32]));
    assert_eq!(arr(&state["progress"]["extra"]["10"]).len(), 11);
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1450., 1100., 1.);
    w.ctx.style_mut(|s| s.animation_time = 0.);
    w.click(&mut app, "№, рыба или снасть…");
    w.draw(&mut app, vec![Event::Text("10".into())]);
    let labels = w.draw(&mut app, vec![]);
    for text in [
        "15 / 90 очк.",
        "Поймано  11 / 12 видов",
        "Виды  11 / 12",
        "Осталось 1",
    ] {
        assert!(labels.iter().any(|(s, _)| s == text), "{text}");
    }
    assert!(
        !labels
            .iter()
            .any(|(s, _)| s == "Цель достигнута" || s.starts_with("По отметкам"))
    );
    assert!(read(&mut app.model.user, "pass\textra\t10\tdone\t1\t1").is_some());
    assert_eq!(
        app.model.user["newYear2027"]["passCount"]["extra"]["10"],
        12
    );
    assert!(arr(&app.model.user["newYear2027"]["extra"]).contains(&json!(10)));
}

#[test]
fn scanned_pass_fish_with_details_survive_restart() {
    let (dir, mut app) = fixture();
    let fields="pass\textra\t10\tsteps\t2\t12\tДоросома северная|700|losinoe|Глухая|Червь навозный|34\tСолнечник синежаберный|830|losinoe|Глухая|Червь навозный|36"
        .split('\t').map(str::to_owned).collect::<Vec<_>>();
    assert!(quests::read_card(&mut app.model.user, &fields).is_some());
    app.model.save().unwrap();
    app.model.user = data::prepare_user(Profile::new(dir.path()).read().unwrap().unwrap());
    assert!(!quests::reconcile(&mut app.model.user));
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1450., 1100., 1.25);
    w.ctx.style_mut(|s| s.animation_time = 0.);
    w.click(&mut app, "№, рыба или снасть…");
    w.draw(&mut app, vec![Event::Text("10".into())]);
    w.click(&mut app, "Поимки из пасса РР4");
    let labels = w.draw(&mut app, vec![]);
    for text in [
        "Виды  2 / 12",
        "Доросома северная · 700 г · 34 см",
        "Солнечник синежаберный · 830 г · 36 см",
    ] {
        assert!(labels.iter().any(|(s, _)| s.starts_with(text)), "{text}");
    }
}

#[test]
fn new_year_tackle_dropdown_switches_between_bottom_and_pole() {
    let (_dir, mut app) = fixture();
    app.model.db=Db::from_json(json!({
        "waterbodies":[{"slug":"vyunok","name":"Вьюнок"}],
        "spots":[
            {"id":"a","waterbody":"vyunok","coord":"12:34","posts":[{"id":"a","date":"2026-12-20T05:30:00Z","species":["Судак"],"values":{"rig":"Патерностер"}}]},
            {"id":"b","waterbody":"vyunok","coord":"56:78","posts":[{"id":"b","date":"2026-12-20T05:30:00Z","species":["Судак"],"values":{"rig":"Глухая"}}]}
        ]
    })).unwrap();
    app.navigate(Action::Tab("quests"));
    let win = Window::new(1450., 1200., 1.25);
    win.ctx.style_mut(|s| s.animation_time = 0.);
    for (before, choice, bottom, pole) in [
        ("Все подходящие", "Донка", true, false),
        ("Донка", "Мах", false, true),
        ("Мах", "Все подходящие", true, true),
    ] {
        win.click(&mut app, &format!("Снасть · {before}"));
        win.click(&mut app, choice);
        win.draw(&mut app, vec![]);
        let labels = win.draw(&mut app, vec![]);
        for (coordinate, visible) in [("12:34", bottom), ("56:78", pole)] {
            assert_eq!(
                labels.iter().any(|(s, _)| s == coordinate),
                visible,
                "{choice} {coordinate}"
            );
        }
    }
}

#[test]
fn new_year_catches_drive_points_and_survive_restart() {
    let (dir, mut app) = fixture();
    app.model.user["newYear2027"] = json!({"extra":[6],"base":[10,16],"progress":{"extra":{"3":["Налим","Дрейссена речная","Елец","Пескарь обыкновенный","Ёрш","Окунь","Язь"]}}});
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1550., 1060., 1.25);
    w.click(&mut app, "8 видов на донку");
    let first = w.draw(&mut app, vec![]);
    assert!(first.iter().any(|(s, _)| s == "Виды  7 / 8"));
    w.click(&mut app, "Отметить виды");
    w.click(&mut app, "Белоглазка");
    let full = w.draw(&mut app, vec![]);
    assert!(full.iter().any(|(s, _)| s == "Цель достигнута"));
    assert_eq!(app.model.user["newYear2027"]["extra"], json!([3, 6]));
    assert!(full.iter().any(|(s, _)| s == "2 / 90 очк."));
    w.click(&mut app, "Белоглазка");
    assert_eq!(app.model.user["newYear2027"]["extra"], json!([6]));
    w.click(&mut app, "Найти вид…");
    w.draw(&mut app, vec![Event::Text("синец".into())]);
    w.click(&mut app, "Синец");
    app.model.save().unwrap();
    let loaded = data::prepare_user(Profile::new(dir.path()).read().unwrap().unwrap());
    assert_eq!(loaded["newYear2027"]["progress"]["extra"]["3"][7], "Синец");
    assert_eq!(loaded["newYear2027"]["extra"], json!([3, 6]));
    assert_eq!(loaded["newYear2027"]["base"], json!([10, 16]));
}

#[test]
fn pole32_card_shows_progress_without_rod_settings() {
    let (dir, mut app) = fixture();
    let caught = json!([
        "Елец",
        "Ёрш",
        "Окунь",
        "Язь",
        "Голавль",
        "Уклейка",
        "Густера",
        "Линь",
        "Ротан"
    ]);
    app.model.user["newYear2027"] = json!({"progress":{"extra":{"32":caught}}});
    let win = Window::new(1440., 1000., 1.25);
    win.ctx.style_mut(|s| s.animation_time = 0.);
    app.navigate(Action::Tab("quests"));
    win.click(&mut app, "№, рыба или снасть…");
    win.draw(&mut app, vec![Event::Text("32".into())]);
    let labels = win.draw(&mut app, vec![]);
    assert!(labels.iter().any(|(t, _)| t == "Виды  9 / 14"));
    assert!(labels.iter().any(|(t, _)| t == "Актуальные точки"));
    assert!(
        !labels
            .iter()
            .any(|(t, _)| t.contains("Автозачёт №32") || t.contains("подтверждено удилищ"))
    );
    win.click(&mut app, "Отметить виды");
    assert_eq!(
        app.model.user["newYear2027"]["progress"]["extra"]["32"],
        caught
    );
    assert!(!dir.path().join("pole32.json").exists());
}

#[test]
fn new_year_automatic_credit_survives_reload_and_can_be_undone_at_source() {
    let (dir, mut app) = fixture();
    app.model.user["newYear2027"] = json!({"progress":{"extra":{"11":["Угорь","Амур чёрный"]}}});
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1550., 1060., 1.);
    w.click(&mut app, "8 видов на донку");
    w.click(&mut app, "Отметить виды");
    w.click(&mut app, "Ёрш-носарь");
    let data = &app.model.user["newYear2027"];
    assert_eq!(data["extra"], json!([11]));
    assert_eq!(data["progress"]["extra"]["11"][2], "Ёрш-носарь");
    assert_eq!(data["progress"]["extra"]["30"][0], "Ёрш-носарь");
    assert!(
        app.toast
            .as_ref()
            .unwrap()
            .0
            .contains("Экстра №11, Экстра №30")
    );
    app.model.save().unwrap();
    let mut profile = Profile::new(dir.path()).read().unwrap().unwrap();
    assert!(!quests::reconcile(&mut profile));
    app.model.user = profile;
    w.click(&mut app, "№, рыба или снасть…");
    w.draw(&mut app, vec![Event::Text("11".into())]);
    let rows = w.draw(&mut app, vec![]);
    assert!(
        rows.iter()
            .any(|(s, _)| s.contains("Ёрш-носарь (из «Экстра №3»)"))
    );
    w.click(&mut app, "×");
    w.click(&mut app, "8 видов на донку");
    w.click(&mut app, "Отметить виды");
    w.click(&mut app, "Ёрш-носарь");
    let data = &app.model.user["newYear2027"];
    assert_eq!(data["extra"], json!([]));
    assert_eq!(
        data["progress"]["extra"]["11"],
        json!(["Угорь", "Амур чёрный"])
    );
    assert_eq!(
        data["progress"]["extra"]["30"],
        json!(["Угорь", "Амур чёрный"])
    );
}

#[test]
fn cumulative_weight_can_be_added_and_corrected() {
    let (_dir, mut app) = fixture();
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1440., 920., 1.);
    w.click(&mut app, "№, рыба или снасть…");
    w.draw(&mut app, vec![Event::Text("27".into())]);
    for (g, key, expected) in [
        ("620", "Прибавить", 620),
        ("400", "Прибавить", 1020),
        ("950", "Задать итог", 950),
    ] {
        w.click(&mut app, "Вес, г");
        w.draw(&mut app, vec![Event::Text(g.into())]);
        w.click(&mut app, key);
        let progress = &app.model.user["newYear2027"];
        assert_eq!(progress["progress"]["extra"]["27"], expected);
        assert_eq!(
            arr(&progress["extra"]).contains(&json!(27)),
            expected >= 1000
        );
    }
}

#[test]
fn scan_control_is_available_on_quests_and_rewards() {
    for width in [500., 920., 1440.] {
        let (_dir, mut app) = fixture();
        let w = Window::new(width, 860., 1.);
        app.navigate(Action::Tab("quests"));
        w.click(&mut app, "Сканировать пасс");
        assert!(app.recorder.scan.message.contains("недоступен"));
        app.recorder.scan.running = true;
        app.recorder.scan.message = "Экстра · 20/42 заданий".into();
        w.click(&mut app, "Награды");
        let rows = w.draw(&mut app, vec![]);
        assert!(rows.iter().any(|(s, _)| s == "Остановить"));
        assert!(rows.iter().any(|(s, _)| s == "Экстра · 20/42 заданий"));
    }
}

#[test]
fn pass_game_scores_survive_restart_and_do_not_leak_into_clean_profile() {
    let (dir, mut app) = fixture();
    app.model.user["newYear2027"] = json!({"base":[2,6,10,16,26],"extra":[1,3,6,11,15,30,32]});
    for line in ["season\tbase\t12\t55\t3\t7", "season\textra\t13\t90\t3\t11"] {
        let fields = line.split('\t').map(str::to_owned).collect::<Vec<_>>();
        assert!(quests::read_card(&mut app.model.user, &fields).is_some());
    }
    app.model.save().unwrap();
    app.model.user = data::prepare_user(Profile::new(dir.path()).read().unwrap().unwrap());
    assert_eq!(
        app.model.user["newYear2027"]["base"],
        json!([2, 6, 10, 16, 26])
    );
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1434., 759., 1.);
    assert!(
        w.draw(&mut app, vec![])
            .iter()
            .any(|(s, _)| s == "13 / 90 очк.")
    );
    w.click(&mut app, "Обычные · 29");
    assert!(
        w.draw(&mut app, vec![])
            .iter()
            .any(|(s, _)| s == "12 / 55 очк.")
    );
    w.click(&mut app, "Награды");
    let labels = w.draw(&mut app, vec![]);
    for text in [
        "12 / 55 очк.",
        "13 / 90 очк.",
        "Открыто 3 из 7",
        "Открыто 3 из 11",
        "До следующей награды  ·  4 очк.",
        "До следующей награды  ·  1 очк.",
    ] {
        assert!(labels.iter().any(|(s, _)| s == text), "{text}");
    }
    w.click(&mut app, "11 очк.");
    w.draw(&mut app, vec![]);
    assert!(
        !w.draw(&mut app, vec![])
            .iter()
            .any(|(s, _)| s == "Осталось набрать 2 очк.")
    );
    let (_other_dir, other) = fixture();
    assert!(other.model.user["newYear2027"]["gamePoints"].is_null());
    assert!(arr(&other.model.user["newYear2027"]["base"]).is_empty());
}

#[test]
fn rewards_tab_shows_both_tracks_and_all_items_in_the_final_bundle() {
    let (_dir, mut app) = fixture();
    app.model.user["newYear2027"] = json!({"base":[10,16],"extra":[6]});
    app.navigate(Action::Tab("quests"));
    let w = Window::new(1366., 768., 1.25);
    w.click(&mut app, "Обычные · 29");
    w.click(&mut app, "Награды");
    let rows = w.draw(&mut app, vec![]);
    assert!(!rows.iter().any(|(s, _)| s.contains("Можно пропустить")));
    for label in [
        "Обычные",
        "Экстра",
        "4 / 55 очк.",
        "1 / 90 очк.",
        "Открыто 1 из 7",
        "Открыто 0 из 11",
        "36 очк.",
        "62 очк.",
    ] {
        assert!(rows.iter().any(|(s, _)| s == label), "{label}");
    }
    for (points, item) in [
        ("36 очк.", "Новогодний приз MMXXVII"),
        ("62 очк.", "Новогодний приз MMXXVII ЭКСТРА"),
    ] {
        w.click(&mut app, points);
        w.draw(&mut app, vec![]);
        let popup = w.draw(&mut app, vec![]);
        assert!(popup.iter().any(|(s, _)| s == item), "{item}");
        w.click(&mut app, "Закрыть");
    }
    app.back();
    let rows = w.draw(&mut app, vec![]);
    assert!(rows.iter().any(|(s, _)| s == "Выполнено 2 из 29"));
    assert_eq!(
        app.model.user["newYear2027"],
        json!({"base":[10,16],"extra":[6]})
    );
}

#[test]
fn rewards_pagination_can_reach_both_final_gifts() {
    let (_dir, mut app) = fixture();
    let w = Window::new(760., 860., 1.);
    app.navigate(Action::Tab("quests"));
    w.click(&mut app, "Награды");
    for (lane, label) in ["36 очк.", "62 очк."].into_iter().enumerate() {
        let rows = w.draw(&mut app, vec![]);
        let arrow = rows
            .iter()
            .filter(|(s, _)| s == "→")
            .nth(lane)
            .unwrap()
            .1
            .center();
        w.click_at(&mut app, arrow);
        assert!(w.draw(&mut app, vec![]).iter().any(|(s, _)| s == label));
    }
}

#[test]
fn new_year_small_window_and_missing_db() {
    let (_dir, mut app) = fixture();
    app.model.db = Db::default();
    for (width, height) in [
        (500., 480.),
        (760., 600.),
        (920., 680.),
        (960., 720.),
        (1024., 720.),
        (1200., 720.),
        (1440., 900.),
    ] {
        let w = Window::new(width, height, 1.25);
        app.pages.quests = Default::default();
        app.navigate(Action::Tab("quests"));
        w.click(&mut app, "Где ловить");
        let labels = w.draw(&mut app, vec![]);
        assert!(
            labels.iter().any(|(s, _)| s == "Выполнено"),
            "{width} {labels:?}"
        );
        if width < 950. {
            w.click(&mut app, "К заданиям");
        }
        w.click(&mut app, "Награды");
        w.draw(&mut app, vec![]);
        w.click(&mut app, "Экстра · 42");
    }
}

#[test]
fn journal_search_mount_and_dip_roundtrip() {
    let (_dir, mut app) = fixture();
    let w = Window::new(1360., 1100., 1.25);
    app.navigate(Action::Tab("journal"));
    app.navigate(Action::Water("amber".into()));
    w.click(&mut app, "+ Записать рыбалку");
    w.click(&mut app, "+ Трофей");
    w.click(&mut app, "Поиск рыбы");
    w.draw(&mut app, vec![Event::Text("кволь".into())]);
    w.click(&mut app, "Линь Квольсдорфский");
    w.click(&mut app, "Свободный выбор");
    w.click(&mut app, "Классическая волосяная");
    w.click(&mut app, "Тонущий бойл");
    w.click(&mut app, "Пеллетс + Тонущий бойл");
    for (field, query, label) in [
        (
            "Найти или вписать",
            "криль 25",
            "Пресноводный криль 25 · Old Pal",
        ),
        ("Вторая наживка", "лосось 20", "Лосось 20 · Old Pal"),
        ("Без дипа", "пикант", "Пикантный лосось · Mad Mayers"),
    ] {
        w.click(&mut app, field);
        w.draw(&mut app, vec![Event::Text(query.into())]);
        w.click(&mut app, label);
    }
    w.click(&mut app, "Сохранить");
    app.model.save().unwrap();
    let row = &app.model.user["journal"][0];
    let catch = &row["catches"][0];
    assert_eq!(catch["fish"], "Линь Квольсдорфский");
    assert_eq!(catch["bait"], "Пресноводный криль 25 · Old Pal");
    assert_eq!(catch["setup"]["bait2"], "Лосось 20 · Old Pal");
    assert_eq!(catch["setup"]["dip"], "Пикантный лосось · Mad Mayers");
    let old = row.clone();
    let mut imported = json!([]);
    assert_eq!(journal::merge(&mut imported, &app.model.user["journal"]), 1);
    assert_eq!(imported[0], old);
    w.click(&mut app, "Изменить");
    w.click(&mut app, "Сохранить");
    assert_eq!(old["catches"], app.model.user["journal"][0]["catches"]);
}

#[test]
fn journal_arrow_accepts_typing_and_custom_species() {
    let (_dir, mut app) = fixture();
    let w = Window::new(1100., 1010., 1.);
    app.navigate(Action::Tab("journal"));
    app.navigate(Action::Water("amber".into()));
    w.click(&mut app, "+ Записать рыбалку");
    w.click(&mut app, "+ Рыба");
    w.click(&mut app, "▼");
    w.draw(&mut app, vec![Event::Text("КВОЛЬ".into())]);
    w.click(&mut app, "Линь Квольсдорфский");
    w.click(&mut app, "▼");
    w.draw(&mut app, vec![Event::Text("Мой новый вид".into())]);
    w.click(&mut app, "Сохранить");
    assert_eq!(
        app.model.user["journal"][0]["catches"][0]["fish"],
        "Мой новый вид"
    );
}

#[test]
fn journal_drop_batch_uses_all_drafts_before_save() {
    let (dir, mut app) = fixture();
    app.images = Images::new(
        app.model.photos.clone(),
        Arc::new(Assets::new(dir.path()).unwrap()),
        dir.path(),
    );
    let w = Window::new(1120., 995., 1.);
    app.navigate(Action::Tab("journal"));
    app.navigate(Action::Water("amber".into()));
    w.click(&mut app, "+ Записать рыбалку");
    w.draw(&mut app, vec![]);
    let mut keys = Vec::new();
    let files = ["amber", "kuori", "ladoga", "amber"].map(|water| {
        let name = format!("waterbodies/{water}.webp");
        let bytes = crate::web(&name).unwrap();
        let path = dir.path().join(format!("{water}.webp"));
        fs::write(&path, bytes).unwrap();
        let key = crate::journal_photos::id(bytes);
        if !keys.contains(&key) {
            keys.push(key);
        }
        egui::DroppedFile {
            path: Some(path),
            ..Default::default()
        }
    });
    w.input(&mut app, vec![], files.into());
    let start = Instant::now();
    loop {
        let labels = w.draw(&mut app, vec![]);
        if labels.iter().any(|(s, _)| s == "Повторное фото пропущено")
            && keys
                .iter()
                .all(|key| app.images.loaded(&format!("/journal/{key}")))
        {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(12), "{labels:?}");
        thread::sleep(Duration::from_millis(15));
    }
    assert!(!dir.path().join("journal-photos").exists());
    w.click(&mut app, "Сохранить");
    assert_eq!(app.model.user["journal"][0]["photos"], json!(keys));
    for key in keys {
        assert!(crate::journal_photos::read(dir.path(), &key).is_ok());
    }
}

#[test]
fn journal_corn_montage_uses_separate_search_boxes() {
    let (dir, mut app) = fixture();
    let w = Window::new(1360., 1220., 1.25);
    app.navigate(Action::Tab("journal"));
    app.navigate(Action::Water("amber".into()));
    w.click(&mut app, "+ Записать рыбалку");
    w.click(&mut app, "+ Трофей");
    w.click(&mut app, "Поиск рыбы");
    w.draw(&mut app, vec![Event::Text("Карп зеркальный".into())]);
    w.click(&mut app, "Свободный выбор");
    w.click(&mut app, "Классический Pop-up");
    w.click(&mut app, "Pop-up");
    w.click(&mut app, "2 иск. кукурузы");
    for (field, query, label) in [
        ("Найти или вписать", "craft клуб", "Craft Baits Клубника"),
        ("Вторая наживка", "pal клуб", "Old Pal Клубника"),
        ("Без дипа", "пикант", "Пикантный лосось · Mad Mayers"),
    ] {
        w.click(&mut app, field);
        w.draw(&mut app, vec![Event::Text(query.into())]);
        w.click(&mut app, label);
    }
    w.click(&mut app, "Сохранить");
    app.model.save().unwrap();
    let item = &app.model.user["journal"][0]["catches"][0];
    assert_eq!(item["bait"], "Craft Baits Клубника");
    assert_eq!(item["setup"]["bait2"], "Old Pal Клубника");
    w.click(&mut app, "Изменить");
    w.click(&mut app, "2 иск. кукурузы");
    w.click(&mut app, "2 иск. кукурузы + 2 иск. кукурузы");
    for (field, query, label) in [
        ("Третья наживка", "craft мал", "Craft Baits Малина"),
        ("Четвёртая наживка", "pal бан", "Old Pal Банан"),
    ] {
        w.click(&mut app, field);
        w.draw(&mut app, vec![Event::Text(query.into())]);
        w.click(&mut app, label);
    }
    w.click(&mut app, "Сохранить");
    app.model.save().unwrap();
    let path = dir.path().join("journal.json");
    crate::journal_photos::export(dir.path(), &path, &app.model.user).unwrap();
    let user = crate::journal_photos::import(dir.path(), &path).unwrap();
    let mut imported = json!([]);
    assert_eq!(journal::merge(&mut imported, &user["journal"]), 1);
    let item = &imported[0]["catches"][0];
    assert_eq!(item["bait"], "Craft Baits Клубника");
    assert_eq!(item["setup"]["bait2"], "Old Pal Клубника");
    assert_eq!(
        item["setup"]["more"],
        json!(["Craft Baits Малина", "Old Pal Банан"])
    );
    assert_eq!(item["setup"]["dip"], "Пикантный лосось · Mad Mayers");
    app.model.user["journal"] = imported;
    w.click(&mut app, "Изменить");
    w.click(&mut app, "Сохранить");
    assert_eq!(
        app.model.user["journal"][0]["catches"],
        user["journal"][0]["catches"]
    );
}

fn clipboard_fixture(w: &Window, names: &[&str]) {
    let files = names
        .iter()
        .map(|name| format!("waterbodies/{name}.webp"))
        .collect::<Vec<_>>();
    w.ctx
        .data_mut(|d| d.insert_temp("fixture-photos".into(), files));
}

fn wait_for_photos(w: &Window, app: &mut App, label: &str) -> Vec<(String, Rect)> {
    let start = Instant::now();
    loop {
        let labels = w.draw(app, vec![]);
        if labels.iter().any(|(s, _)| s == label) {
            return w.draw(app, vec![]);
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "missing {label} {labels:?}"
        );
        thread::sleep(Duration::from_millis(12));
    }
}

#[test]
fn clipboard_choose_multiple_cancel_refresh_add_all_and_save() {
    let (dir, mut app) = fixture();
    let w = Window::new(1360., 955., 1.25);
    app.navigate(Action::Tab("journal"));
    app.navigate(Action::Water("amber".into()));
    w.click(&mut app, "+ Записать рыбалку");
    let names = ["amber", "ladoga", "kuori", "amber"];
    clipboard_fixture(&w, &names);
    w.click(&mut app, "Вставить из буфера");
    let labels = wait_for_photos(&w, &mut app, "Выбрано 0 из 3");
    let tiles = labels
        .iter()
        .filter(|(t, _)| t.contains(" × "))
        .collect::<Vec<_>>();
    assert_eq!(tiles.len(), 3);
    w.click_at(&mut app, tiles[0].1.center());
    w.click_at(&mut app, tiles[2].1.center());
    w.click(&mut app, "Добавить · 2");
    assert!(!dir.path().join("journal-photos").exists());
    clipboard_fixture(&w, &names);
    w.click(&mut app, "Вставить из буфера");
    wait_for_photos(&w, &mut app, "Уже в записи · 2");
    w.click(&mut app, "Выбрать все");
    w.click(&mut app, "Отмена");
    assert!(
        w.draw(&mut app, vec![])
            .iter()
            .any(|(s, _)| s == "Фото рыбалки · 2")
    );
    clipboard_fixture(&w, &[]);
    w.click(&mut app, "Вставить из буфера");
    wait_for_photos(&w, &mut app, "Нет новых фотографий");
    clipboard_fixture(&w, &["amber", "ladoga", "norway"]);
    w.click(&mut app, "Обновить");
    wait_for_photos(&w, &mut app, "Уже в записи · 1");
    w.click(&mut app, "Выбрать все");
    w.click(&mut app, "Снять выделение");
    w.draw(
        &mut app,
        vec![Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    w.click(&mut app, "Добавить · 2");
    w.click(&mut app, "Сохранить");
    app.model.save().unwrap();
    let expected = ["amber", "kuori", "ladoga", "norway"].map(|name| {
        let bytes = crate::web(&format!("waterbodies/{name}.webp")).unwrap();
        let key = crate::journal_photos::id(bytes);
        assert_eq!(
            crate::journal_photos::read(dir.path(), &key).unwrap(),
            bytes
        );
        key
    });
    assert_eq!(app.model.user["journal"][0]["photos"], json!(expected));
}

#[test]
fn clipboard_picker_back_keeps_editor_and_no_attachments() {
    let (dir, mut app) = fixture();
    let w = Window::new(800., 840., 1.);
    app.navigate(Action::Tab("journal"));
    app.navigate(Action::Water("amber".into()));
    w.click(&mut app, "+ Записать рыбалку");
    clipboard_fixture(&w, &["amber", "ladoga"]);
    w.click(&mut app, "Вставить из буфера");
    wait_for_photos(&w, &mut app, "Выбрано 0 из 2");
    w.click(&mut app, "Выбрать все");
    app.back();
    wait_for_photos(&w, &mut app, "Фото рыбалки · 0");
    w.click(&mut app, "Сохранить");
    assert!(app.model.user["journal"][0].get("photo").is_none());
    assert!(!dir.path().join("journal-photos").exists());
}
