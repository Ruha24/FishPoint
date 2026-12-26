//! Автоматический журнал. Игровые события читает встроенный модуль Windows.
//! Изменять профиль и новогодние счётчики может только основной поток FishPoint.
use super::*;
mod line;
pub(super) use line::grams as line_grams;
mod poles;
mod visits;
use anyhow::ensure;
use poles::PoleLines;
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::OnceLock,
};

const READER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/FishPoint-Catch.exe"));
const CHECK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/FishPoint-Check.exe"));

#[derive(Clone)]
pub(super) struct Row(pub csv::StringRecord);
impl Row {
    pub fn field(&self, n: usize) -> &str {
        self.0.get(n).unwrap_or("")
    }
    pub fn id(&self) -> String {
        format!("{}#{}", self.field(1), self.field(0))
    }
    pub fn weight(&self) -> Option<usize> {
        if self.field(4) != "Распознано"
            || self.field(2).trim().is_empty()
            || self.field(0).parse::<u32>().is_err()
            || chrono::NaiveDateTime::parse_from_str(self.field(1), "%Y-%m-%d %H:%M:%S%.f").is_err()
        {
            return None;
        }
        self.field(3)
            .parse()
            .ok()
            .filter(|n| (1..=5_000_000).contains(n))
    }
}

#[derive(Default)]
struct Session {
    file: String,
    header: csv::StringRecord,
    rows: Vec<Row>,
}
impl Session {
    fn read(path: &Path) -> Result<Self> {
        let mut reader = csv::ReaderBuilder::new().delimiter(b';').from_path(path)?;
        let header = reader.headers()?.clone();
        ensure!(
            header.get(2) == Some("Улов") && header.get(4) == Some("Статус"),
            "Неизвестный формат CSV"
        );
        let rows = reader
            .records()
            .map(|r| r.map(Row))
            .collect::<std::result::Result<_, _>>()?;
        Ok(Self {
            file: path.file_name().unwrap().to_string_lossy().into_owned(),
            header,
            rows,
        })
    }
}

