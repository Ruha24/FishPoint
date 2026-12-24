mod appearance;
use appearance::{bold, colors, gradient};
mod builds;
mod cafe;
mod capture;
mod community;
mod data;
mod gallery;
mod images;
mod journal;
mod map;
mod post;
mod quests;
mod spots;
#[cfg(test)]
mod tests;
use data::{Db, fish_img, fish_key};
use egui::{Color32, RichText, Ui};
use images::Images;
use serde_json::{Value, json};
const ACCENT: Color32 = Color32::from_rgb(88, 223, 211);
const MUTED: Color32 = Color32::from_rgb(160, 187, 203);
const TEXT: Color32 = Color32::from_rgb(232, 245, 251);
const PANEL: Color32 = Color32::from_rgb(14, 37, 52);
const BG: Color32 = Color32::from_rgb(8, 23, 34);
const GOLD: Color32 = Color32::from_rgb(245, 193, 111);
const DAY: i64 = 86_400_000;

#[derive(Default, Debug)]
enum Action {
    #[default]
    None,
    Back,
    Water(String),
    Spot(usize),
    Post(usize, usize, usize), // индекс точки, индекс поста в s["posts"], кадр
    Frame(usize),
    Grounds(String, String), // slug, fish
    Toast(String),
    Fish(String),
    FilterSpot(String, String, usize),
    Tab(&'static str),
    Mode(&'static str),
    Filters,
    Refresh,
    ScanPass,
    Restart,
    CheckUpdate,
    Export,
    Import,
    Gallery(usize),
    JournalPhoto(Vec<String>, usize),
}
struct View<'a> {
    theme: &'a Value,
    db: &'a Db, // db.waters: Vec<Value>, db.spots: Vec<Value>, post["_ts"] ms, первоначальный p.rod как в JSON
    user: &'a mut Value, // включая user["filters"], после изменений v.dirty=true
    dirty: bool,
    now: i64,               // milliseconds UTC
    water: &'a str,         // текущий slug или ""
    images: &'a mut Images, // .draw(ui:&Ui,key:&str,rect:egui::Rect,cover:bool)->bool
    rigs: &'a Value,        // {digest:kit}
    cafe: &'a Value,        // /api/cafe
    action: Action,
    revision: u64, // меняется при загрузке новой базы, результатов OCR или импорте
    page: u64,     // стабильный id страницы, для ScrollArea::id_salt
}
fn card(ui: &Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(colors(ui).panel)
        .inner_margin(14)
        .corner_radius(12)
        .stroke(egui::Stroke::new(1.0_f32, colors(ui).line))
}
fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn norm(raw: &str) -> String {
    raw.to_lowercase().replace('ё', "е")
}
fn arr(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
mod chrome;
use crate::{assets::Assets, photos::Photos, profile::Profile, sync::SyncData, update::Update};
use anyhow::Result;
use chrono::Utc;
use egui::{Context, FontFamily, FontId, Key, PointerButton, TextStyle, vec2};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub(super) fn configure(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()))
        .join("Fonts");
    for (name, file) in [("Segoe", "segoeui.ttf"), ("Semibold", "seguisb.ttf")] {
        if let Ok(data) = fs::read(dir.join(file)) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(egui::FontData::from_owned(data)));
            let family = if name == "Segoe" {
                FontFamily::Proportional
            } else {
                FontFamily::Name("Semibold".into())
            };
            let mut list = fonts.families[&FontFamily::Proportional].clone();
            list.insert(0, name.to_owned());
            fonts.families.insert(family, list);
        }
    }
    let heading = if fonts.font_data.contains_key("Semibold") {
        FontFamily::Name("Semibold".into())
    } else {
        FontFamily::Proportional
    };
    ctx.set_fonts(fonts);
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.style_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.5));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::new(14.5, heading.clone()));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(13.));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::new(20., heading));
        style.spacing.item_spacing = vec2(9., 8.);
        style.spacing.button_padding = vec2(11., 6.);
        style.spacing.interact_size.y = 34.;
        style.interaction.selectable_labels = false;
        style.visuals = egui::Visuals::dark();
    });
    appearance::palette("classic").apply(ctx);
}

fn msk(ms: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp_millis(ms + 10_800_000)
        .filter(|_| ms > 0)
        .map(|t| t.format(format).to_string())
        .unwrap_or_else(|| "—".into())
}