struct Module {
    process: Child,
    _temp: tempfile::TempDir,
}
impl Module {
    fn launch(dir: &Path, diagnostic: bool, log_only: bool) -> Result<Self> {
        let temp = tempfile::Builder::new().prefix("FishPoint-").tempdir()?;
        let (name, bytes) = if diagnostic {
            ("FishPoint-Check.exe", CHECK)
        } else {
            ("FishPoint-Catch.exe", READER)
        };
        let exe = temp.path().join(name);
        fs::write(&exe, bytes)?;
        let process = Command::new(exe)
            .arg("--embedded")
            .env("FISHPOINT_WATER_LOG_ONLY", if log_only { "1" } else { "0" })
            .env("FISHPOINT_SESSIONS", dir.join("Catch"))
            .env("FISHPOINT_REPORTS", dir.join("Reports"))
            .stdin(Stdio::piped())
            .stdout(if diagnostic {
                Stdio::null()
            } else {
                Stdio::piped()
            })
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            process,
            _temp: temp,
        })
    }
    fn finished(&mut self) -> bool {
        self.process.try_wait().ok().flatten().is_some()
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        drop(self.process.stdin.take());
        let start = Instant::now();
        while !self.finished() {
            if start.elapsed() > Duration::from_secs(4) {
                let _ = self.process.kill();
                let _ = self.process.wait();
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[derive(Default)]
pub(super) struct PassScan {
    pub running: bool,
    pub message: String,
}

#[derive(Default)]
pub(super) struct Recorder {
    pub(super) scan: PassScan,
    dir: PathBuf,
    poles: PoleLines,
    module: Option<Module>,
    check: Option<Module>,
    inbox: Option<mpsc::Receiver<Vec<String>>>,
    repaint: Arc<OnceLock<Context>>,
    status: Vec<String>,
    error: String,
    live: Session,
    archive: Option<Session>,
    files: Vec<String>,
    water: String,
    manual_water: bool,
    log_only: bool,
    forget_water: String,
    community: community::Community,
    pub(super) last: String,
    last_pass: String,
    pub(super) recovery: quests::Recovery,
    restored: usize,
}
impl App {
    pub(crate) fn read_pass_card(&mut self, path: &str) {
        self.recorder.command(&format!("pass-card\t{path}"));
    }
}

impl Recorder {
    pub fn new(dir: PathBuf, log_only: bool) -> Self {
        let mut this = Self {
            community: community::Community::new(&dir),
            poles: PoleLines::new(&dir),
            dir,
            log_only,
            ..Default::default()
        };
        if !cfg!(test) {
            this.sessions();
            this.start();
        }
        this
    }
    fn start(&mut self) {
        if self.module.is_some() {
            return;
        }
        self.error.clear();
        match Module::launch(&self.dir, false, self.log_only) {
            Err(e) => self.error = format!("Не удалось начать запись. {e}"),
            Ok(mut module) => {
                let stdout = module.process.stdout.take().unwrap();
                let (tx, rx) = mpsc::channel();
                let repaint = self.repaint.clone();
                thread::spawn(move || {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        let fields: Vec<_> = line.split('\t').map(str::to_owned).collect();
                        if fields.len() != 26
                            && !matches!(
                                fields[0].as_str(),
                                "pass" | "season" | "history" | "visits" | "keepnet" | "scan"
                            )
                        {
                            continue;
                        }
                        if tx.send(fields).is_err() {
                            break;
                        }
                        if let Some(ctx) = repaint.get() {
                            ctx.request_repaint();
                        }
                    }
                });
                self.module = Some(module);
                self.inbox = Some(rx);
                self.status.clear();
                self.live = Session::default();
                self.recovery = Default::default();
                self.archive = None;
                self.set_water_mode();
            }
        }
    }
    fn field(&self, n: usize) -> &str {
        self.status.get(n).map(String::as_str).unwrap_or("")
    }
    fn lesson_ticket(&self) -> &str {
        if self.manual_water || self.archive.is_some() || self.field(0) != "running" {
            return "";
        }
        self.field(12)
    }

    fn memory_ui(&mut self, ui: &mut Ui, v: &View) {
        if !self.field(14).is_empty() {
            ui.label(self.field(14));
        }
        let slugs = self
            .field(13)
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if slugs.is_empty() {
            return;
        }
        ui.collapsing(
            format!("Запомненные водоёмы · {}", slugs.len()),
            |ui| {
                for slug in slugs {
                    ui.horizontal_wrapped(|ui| {
                        let name = v.db.name(&slug);
                        ui.label(if name.is_empty() { &slug } else { name });
                        if self.forget_water == slug {
                            if ui.button("Удалить примеры").clicked() {
                                self.command(&format!("forget:{slug}"));
                                self.forget_water.clear();
                            }
                            if ui.button("Отмена").clicked() {
                                self.forget_water.clear();
                            }
                        } else if ui.button("Забыть").clicked() {
                            self.forget_water = slug;
                        }
                    });
                }
            },
        );
    }
    fn set_water_mode(&mut self) {
        if self.manual_water {
            self.command(&format!("water:{}", self.water));
        } else {
            self.water.clear();
            self.command("water:auto");
        }
    }
    pub(super) fn toggle_pass_scan(&mut self) {
        if self.module.is_none() && !cfg!(test) {
            self.start();
        }
        let start = !self.scan.running;
        let command = if start {
            quests::scan_command()
        } else {
            "cancel-scan".into()
        };
        if let Some(pipe) = self.module.as_mut().and_then(|m| m.process.stdin.as_mut())
            && writeln!(pipe, "{command}").is_ok()
        {
            self.scan.running = start;
            self.scan.message = if start {
                "Перейди в РР4 и открой новогодние задания. Не двигай мышь. Esc — остановить."
            } else {
                "Остановка сканирования…"
            }
            .into();
        } else {
            self.scan.running = false;
            self.scan.message = "Модуль чтения недоступен. Проверь вкладку «Улов».".into();
        }
    }

    fn command(&mut self, cmd: &str) {
        if let Some(pipe) = self.module.as_mut().and_then(|m| m.process.stdin.as_mut())
            && writeln!(pipe, "{cmd}").is_err()
        {
            self.error = "Модуль записи не отвечает".into();
        }
    }
    fn sessions(&mut self) {
        self.files = fs::read_dir(self.dir.join("Catch"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|f| f.starts_with("FishPoint-Catch_") && f.ends_with(".csv"))
            .collect();
        self.files.sort_unstable_by(|a, b| b.cmp(a));
    }
    // Уточняем только уже принятые поимки с пустым водоёмом. CSV остаётся
    // исходным, ручное назначение и сведения о переездах имеют приоритет.
    fn infer_lake(user: &mut Value, row: &Row) -> Vec<String> {
        let id = row.id();
        if row.weight().is_none()
            || !row.field(27).is_empty()
            || !s(&user["newYear2027"]["caught"][&id]["water"]).is_empty()
            || !quests::losinoe_fish(row.field(2))
        {
            return vec![];
        }
        let added = quests::credit_catch(user, row, "losinoe");
        user["newYear2027"]["caught"][&id]["bySpecies"] = json!(true);
        added
    }

    pub(super) fn restore(&mut self, user: &mut Value) -> bool {
        let before = user["newYear2027"].clone();
        self.restored = 0;
        // Сначала старые сеансы. Отметка о поимке сохраняется даже при
        // пустом списке заданий, поэтому ручное снятие вида не отменяется.
        for file in self.files.iter().rev() {
            let Ok(session) = Session::read(&self.dir.join("Catch").join(file)) else {
                continue;
            };
            for row in &session.rows {
                if row.weight().is_none() {
                    continue;
                }
                let water = if session.header.get(27) == Some("Код водоёма") {
                    row.field(27)
                } else {
                    ""
                };
                let receipt = &user["newYear2027"]["caught"][row.id()];
                let new = !receipt.is_object();
                if new || receipt["water"] == "" && water.is_empty() {
                    let inferred = water.is_empty() && quests::losinoe_fish(row.field(2));
                    if inferred {
                        Self::infer_lake(user, row);
                    } else {
                        quests::credit_catch(user, row, water);
                    }
                    self.restored += usize::from(new);
                }
                self.poles.record(user, row, water);
            }
        }
        user["newYear2027"] != before
    }
    fn sync_rows(&mut self, user: &mut Value) -> bool {
        let name = self.field(2);
        if name.is_empty()
            || !name.starts_with("FishPoint-Catch_")
            || !name.ends_with(".csv")
            || Path::new(name).components().count() != 1
        {
            return false;
        }
        let count = self.field(8).parse::<usize>().unwrap_or_default();
        if name == self.live.file && self.live.rows.len() >= count {
            return false;
        }
        let path = self.dir.join("Catch").join(name);
        let Ok(next) = Session::read(&path) else {
            self.error = "Не удалось прочитать текущий CSV. Повторяю попытку…".into();
            return false;
        };
        self.error.clear();
        let offset = if next.file == self.live.file {
            self.live.rows.len()
        } else {
            self.sessions();
            0
        };
        self.live = next;
        let mut dirty = false;
        for row in self.live.rows.iter().skip(offset) {
            if row.weight().is_none() {
                continue;
            }
            // The UI can be minimized through several moves. Credit the location
            // at each individual signal, never the latest one on the screen.
            let water = if self.live.header.get(27) == Some("Код водоёма") {
                row.field(27)
            } else {
                &self.water
            };
            let mut labels =
                if water.is_empty() && !self.manual_water && quests::losinoe_fish(row.field(2)) {
                    Self::infer_lake(user, row)
                } else {
                    quests::credit_catch(user, row, water)
                };
            if let Some(label) = self.poles.record(user, row, water) {
                labels.push(label);
            }
            if !labels.is_empty() {
                self.last = format!(
                    "{} · {} г — {}",
                    row.field(2),
                    row.field(3),
                    labels.join(", ")
                );
            }
            dirty = true;
        }
        dirty
    }
    fn receive(&mut self, user: &mut Value) -> bool {
        let mut dirty = false;
        if let Some(inbox) = &self.inbox {
            for fields in inbox.try_iter() {
                if fields.first().is_some_and(|s| s == "visits") {
                    if let Some(message) =
                        visits::recover(&self.dir, &self.files, user, &fields[1..])
                    {
                        self.last = message;
                        dirty = true;
                    }
                    continue;
                }
                if fields.first().is_some_and(|s| s == "scan") {
                    if let [_, state, note] = fields.as_slice() {
                        self.scan.running = state == "running";
                        self.scan.message.clone_from(note);
                    }
                    continue;
                }
                if self.recovery.receive(&fields) {
                    continue;
                }
                if matches!(fields.first().map(String::as_str), Some("pass" | "season")) {
                    if let Some(note) = quests::read_card(user, &fields) {
                        self.last_pass.clone_from(&note);
                        self.last = note;
                        dirty = true;
                    }
                    continue;
                }
                if !self.manual_water && fields[10] == "auto" {
                    self.water.clone_from(&fields[9]);
                }
                self.status = fields
            }
        }
        dirty
    }
    pub fn poll(&mut self, user: &mut Value, ctx: &Context) -> bool {
        if self.community.poll(&self.dir, ctx) {
            self.command("refresh-shared");
        }
        self.repaint.get_or_init(|| ctx.clone());
        let dirty = self.receive(user);
        if self.module.as_mut().is_some_and(Module::finished) {
            self.module = None;
            self.scan = PassScan::default();
            self.error = "Запись прервана. Проверьте русский компонент OCR в Windows.".into();
        }
        if self.check.as_mut().is_some_and(Module::finished) {
            self.check = None
        }
        self.sync_rows(user) || dirty
    }
    pub fn finish(&mut self, user: &mut Value) -> bool {
        self.module = None;
        let received = self.receive(user);
        self.inbox = None;
        let dirty = self.sync_rows(user) || received;
        self.status.clear();
        self.scan = PassScan::default();
        dirty
    }

    fn select_file(&mut self, ui: &mut Ui) {
        let current = self.archive.as_ref().unwrap_or(&self.live).file.clone();
        let mut selected = current.clone();
        let title = |name: &str| {
            let date = name
                .trim_start_matches("FishPoint-Catch_")
                .trim_end_matches(".csv");
            let stamp = chrono::NaiveDateTime::parse_from_str(
                date.get(..19).unwrap_or(""),
                "%Y-%m-%d_%H-%M-%S",
            )
            .map(|v| v.format("%d.%m.%Y  %H:%M:%S").to_string())
            .unwrap_or_default();
            if name == self.live.file && self.module.is_some() {
                format!("Текущий   {stamp}")
            } else {
                format!("{stamp}{}", date.get(19..).unwrap_or_default())
            }
        };
        egui::ComboBox::from_id_salt("catch-session")
            .width(242.)
            .selected_text(if current.is_empty() {
                "Выбрать сеанс".into()
            } else {
                title(&current)
            })
            .show_ui(ui, |ui| {
                for name in &self.files {
                    ui.selectable_value(&mut selected, name.clone(), title(name));
                }
            });
        if selected != current {
            if selected == self.live.file {
                self.archive = None
            } else {
                match Session::read(&self.dir.join("Catch").join(&selected)) {
                    Ok(session) => self.archive = Some(session),
                    Err(e) => self.error = format!("Не удалось открыть журнал. {e}"),
                }
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, v: &mut View) {
        let c = colors(ui);
        let running = self.module.is_some();
        let paused = self.field(0) == "paused";
        let mut form = false;
        egui::ScrollArea::vertical().id_salt(("catch",v.page)).show(ui,|ui|{
            card(ui).show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui|{
                    ui.heading("Запись улова");
                    let state=if !running {"Остановлена"} else if self.status.is_empty() {"Запуск…"} else {self.field(1)};
                    ui.colored_label(if paused || !running || self.field(0)=="error" || state.contains("не найден") {GOLD} else {c.accent},state);
                    if running {
                        if ui.button(if paused {"Продолжить"} else {"Пауза"}).clicked(){self.command(if paused {"resume"} else {"pause"})}
                        if ui.button("Настройки записи").on_hover_text("Выбор Player.log, области экрана и ручной ввод снасти").clicked(){self.command("settings")}
                        if ui.button("Завершить").clicked(){v.dirty|=self.finish(v.user);}
                    } else if ui.button("Начать запись").clicked(){self.start()}
                    if ui.button("Папка CSV").clicked(){
                        let dir=self.dir.join("Catch");
                        if fs::create_dir_all(&dir).is_err() || Command::new("explorer.exe").arg(dir).spawn().is_err(){
                            self.error="Не удалось открыть папку CSV".into();
                        }
                    }
                });
                if !self.error.is_empty(){ui.colored_label(GOLD,&self.error);}
                if self.restored>0 {
                    ui.colored_label(c.accent,format!("Восстановлено поимок из CSV · {}",self.restored));
                }
                if self.recovery.earlier>0 {
                    ui.label(format!("Сигналов в Player.log до подключения · {}   Из них на мах · {}",
                        self.recovery.earlier,self.recovery.poles));
                    ui.label("Часть уловов уже может быть учтена. Для сверки открой задание в пассе РР4 на 3–4 секунды.");
                }
                ui.horizontal_wrapped(|ui|{
                    ui.strong("Водоём для заданий");
                    let mut auto=!self.manual_water;
                    if ui.checkbox(&mut auto,"Авто").on_hover_text("Сначала проверить признаки последней загрузки в Player.log").changed() {
                        self.manual_water = !auto;
                        self.set_water_mode();
                    }
                    let ticket=self.lesson_ticket().to_owned();
                    let mut selected=None;
                    egui::ComboBox::from_id_salt(("capture-water",&ticket)).width(190.)
                        .selected_text(if self.water.is_empty() {"Не указан"} else {v.db.name(&self.water)})
                        .show_ui(ui,|ui|{
                            if ui.selectable_label(self.water.is_empty(),"Не указан").clicked() {
                                selected=Some(String::new());
                            }
                            for w in &v.db.waters {
                                let slug=s(&w["slug"]);
                                if ui.selectable_label(self.water==slug,s(&w["name"])).clicked() {
                                    selected=Some(slug.to_owned());
                                }
                            }
                        });
                    if let Some(slug)=selected {
                        if !ticket.is_empty() && !slug.is_empty() {
                            self.command(&format!("learn:{ticket}:{slug}"));
                        } else {
                            self.water=slug;
                            self.manual_water=true;
                            self.set_water_mode();
                        }
                    }
                    if !self.manual_water {
                        if ui.checkbox(&mut self.log_only,"Только Player.log")
                            .on_hover_text("Не искать водоём на экране. Распознавание рыбы и снасти работает отдельно.").changed() {
                            v.user["waterLogOnly"]=json!(self.log_only);
                            v.dirty=true;
                            self.command(if self.log_only {"log-only"} else {"log-and-screen"});
                        }
                        if running && !self.water.is_empty() && self.field(10)=="auto" {
                            ui.colored_label(c.accent,self.field(11)).on_hover_text("При ошибке выберите правильный водоём в списке.");
                        }
                    }
                    if ui.button("Новогодние задания").clicked() {v.action=Action::Tab("quests")}
                    if !self.water.is_empty() {
                        let count=self.live.rows.iter().filter(|r|r.weight().is_some() &&
                            s(&v.user["newYear2027"]["caught"][r.id()]["water"]).is_empty()).count();
                        if count>0 && ui.button(format!("Применить к {count} без водоёма"))
                            .on_hover_text("Указать выбранный водоём всем распознанным поимкам текущего сеанса без места ловли").clicked(){
                            for row in &self.live.rows {quests::credit_catch(v.user,row,&self.water);}
                            v.dirty=true;
                            v.action=Action::Toast(format!("Проверено поимок за сеанс — {count}"));
                        }
                    }
                });
                if self.manual_water {
                    ui.colored_label(GOLD,"Место закреплено вручную. Включите «Авто» для обучения и определения при переезде.");
                } else if running && !paused {
                    if self.archive.is_some() {
                        ui.colored_label(c.muted,"В архиве обучение отключено. Вернитесь в текущий сеанс, чтобы запомнить водоём.");
                    } else if !self.lesson_ticket().is_empty() {
                        ui.colored_label(c.muted,"Обучение доступно. Выберите текущий водоём в списке, и FishPoint запомнит его по журналу.");
                    } else {
                        ui.colored_label(GOLD,"Жду загрузку водоёма в Player.log. Пока выбор вручную не обучает FishPoint.");
                    }
                }
                if running { self.memory_ui(ui,v); }
                self.community.show(ui,&self.dir);
                if self.water.is_empty() {
                    ui.colored_label(c.muted,"Водоём не определён. Для зачёта по месту выберите водоём или откройте карточку задания в РР4.");
                }
                if running && !paused && !self.status.is_empty() {
                    ui.horizontal_wrapped(|ui|{
                        let mut auto=self.field(6)=="1";
                        if ui.checkbox(&mut auto,"Авточтение снасти и пасса")
                            .on_hover_text("Читает очки и видимые задания открытого пасса РР4. Прокручивай список с паузами по 3–4 секунды. Из садка берёт подсказки для «Экстра» №32.").changed(){self.command(if auto{"auto-on"}else{"auto-off"})}
                        if !self.field(3).is_empty() {ui.strong(self.field(3));}
                        if !self.field(4).is_empty() {
                            ui.colored_label(c.accent,self.field(4));
                            ui.colored_label(c.muted,format!("{}   {}",self.field(5),self.field(7)));
                        }
                    });
                    if !self.field(15).is_empty() {
                        ui.horizontal_wrapped(|ui|{
                            ui.colored_label(c.water,line::label(self.field(15)));
                            let source=if self.field(17).is_empty(){"Окно снасти"}else{"Вручную"};
                            ui.colored_label(c.muted,format!("{} · {}",source,self.field(16)));
                        });
                    } else if self.field(6)=="1" && !self.field(3).is_empty() {
                        ui.colored_label(c.muted,"Леска не определена. Откройте оснастку удочки в руках на 3–5 секунд.");
                    }
                    if (18..25).any(|i| !self.field(i).is_empty()) {
                        ui.collapsing("Снасть в руках", |ui| {
                            ui.colored_label(c.muted,format!("Последнее чтение оснастки · {}",self.field(25)));
                            for (i,name) in ["Удилище","Оснастка","Катушка","Поводок","Лидкор","Крючок","Дип"].iter().enumerate() {
                                let value=self.field(18+i);
                                if !value.is_empty() {ui.label(format!("{name} · {value}"));}
                            }
                        });
                    }
                }
                if self.field(1).contains("не найден"){
                    ui.label("Запустите РР4 или выберите Player.log в настройках записи.");
                }
                ui.colored_label(c.muted,"Оставляйте карточку улова или открытое задание MMXXVII в РР4 на переднем плане на 3–4 секунды. Снимки не сохраняются.");
                if !self.last_pass.is_empty(){ui.colored_label(c.accent,&self.last_pass);}
            });
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui|{
                self.select_file(ui);
                let session=self.archive.as_ref().unwrap_or(&self.live);
                let weights=session.rows.iter().filter_map(Row::weight).collect::<Vec<_>>();
                ui.strong(format!("Распознано   {} из {}",weights.len(),session.rows.len()));
                ui.label(format!("Общий вес   {} г",weights.iter().sum::<usize>()));
                if let Some(max)=weights.iter().max(){ui.label(format!("Крупнейшая   {max} г"));}
            });
            let session=self.archive.as_ref().unwrap_or(&self.live);
            let query=norm(s(&v.user["filters"]["q"]).trim());
            let mut shown=0;
            for row in session.rows.iter().rev(){
                if !query.is_empty() && !row.0.iter().any(|text|norm(text).contains(&query)){continue}
                shown+=1;
                let info=&v.user["newYear2027"]["caught"][row.id()];
                let by_species=info["bySpecies"]==true;
                let by_log=info["byLog"]==true;
                let water=s(&info["water"]).to_owned();
                let labels=arr(&info["labels"]).iter().map(s).collect::<Vec<_>>().join(", ");
                let assigned=!water.is_empty();
                let trusted=row.weight().is_some();
                let when=row.field(1).get(11..19).unwrap_or("");
                let mass=if row.field(3).is_empty(){String::new()}else{format!("{} г",row.field(3))};
                card(ui).show(ui,|ui|{
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui|{
                        ui.colored_label(c.muted,when);
                        ui.label(RichText::new(row.field(2)).font(bold(ui,18.)));
                        ui.colored_label(if trusted {c.accent}else{GOLD},&mass);
                        if !trusted {ui.colored_label(GOLD,row.field(4));}
                        for item in [v.db.name(&water),row.field(5),row.field(7)] {
                            if !item.is_empty(){ui.label(item);}
                        }
                        if by_species {ui.colored_label(c.muted,"Водоём по виду рыбы");}
                        if by_log {ui.colored_label(c.muted,"Водоём восстановлен по Player.log");}
                        if !row.field(13).is_empty(){ui.colored_label(c.water,line::label(row.field(13)));}
                        if !labels.is_empty(){ui.colored_label(c.accent,&labels);}
                    });
                    ui.push_id(row.id(),|ui|{
                        ui.collapsing("Подробности поимки",|ui|{
                            for (label,value) in session.header.iter().zip(row.0.iter()).filter(|(_,v)| !v.is_empty()){
                                ui.horizontal_wrapped(|ui|{ui.colored_label(c.muted,label);ui.label(value);});
                            }
                            if trusted && !assigned && !self.water.is_empty() &&
                                ui.button(format!("Учесть на водоёме «{}»",v.db.name(&self.water))).clicked(){
                                let added=quests::credit_catch(v.user,row,&self.water);
                                v.dirty=true;
                                v.action=Action::Toast(if added.is_empty(){"Новых совпадений нет".into()}else{added.join(", ")});
                            }
                        });
                    });
                });
            }
            if shown==0 {
                ui.add_space(14.);
                ui.colored_label(c.muted,if session.rows.is_empty(){"В этом сеансе пока нет поимок."}else{"По запросу ничего не найдено."});
                ui.add_space(14.);
            }
            ui.separator();
            if ui.add_enabled(self.check.is_none(),egui::Button::new("Диагностика журнала")).clicked(){form=true;}
            ui.colored_label(c.muted,"Зачёт ведётся в FishPoint. Если данных о снасти или трофее недостаточно, отметьте выполнение вручную.");
        });
        if form {
            match Module::launch(&self.dir, true, false) {
                Ok(m) => self.check = Some(m),
                Err(e) => self.error = e.to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_repairs_rare_tench_without_overwriting_other_progress() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Catch");
        fs::create_dir(&dir).unwrap();
        let file = dir.join("FishPoint-Catch_2026-12-23_17-46-50.csv");
        let csv = "Номер;Местное время сигнала;Улов;Вес (г);Статус;Удилище по логу;Код удилища\n32;2026-12-23 18:31:37.390;Линь золотистый;431;Распознано;Фидер FD370 №2;feeder_10126_FD370\n";
        fs::write(&file, csv).unwrap();
        let mut rec = Recorder::new(tmp.path().into(), true);
        rec.sessions();
        let id = "2026-12-23 18:31:37.390#32";
        let mut user = json!({"newYear2027":{
            "extra":[3,6,32],"caught":{(id):{"water":"","labels":["Экстра №30"]}},
            "progress":{"extra":{"11":["Угорь","Ёрш-носарь"],"30":["Угорь","Ёрш-носарь","Линь золотистый"],"27":175}}
        }});
        assert!(rec.restore(&mut user));
        let event = &user["newYear2027"];
        assert_eq!(event["extra"], json!([3, 6, 11, 32]));
        assert_eq!(
            event["progress"]["extra"]["11"],
            json!(["Угорь", "Ёрш-носарь", "Линь золотистый"])
        );
        assert_eq!(
            event["progress"]["extra"]["30"],
            event["progress"]["extra"]["11"]
        );
        assert_eq!(event["progress"]["extra"]["27"], 175);
        assert_eq!(
            event["caught"][id],
            json!({"water":"","labels":["Экстра №30","Экстра №11"]})
        );
        assert!(!rec.restore(&mut user));
        user["newYear2027"]["extra"] = json!([3, 6, 32]);
        user["newYear2027"]["progress"]["extra"]["11"] = json!(["Угорь", "Ёрш-носарь"]);
        assert!(!rec.restore(&mut user));
        assert_eq!(fs::read_to_string(file).unwrap(), csv);
    }
    #[test]
    fn late_start_recovers_missing_csv_once_without_replaying_live_status() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Catch");
        fs::create_dir(&dir).unwrap();
        let header = "Номер;Местное время сигнала;Улов;Вес (г);Статус;Удилище по логу;Код удилища;Наживка;Источник;Длина;Дип;Оснастка;Катушка;Леска\n";
        let rows = "1;2026-12-23 17:10:22.994;Ёрш;47;Распознано;Мах №1;tele_10012_tl16;Мотыль;;;;;;Express Fishing Super Line - 3lb\n2;2026-12-23 17:10:30.994;Густера;80;Проверить;Мах №1;tele_10012_tl16;;;;;;;1 кг\n3;2026-12-23 17:10:45.994;Ротан;74;Распознано;Мах №1;tele_10012_tl16;;;;;;;2 кг\n";
        for suffix in ["", "_1"] {
            fs::write(
                dir.join(format!("FishPoint-Catch_2026-12-23_17-10-00{suffix}.csv")),
                format!("{header}{rows}"),
            )
            .unwrap();
        }
        let mut user = json!({});
        let mut rec = Recorder::new(tmp.path().into(), true);
        rec.sessions();
        assert!(rec.restore(&mut user));
        assert_eq!(rec.restored, 2);
        assert_eq!(
            user["newYear2027"]["progress"]["extra"]["32"],
            json!(["Ёрш"])
        );
        let saved = user.clone();
        assert!(!rec.restore(&mut user));
        assert_eq!(saved, user);
        user["newYear2027"]["progress"]["extra"]["32"] = json!([]);
        assert!(!rec.restore(&mut user));
        assert!(rec.live.rows.is_empty());
    }

    #[test]
    fn late_start_only_pass_confirms_missing_fish_automatically() {
        let (tx, rx) = mpsc::channel();
        let mut rec = Recorder {
            inbox: Some(rx),
            ..Default::default()
        };
        let send = |line: &str| {
            tx.send(line.split('\t').map(str::to_owned).collect())
                .unwrap()
        };
        let mut user = json!({"newYear2027":{"progress":{"extra":{"32":["Елец"]}}}});
        let before = user.clone();
        send("history\t15\t12");
        send("keepnet\tЁрш|47\tГустера|101");
        assert!(!rec.receive(&mut user));
        assert_eq!(user, before);
        assert_eq!(rec.recovery.poles, 12);
        send("pass\textra\t32\tsteps\t2\t14");
        assert!(rec.receive(&mut user));
        assert_eq!(user["newYear2027"]["passCount"]["extra"]["32"], 2);
        assert_eq!(
            user["newYear2027"]["progress"]["extra"]["32"],
            json!(["Елец"])
        );
        let msg = "pass\textra\t32\tsteps\t2\t14\tЁрш|47|komarinoe|Глухая|Мотыль|11";
        send(msg);
        assert!(rec.receive(&mut user));
        assert_eq!(
            user["newYear2027"]["progress"]["extra"]["32"],
            json!(["Елец", "Ёрш"])
        );
        send(msg);
        send(&msg.replace("|47|", "|147|"));
        assert!(!rec.receive(&mut user));
        assert!(user["newYear2027"]["caught"].is_null());
    }
    #[test]
    fn pass_updates_on_receipt_and_shutdown_without_changing_lake() {
        let mut rec = Recorder {
            water: "vyunok".into(),
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        rec.inbox = Some(rx);
        let mut user = json!({"newYear2027":{"progress":{"extra":{"32":["Елец"]}}}});
        let msg = "pass\textra\t10\tsteps\t2\t12\tДоросома северная|700|losinoe|Глухая|Червь навозный|34\tСолнечник синежаберный|830|losinoe|Глухая|Червь навозный|36";
        let send = |text: &str| {
            tx.send(text.split('\t').map(str::to_owned).collect())
                .unwrap()
        };
        send("season\tbase\t12\t55\t3\t7");
        send("season\textra\t13\t90\t3\t11");
        send(msg);
        assert!(rec.receive(&mut user));
        assert_eq!(rec.water, "vyunok");
        let names = json!(["Доросома северная", "Солнечник синежаберный"]);
        let event = &user["newYear2027"];
        assert_eq!(event["gamePoints"], json!({"base":12,"extra":13}));
        assert_eq!(event["progress"]["extra"]["10"], names);
        assert_eq!(event["progress"]["extra"]["2"], names);
        assert_eq!(event["progress"]["extra"]["32"], json!(["Елец"]));
        assert_eq!(
            event["passFish"]["extra"]["10"]["Доросома северная"]["grams"],
            700
        );
        assert_eq!(
            event["passFish"]["extra"]["10"]["Солнечник синежаберный"]["grams"],
            830
        );
        assert!(event["caught"].is_null());
        let saved = user.clone();
        send(msg);
        send(&msg.replace("700", "215"));
        send(&msg.replace("losinoe", "vyunok"));
        send(&msg.replace("\t12\t", "\t14\t"));
        send(&msg.replace("\textra\t", "\tbase\t"));
        assert!(!rec.receive(&mut user));
        assert_eq!(user, saved);
        send("pass\textra\t27\tgrams\t650\t1000");
        send("pass\textra\t27\tgrams\t310\t1000");
        send("pass\tbase\t3\tdone\t1\t1");
        assert!(rec.finish(&mut user));
        assert_eq!(user["newYear2027"]["progress"]["extra"]["27"], 650);
        assert!(arr(&user["newYear2027"]["base"]).contains(&json!(3)));
    }

    #[test]
    fn missing_water_only_for_confirmed_lake_species() {
        let mut user = json!({});
        let row = |i: &str, name: &str, status: &str| {
            Row(csv::StringRecord::from(vec![
                i,
                "2026-12-23 10:17:22.000",
                name,
                "580",
                status,
            ]))
        };
        let r = row("1", "Солнечник синежаберный", "Распознано");
        quests::credit_catch(&mut user, &r, "");
        assert_eq!(Recorder::infer_lake(&mut user, &r), ["Экстра №10"]);
        assert_eq!(user["newYear2027"]["caught"][r.id()]["water"], "losinoe");
        let manual = row("2", "Доросома северная", "Распознано");
        quests::credit_catch(&mut user, &manual, "vyunok");
        let saved = user.clone();
        for r in [
            r,
            manual,
            row("3", "Доросома северная", "Проверить"),
            row("4", "Ёрш", "Распознано"),
        ] {
            assert!(Recorder::infer_lake(&mut user, &r).is_empty());
        }
        assert_eq!(user, saved);
    }

    #[test]
    fn catches_keep_their_own_water_after_travel() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rec = Recorder::new(tmp.path().to_path_buf(), false);
        let dir = tmp.path().join("Catch");
        fs::create_dir_all(&dir).unwrap();
        let name = "FishPoint-Catch_2026-12-23_06-30-20.csv";
        let mut csv = csv::WriterBuilder::new()
            .delimiter(b';')
            .from_path(dir.join(name))
            .unwrap();
        let mut header = vec![""; 28];
        header[2] = "Улов";
        header[4] = "Статус";
        header[27] = "Код водоёма";
        csv.write_record(header).unwrap();
        for (n, place) in [("1", "vyunok"), ("2", "belaya"), ("3", "")] {
            let mut row = vec![""; 28];
            row[..5].copy_from_slice(&[
                n,
                "2026-12-23 06:30:22.994",
                "Окунь",
                "1599",
                "Распознано",
            ]);
            row[27] = place;
            csv.write_record(row).unwrap();
        }
        csv.flush().unwrap();
        let mut user = json!({});
        let (tx, rx) = mpsc::channel();
        rec.inbox = Some(rx);
        let mut fields = vec![String::new(); 15];
        fields[2] = name.into();
        fields[8] = "3".into();
        fields[9] = "kuori".into();
        fields[10] = "auto".into();
        tx.send(fields.clone()).unwrap();
        let ctx = Context::default();
        assert!(rec.poll(&mut user, &ctx));
        assert_eq!(rec.water, "kuori");
        let caught = &user["newYear2027"]["caught"];
        assert_eq!(caught[rec.live.rows[0].id()]["water"], "vyunok");
        assert_eq!(caught[rec.live.rows[1].id()]["water"], "belaya");
        assert_eq!(caught[rec.live.rows[2].id()]["water"], "");
        assert!(arr(&user["newYear2027"]["base"]).contains(&json!(15)));
        rec.manual_water = true;
        fields[9] = "donets".into();
        tx.send(fields).unwrap();
        assert!(!rec.poll(&mut user, &ctx));
        assert_eq!(rec.water, "kuori");
    }

    #[test]
    fn new_csv_rows_reach_quests_only_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rec = Recorder::new(tmp.path().to_path_buf(), true);
        let mut user = json!({});
        let dir = tmp.path().join("Catch");
        fs::create_dir_all(&dir).unwrap();
        let name = "FishPoint-Catch_2026-12-23_06-30-20.csv";
        fs::write(dir.join(name), "\u{feff}Номер;Местное время сигнала;Улов;Вес (г);Статус;Удилище по логу;Код удилища\r\n1;2026-12-23 06:30:22.994;Окунь;1599;Распознано;Спиннинг;spin_10003_S60L\r\n").unwrap();
        rec.water = "belaya".into();
        rec.status = vec![String::new(); 9];
        rec.status[2] = name.into();
        rec.status[8] = "1".into();
        assert!(rec.sync_rows(&mut user));
        assert!(arr(&user["newYear2027"]["base"]).contains(&json!(15)));
        assert!(!rec.sync_rows(&mut user));
    }
}