#[derive(Clone, Debug, Default)]
enum Screen {
    #[default]
    Root,
    Fish(String, Option<usize>),
    Spot(usize),
    Post(usize, usize, usize),
    Gallery(usize, usize, usize),
    JournalPhoto(Vec<String>, usize),
    Grounds(String, String),
}
#[derive(Clone)]
struct Page {
    id: u64,
    screen: Screen,
    water: String,
    tab: String,
    mode: String,
}

impl Page {
    fn root(user: &Value, id: u64) -> Self {
        let f = &user["filters"];
        Self {
            id,
            screen: Screen::Root,
            tab: s(&f["tab"]).to_owned(),
            water: s(&f["wbs"][0]).to_owned(),
            mode: s(&f["view"]).to_owned(),
        }
    }
    fn save(&self, user: &mut Value) {
        let f = &mut user["filters"];
        f["wbs"] = if self.water.is_empty() {
            json!([])
        } else {
            json!([self.water])
        };
        f["tab"] = json!(self.tab);
        f["view"] = json!(self.mode);
    }
}

#[derive(Default)]
struct Pages {
    builds: builds::Builds,
    journal: journal::Journal,
    quests: quests::Quests,
    map: map::Map,
    gallery: gallery::Gallery,
    spots: spots::Spots,
    chrome: chrome::Chrome,
}
struct Model {
    db: Db,
    user: Value,
    cafe: Value,
    rigs: Value,
    assets: Arc<Assets>,
    photos: Arc<Photos>,
    sync: Arc<SyncData>,
    update: Arc<Update>,
    restart: Arc<AtomicBool>,
    dir: PathBuf,
    profile: Profile,
    loading: Option<mpsc::Receiver<Result<Db>>>,
    modified: Option<std::time::SystemTime>,
    revision: u64,
    pending: Option<Instant>,
    read_error: bool,
    load_error: String,
    clock: Arc<AtomicI64>,
    tick: Instant,
    last_check: Instant,
    clock_check: Instant,
    launch: Instant,
    started: bool,
}

pub(super) struct App {
    recorder: capture::Recorder,
    images: Images,
    model: Model,
    page: Page,
    history: Vec<Page>,
    pages: Pages,
    serial: u64,
    toast: Option<(String, Instant)>,
}
impl Model {
    fn load(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let path = self.dir.join("spots.json");
        self.modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        if self.modified.is_none() {
            return;
        }
        let photos = self.photos.clone();
        let (send, recv) = mpsc::channel();
        self.loading = Some(recv);
        thread::spawn(move || {
            let result = (|| -> Result<Db> {
                let raw = data::parse(&fs::read(path)?)?;
                photos.index(&raw);
                Db::from_json(raw)
            })();
            let _ = send.send(result);
        });
    }
    fn clock(&mut self) {
        let sync = self.sync.clone();
        let offset = self.clock.clone();
        self.clock_check = Instant::now();
        thread::spawn(move || {
            let t = Utc::now().timestamp_millis();
            if let Some(server) = sync.clock()["utcMs"].as_i64() {
                let delta = server + 500 - (t + Utc::now().timestamp_millis()) / 2;
                offset.store(
                    if delta.abs() < 1000 { 0 } else { delta },
                    Ordering::Relaxed,
                );
            }
        });
    }
    fn save(&mut self) -> Result<()> {
        anyhow::ensure!(
            !self.read_error,
            "Сохранение отключено. Проверьте user.json."
        );
        self.user["savedAt"] = json!(Utc::now().to_rfc3339());
        self.profile.save(self.user.clone(), "", 0, false)?;
        self.pending = None;
        Ok(())
    }
    fn background(&mut self, ctx: &Context, allow_reload: bool) -> bool {
        if let Some(rx) = &self.loading
            && (allow_reload || self.db.waters.is_empty())
        {
            match rx.try_recv() {
                Ok(Ok(db)) => {
                    self.db = db;
                    self.loading = None;
                    self.revision += 1;
                    self.load_error.clear();
                    return true;
                }
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.loading = None;
                    self.load_error = "Не удалось прочитать базу. Обновите её ещё раз.".into();
                }
                _ => ctx.request_repaint_after(Duration::from_millis(32)),
            }
        }
        if self.tick.elapsed().as_millis() >= 900 {
            self.tick = Instant::now();
            let mut next = self.photos.snapshot(false);
            if next["rigs"] != self.rigs {
                self.rigs = next["rigs"].take();
                self.revision += 1;
            }
            self.cafe = self.sync.cafe();
            if allow_reload
                && self.loading.is_none()
                && fs::metadata(self.dir.join("spots.json"))
                    .and_then(|m| m.modified())
                    .ok()
                    != self.modified
            {
                self.load();
            }
            if self.last_check.elapsed().as_secs() >= 900 {
                self.sync.refresh();
                self.update.start();
                self.last_check = Instant::now();
            }
            if self.clock_check.elapsed().as_secs() >= 900 {
                self.clock();
            }
        }
        if !self.started && !self.db.waters.is_empty() {
            self.started = true;
            if std::env::var_os("FISHPOINT_DIAGNOSTICS").is_some() {
                let report = json!({"startupMs":self.launch.elapsed().as_millis(),"waters":self.db.waters.len(),"spots":self.db.spots.len(),"dpi":ctx.pixels_per_point(),"version":env!("CARGO_PKG_VERSION")});
                let _ = crate::atomic_write(
                    &self.dir.join("startup.json"),
                    report.to_string().as_bytes(),
                );
            }
        }
        false
    }
}
impl App {
    pub fn new(
        dir: PathBuf,
        photos: Arc<Photos>,
        update: Arc<Update>,
        restart: Arc<AtomicBool>,
        launch: Instant,
    ) -> Result<Self> {
        let profile = Profile::new(&dir);
        let saved = profile.read();
        let read_error = saved.is_err();
        let mut user = data::prepare_user(saved.unwrap_or_default().unwrap_or_default());
        let migrated = !read_error && quests::reconcile(&mut user);
        let sync = Arc::new(SyncData::new(&dir)?);
        let assets = Arc::new(Assets::new(&dir)?);
        let images = Images::new(photos.clone(), assets.clone(), &dir);
        let page = Page::root(&user, 0);
        let mut model = Model {
            db: Db::default(),
            revision: 0,
            user,
            cafe: sync.cafe(),
            rigs: photos.snapshot(false)["rigs"].take(),
            assets,
            photos,
            sync,
            update,
            restart,
            dir,
            profile,
            loading: None,
            modified: None,
            pending: migrated.then(Instant::now),
            read_error,
            load_error: String::new(),
            clock: Arc::default(),
            tick: Instant::now(),
            last_check: Instant::now(),
            clock_check: Instant::now(),
            launch,
            started: false,
        };
        model.load();
        let mut recorder =
            capture::Recorder::new(model.dir.clone(), model.user["waterLogOnly"] != false);
        if !read_error && recorder.restore(&mut model.user) {
            model.pending = Some(Instant::now());
        }
        if !cfg!(test) {
            model.sync.start();
            model.assets.prefetch();
            model.update.start();
            model.clock();
        }
        Ok(Self {
            recorder,
            model,
            images,
            page,
            history: vec![],
            pages: Pages::default(),
            serial: 0,
            toast: None,
        })
    }
    fn notify(&mut self, msg: String) {
        self.toast = Some((msg, Instant::now()));
    }
    fn navigate(&mut self, action: Action) {
        let mut next = self.page.clone();
        match action {
            Action::None => return,
            Action::Toast(msg) => return self.notify(msg),
            Action::Back => {
                if let Some(p) = self.history.pop() {
                    if let Screen::Gallery(_, _, idx) = self.page.screen
                        && let Screen::Post(a, b, _) = p.screen
                    {
                        self.page = Page {
                            screen: Screen::Post(a, b, idx),
                            ..p
                        };
                    } else {
                        self.page = p;
                    }
                } else {
                    self.page.water.clear();
                    self.page.screen = Screen::Root;
                }
                self.page.save(&mut self.model.user);
                return;
            }
            Action::Water(slug) => {
                if next.water != slug {
                    self.pages.builds.reset();
                }
                // Ссылка «Все водоёмы» возвращает к сетке и её прокрутке.
                // Обычная кнопка «Назад» по-прежнему проходит каждый шаг.
                if slug.is_empty() && matches!(next.tab.as_str(), "spots" | "builds") {
                    while let Some(page) = self.history.pop_if(|p| p.tab == next.tab) {
                        if page.water.is_empty() && matches!(page.screen, Screen::Root) {
                            next.id = page.id;
                            break;
                        }
                    }
                    next.water.clear();
                    next.screen = Screen::Root;
                    next.save(&mut self.model.user);
                    self.page = next;
                    return;
                }
                next.water = slug;
                next.screen = Screen::Root;
            }
            Action::Fish(fish) => next.screen = Screen::Fish(fish, None),
            Action::Spot(si) => {
                self.pages.spots.filtered();
                next.screen = Screen::Spot(si);
            }
            Action::Post(si, pi, index) => {
                if next.tab == "quests" {
                    next.water = s(&self.model.db.spots[si]["waterbody"]).to_owned();
                    next.tab = "spots".into();
                }
                next.screen = Screen::Post(
                    si,
                    pi,
                    frame_index(&self.model.db.spots[si]["posts"][pi], index),
                )
            }
            Action::Frame(i) => {
                if let Screen::Post(si, pi, idx) = &mut self.page.screen {
                    *idx = frame_index(&self.model.db.spots[*si]["posts"][*pi], i);
                }
                return;
            }
            Action::Gallery(i) => {
                if let Screen::Post(si, pi, _) = self.page.screen {
                    self.pages.gallery = Default::default();
                    next.screen = Screen::Gallery(si, pi, i);
                }
            }
            Action::JournalPhoto(media, index) => {
                self.pages.gallery = Default::default();
                next.screen = Screen::JournalPhoto(media, index);
            }
            Action::Grounds(w, f) => next.screen = Screen::Grounds(w, f),
            Action::FilterSpot(w, f, si) => {
                next.tab = "spots".into();
                next.water = w;
                next.mode = "fish".into();
                next.screen = Screen::Fish(f, Some(si));
            }
            Action::Tab(t) => {
                if matches!(t, "journal" | "catch")
                    || matches!(self.page.tab.as_str(), "journal" | "catch")
                {
                    self.model.user["filters"]["q"] = json!("");
                }
                next.tab = t.into();
                next.screen = Screen::Root;
                next.water.clear();
                self.pages.builds.reset();
            }
            Action::Mode(mode) => {
                next.mode = mode.into();
                next.screen = Screen::Root;
            }
            Action::Filters => {
                self.pages.chrome.open_filters();
                return;
            }
            Action::ScanPass => {
                self.recorder.toggle_pass_scan();
                return;
            }
            Action::Refresh => {
                if self.model.sync.refresh() {
                    self.notify("Проверяю обновления базы…".into());
                } else if crate::offline() {
                    self.notify("Приложение запущено без сети".into());
                }
                return;
            }
            Action::CheckUpdate => {
                self.model.update.start();
                return;
            }
            Action::Restart => {
                if self.model.update.ready() {
                    self.model.restart.store(true, Ordering::Release);
                }
                return;
            }
            Action::Export | Action::Import => {
                return self.transfer(matches!(action, Action::Import));
            }
        }
        self.serial += 1;
        next.id = self.serial;
        next.save(&mut self.model.user);
        self.history.push(std::mem::replace(&mut self.page, next));
        if self.history.len() > 80 {
            self.history.remove(0);
        }
    }
}
impl App {
    fn transfer(&mut self, import: bool) {
        let dialog = rfd::FileDialog::new().add_filter("Данные FishPoint", &["json"]);
        let result = (|| -> Result<Option<String>> {
            if import {
                let Some(path) = dialog.pick_file() else {
                    return Ok(None);
                };
                let inc = crate::journal_photos::import(&self.model.dir, &path)?;
                anyhow::ensure!(
                    inc["journal"].is_array() || inc["notes"].is_object() || inc["favs"].is_array(),
                    "Файл не содержит данных FishPoint"
                );
                let mut merged = self.model.user.clone();
                let fav = merged["favs"].as_array_mut().unwrap();
                for id in arr(&inc["favs"]) {
                    if id.is_string() && !fav.contains(id) {
                        fav.push(id.clone())
                    }
                }
                for (id, n) in inc["notes"].as_object().into_iter().flatten() {
                    if !s(&n["t"]).is_empty()
                        && (merged["notes"][id].is_null()
                            || n["ts"].as_i64() > merged["notes"][id]["ts"].as_i64())
                    {
                        merged["notes"][id] = n.clone();
                    }
                }
                for (wb, c) in inc["me"].as_object().into_iter().flatten() {
                    if merged["me"][wb].is_null()
                        && s(c).split_once(':').is_some_and(|(x, y)| {
                            [x, y]
                                .iter()
                                .all(|n| n.len() <= 3 && n.parse::<u16>().is_ok())
                        })
                    {
                        merged["me"][wb] = c.clone();
                    }
                }
                let n = journal::merge(&mut merged["journal"], &inc["journal"]);
                quests::merge(&mut merged, &inc);
                let old = std::mem::replace(&mut self.model.user, merged);
                if let Err(e) = self.model.save() {
                    self.model.user = old;
                    return Err(e);
                }
                self.model.revision += 1;
                self.pages.journal = Default::default();
                Ok(Some(format!("Данные объединены. Новых рыбалок — {n}")))
            } else {
                let Some(file) = dialog
                    .set_file_name(format!("fishpoint-data-{}.json", crate::profile::today()))
                    .save_file()
                else {
                    return Ok(None);
                };
                crate::journal_photos::export(&self.model.dir, &file, &self.model.user)?;
                let photos = arr(&self.model.user["journal"])
                    .iter()
                    .any(|r| r["photo"].is_string() || !arr(&r["photos"]).is_empty());
                Ok(Some(if photos {
                    "Для переноса скопируйте JSON и папку .photos рядом с ним".into()
                } else {
                    "Данные сохранены".into()
                }))
            }
        })();
        match result {
            Ok(Some(msg)) => self.notify(msg),
            Err(e) => self.notify(format!("Ошибка файла. {e}")),
            _ => {}
        }
    }
    fn back(&mut self) {
        if self.pages.chrome.back() {
            return;
        }
        let handled = match self.page.screen {
            Screen::Gallery(..) | Screen::JournalPhoto(..) => self.pages.gallery.back(),
            Screen::Root if self.page.tab == "journal" => self.pages.journal.back(),
            Screen::Root if self.page.tab == "quests" => self.pages.quests.back(),
            Screen::Root if self.page.tab == "builds" => self.pages.builds.back(),
            Screen::Post(..) => self.pages.builds.close_calc(),
            _ => false,
        };
        if !handled {
            if let Screen::Fish(_, only @ Some(_)) = &mut self.page.screen {
                *only = None;
                return;
            }
            self.navigate(Action::Back);
        }
    }

    fn draw(&mut self, ctx: &Context) {
        ctx.request_repaint_after(Duration::from_secs(1));
        if self.recorder.poll(&mut self.model.user, ctx) {
            self.model.revision += 1;
            self.model.pending = Some(Instant::now());
            if !self.recorder.last.is_empty() {
                let message = std::mem::take(&mut self.recorder.last);
                self.notify(message);
            }
        }
        self.images.begin(ctx);
        let before = self.model.user["filters"].clone();
        if self
            .model
            .background(ctx, matches!(self.page.screen, Screen::Root))
        {
            // Индексы старой базы не должны открывать карточки новой.
            self.history.retain(|p| matches!(p.screen, Screen::Root));
            self.pages.spots = Default::default();
            self.pages.builds.reset();
            self.pages.map = Default::default();
        }
        let back = ctx.input(|i| {
            i.pointer.button_pressed(PointerButton::Extra1)
                || i.modifiers.alt && i.key_pressed(Key::ArrowLeft)
                || i.key_pressed(Key::Escape)
        });
        if back && !egui::Popup::is_any_open(ctx) {
            self.back();
        }
        let m = &mut self.model;
        let now = Utc::now().timestamp_millis() + m.clock.load(Ordering::Relaxed);
        let full = matches!(
            self.page.screen,
            Screen::Gallery(..) | Screen::JournalPhoto(..)
        );
        let compact = ctx.screen_rect().width() < 920.;
        let theme = self
            .pages
            .chrome
            .preview()
            .unwrap_or(&m.user["theme"])
            .clone();
        let palette = appearance::palette(s(&theme["panels"]));
        palette.apply(ctx);
        let mut v = View {
            theme: &theme,
            db: &m.db,
            water: &self.page.water,
            user: &mut m.user,
            now,
            images: &mut self.images,
            rigs: &m.rigs,
            cafe: &m.cafe,
            revision: m.revision,
            page: self.page.id,
            dirty: false,
            action: Action::None,
        };
        let pages = &mut self.pages;
        let orders = if full {
            cafe::Orders::default()
        } else {
            let available = !self.history.is_empty() || !self.page.water.is_empty();
            pages
                .chrome
                .top(ctx, &mut v, &self.page, available, &m.update.status())
        };
        let margin = if full {
            0
        } else if compact {
            12
        } else {
            22
        };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(palette.bg)).show(ctx,|ui|{
            if !full {
                let waters = matches!(self.page.screen, Screen::Root) && self.page.water.is_empty() && matches!(self.page.tab.as_str(),"spots"|"builds");
                appearance::landscape(ui,&mut v,s(&theme["scene"]),waters);
            }
            egui::Frame::new().inner_margin(egui::Margin::symmetric(margin,margin.min(12))).show(ui,|ui|{
            if m.read_error{ui.colored_label(GOLD,"Не удалось прочитать user.json. Чтобы сохранить исходные данные, запись отключена.");}
            if v.db.waters.is_empty() && !matches!(self.page.tab.as_str(),"journal"|"cafe"|"quests"|"catch"){
                ui.vertical_centered(|ui|{
                    ui.add_space(ui.available_height()*0.32);
                    ui.heading("FishPoint");
                    if m.loading.is_some()||m.sync.status()["running"]==true{
                        ui.spinner();ui.label("Загружаем базу водоёмов…");
                    }else{
                        ui.label(if m.load_error.is_empty(){"Нет базы. Для первого запуска подключитесь к интернету."}else{&m.load_error});
                        if ui.button("Обновить базу").clicked(){v.action=Action::Refresh;}
                    }
                });
                return
            }
            ui.push_id(self.page.id, |ui|{
                match &mut self.page.screen{
                    Screen::Root=>match self.page.tab.as_str(){
                        "journal"=>pages.journal.show(ui,&mut v, &m.dir),
                        "catch"=>self.recorder.show(ui,&mut v),
                        "quests"=>pages.quests.show(ui,&mut v,&self.recorder.recovery,&self.recorder.scan),
                        "cafe"=>cafe::show(ui,&mut v,orders),
                        "builds" if !v.water.is_empty()=>pages.builds.show(ui,&mut v),
                        _ if v.water.is_empty()=>pages.spots.waters(ui,&mut v,&mut pages.builds,self.page.tab=="builds"),
                        _=>pages.spots.show(ui,&mut v,&mut pages.map,&self.page.mode),
                    },
                    Screen::Fish(fish,si)=>pages.spots.fish(ui,&mut v,fish,*si),
                    Screen::Spot(si)=>pages.spots.spot(ui,&mut v,*si),
                    Screen::Grounds(w,fish)=>spots::grounds(ui,&mut v,w,fish),
                    Screen::Post(si,pi,index)=>post::post(ui,&mut v,*si,*pi,index,&mut pages.builds),
                    Screen::Gallery(si,pi,index)=>{
                        let media=post::media(&v.db.spots[*si]["posts"][*pi]);
                        if !media.is_empty(){pages.gallery.show(ui,&mut v,&media,index)}
                    }
                    Screen::JournalPhoto(media,index)=>pages.gallery.show(ui, &mut v, media, index),
                }
            });
        });
        });
        pages
            .chrome
            .dialog(ctx, &mut v, &m.update, &m.sync, &m.assets);
        let dirty = v.dirty;
        let action = v.action;
        if !matches!(action, Action::None) {
            ctx.request_repaint();
        }
        if matches!(action, Action::Back) && !full {
            self.back()
        } else {
            self.navigate(action);
        }
        if dirty || before != self.model.user["filters"] {
            if dirty && self.page.tab == "catch" {
                self.model.revision += 1;
            }
            self.model.pending = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(330));
        }
        if self
            .model
            .pending
            .is_some_and(|t| t.elapsed().as_millis() >= 300)
            && let Err(e) = self.model.save()
        {
            self.model.pending = Some(Instant::now() + Duration::from_secs(3));
            self.notify(format!("Не удалось сохранить данные. {e}"));
        }
        if self.model.restart.load(Ordering::Acquire) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if let Some((msg, time)) = &self.toast
            && time.elapsed().as_secs() < 4
        {
            egui::Area::new("notice".into())
                .anchor(egui::Align2::CENTER_BOTTOM, vec2(0., -24.))
                .order(egui::Order::Tooltip)
                .show(ctx, |ui| {
                    card(ui).fill(palette.raised).show(ui, |ui| {
                        ui.label(msg);
                    });
                });
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.recorder.finish(&mut self.model.user) || self.model.pending.is_some() {
            let _ = self.model.save();
        }
    }
}
fn frame_index(p: &Value, original: usize) -> usize {
    post::media(p)
        .iter()
        .position(|k| k == s(&p["media"][original]))
        .unwrap_or(0)
}
