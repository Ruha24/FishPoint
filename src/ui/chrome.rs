use super::*;
use egui::{Align2, Button, ComboBox, Frame, ScrollArea, Stroke, TextEdit};
#[derive(Default, PartialEq)]
enum Dialog {
    #[default]
    None,
    Filters,
    Theme,
    Updates,
}
#[derive(Default)]
pub(super) struct Chrome {
    panel: Dialog,
    fish_q: String,
    draft: Option<Value>,
    stats: Value,
    checked: Option<Instant>,
}

fn chip(ui: &mut Ui, title: &str, active: bool) -> bool {
    let c = colors(ui);
    let label = RichText::new(title).color(if active { c.ink } else { c.text });
    let mut button = Button::new(label).corner_radius(7);
    if active {
        button = button.fill(c.accent).stroke(Stroke::NONE);
    }
    ui.add(button).clicked()
}

fn brand(ui: &mut Ui) {
    let c = colors(ui);
    let (r, _) = ui.allocate_exact_size(vec2(150., 40.), egui::Sense::hover());
    let p = ui.painter();
    let dot = r.left_center() + vec2(9., 0.);
    p.circle_filled(dot, 11., c.accent.gamma_multiply(0.18));
    p.circle_filled(dot, 7., c.accent);
    p.text(
        r.left_center() + vec2(26., 0.),
        Align2::LEFT_CENTER,
        "FishPoint",
        bold(ui, 18.),
        c.text,
    );
    p.text(
        r.right_center(),
        Align2::RIGHT_CENTER,
        env!("CARGO_PKG_VERSION"),
        FontId::monospace(13.),
        c.accent,
    );
}

fn tabs(ui: &mut Ui, v: &mut View, mode: &str, stretch: bool) {
    let c = colors(ui);
    let width = if stretch { ui.available_width() } else { 308. };
    let (r, _) = ui.allocate_exact_size(vec2(width, 40.), egui::Sense::hover());
    ui.painter().rect(
        r,
        9,
        c.panel,
        Stroke::new(1_f32, c.line),
        egui::StrokeKind::Inside,
    );
    let width = (width - 14.) / 4.;
    for (i, (tab, label)) in [
        ("spots", "Точки"),
        ("cafe", "Кафе"),
        ("builds", "Сборки"),
        ("journal", "Журнал"),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = egui::Rect::from_min_size(
            r.min + vec2(4. + (width + 2.) * i as f32, 4.),
            vec2(width, 32.),
        );
        let answer = ui
            .interact(rect, ui.id().with(tab), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let fg = if tab == mode {
            ui.painter().rect_filled(rect, 6, c.accent);
            c.ink
        } else if answer.hovered() || answer.has_focus() {
            ui.painter().rect_filled(rect, 6, c.raised);
            c.text
        } else {
            c.muted
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            bold(ui, 14.5),
            fg,
        );
        if answer.clicked() {
            v.action = Action::Tab(tab);
        }
    }
}

fn clocks(ui: &mut Ui, now: i64) {
    let (r, _) = ui.allocate_exact_size(vec2(121., 44.), egui::Sense::hover());
    let c = colors(ui);
    let game = now.rem_euclid(3600000) / 2500;
    for (y, key, label, col) in [
        (0., "МСК", msk(now, "%H:%M:%S"), c.water),
        (
            23.,
            "Игра",
            format!("{:02}:{:02}", game / 60, game % 60),
            c.accent,
        ),
    ] {
        let row = egui::Rect::from_min_size(r.min + vec2(0., y), vec2(r.width(), 21.));
        ui.painter().rect_filled(row, 5, c.raised);
        ui.painter().text(
            row.left_center() + vec2(7., 0.),
            Align2::LEFT_CENTER,
            key,
            bold(ui, 12.),
            c.muted,
        );
        ui.painter().text(
            row.right_center() - vec2(7., 0.),
            Align2::RIGHT_CENTER,
            label,
            FontId::monospace(14.),
            col,
        );
    }
}

fn database_time(ui: &mut Ui, stamp: &str) {
    let Ok(stamp) = chrono::DateTime::parse_from_rfc3339(stamp) else {
        return;
    };
    let c = colors(ui);
    let (r, _) = ui.allocate_exact_size(vec2(102., 44.), egui::Sense::hover());
    ui.painter()
        .vline(r.left(), r.y_range().shrink(4.), Stroke::new(1_f32, c.line));
    for (y, label, font, color) in [
        (10.5, "База точек".into(), bold(ui, 12.), c.muted),
        (
            33.5,
            msk(stamp.timestamp_millis(), "%d.%m %H:%M"),
            bold(ui, 14.),
            c.text,
        ),
    ] {
        ui.painter().text(
            r.left_top() + vec2(13., y),
            Align2::LEFT_CENTER,
            label,
            font,
            color,
        );
    }
}

fn theme_button(ui: &mut Ui, wide: bool) -> bool {
    let c = colors(ui);
    let (r, resp) = ui.allocate_exact_size(
        vec2(if wide { 139. } else { 38. }, 36.),
        egui::Sense::click(),
    );
    let hover = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    p.rect(
        r,
        7,
        if hover {
            c.raised
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(1_f32, if hover { c.water } else { c.line }),
        egui::StrokeKind::Inside,
    );
    let center = r.left_center() + vec2(19., 0.);
    let at = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.6_f32, c.accent);
    let mut points: Vec<_> = (0..=23)
        .map(|i| {
            let a = 1.48 + i as f32 * 0.215;
            at(9. * a.cos(), 9. * a.sin())
        })
        .collect();
    points.extend([
        at(6., 3.),
        at(2., 3.),
        at(0.5, 4.5),
        at(1.8, 7.),
        at(0.8, 9.),
    ]);
    p.add(egui::Shape::line(points, stroke));
    for (x, y) in [(-5., 0.), (-3., -4.), (2., -4.5), (5.5, -1.5)] {
        p.circle_filled(at(x, y), 1.3, c.accent);
    }
    if wide {
        p.text(
            at(16., 0.),
            Align2::LEFT_CENTER,
            "Оформление",
            bold(ui, 14.),
            c.text,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Оформление")
        .clicked()
}

fn search(ui: &mut Ui, filters: &mut Value, mode: &str, width: f32) {
    let mut q = s(&filters["q"]).to_owned();
    let hint = match mode {
        "journal" => "Рыба, водоём, заметка…",
        "builds" => "Поиск снасти или рыбы…",
        "cafe" => "Рыба или водоём…",
        _ => "Рыба, наживка, координаты…",
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, 40.), egui::Sense::hover());
    let edit = egui::Rect::from_min_max(
        rect.min + vec2(12., 0.),
        rect.max - vec2(if q.is_empty() { 12. } else { 34. }, 0.),
    );
    let c = colors(ui);
    ui.painter().rect_filled(rect, 9, c.panel);
    let response = ui.place(
        edit,
        TextEdit::singleline(&mut q)
            .frame(false)
            .vertical_align(egui::Align::Center)
            .desired_width(edit.width())
            .hint_text(if width < 260. { "Поиск…" } else { hint }),
    );
    ui.painter().rect_stroke(
        rect,
        9,
        Stroke::new(
            1_f32,
            if response.has_focus() {
                c.water
            } else {
                c.line
            },
        ),
        egui::StrokeKind::Inside,
    );
    if response.changed() {
        filters["q"] = json!(q);
    }
    if !q.is_empty() {
        let close =
            egui::Rect::from_center_size(rect.right_center() - vec2(18., 0.), vec2(28., 28.));
        if ui
            .place(close, Button::new("×").frame(false))
            .on_hover_text("Очистить поиск")
            .clicked()
        {
            filters["q"] = json!("");
        }
    }
}

fn filters(ui: &mut Ui, v: &mut View, fish_q: &mut String) {
    let f = &mut v.user["filters"];
    if f["tab"] != "cafe" {
        ui.strong("Период");
        ui.horizontal_wrapped(|ui| {
            for (n, title) in [
                (0, "Всё время"),
                (1, "Сутки"),
                (3, "3 дня"),
                (7, "7 дней"),
                (14, "14 дней"),
            ] {
                if chip(ui, title, f["days"] == n) {
                    f["days"] = json!(n)
                }
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label("Мой уровень");
        let mut level = s(&f["level"]).to_owned();
        if ui
            .add(
                TextEdit::singleline(&mut level)
                    .desired_width(86.)
                    .char_limit(3)
                    .hint_text("Любой"),
            )
            .changed()
        {
            level.retain(|c| c.is_ascii_digit());
            f["level"] = json!(level);
        }
    });
    let height = (ui.ctx().screen_rect().height() * 0.22).min(225.);
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(format!("Рыба   ·   {}", arr(&f["fish"]).len()));
        if ui.link("Очистить").clicked() {
            f["fish"] = json!([]);
        }
    });
    ui.add(
        TextEdit::singleline(fish_q)
            .hint_text("Поиск по видам")
            .desired_width(f32::INFINITY),
    );
    let query = fish_key(fish_q);
    let active = (f["tab"] == "cafe").then(|| cafe::counts(v.db, v.cafe, f, v.water, v.now).1);
    ScrollArea::vertical()
        .id_salt("species")
        .max_height(height)
        .show(ui, |ui| {
            let mut names = v.db.fish.clone();
            if let Some(list) = &active {
                names.extend(list.keys().cloned());
            }
            names.extend(arr(&f["fish"]).iter().map(|x| s(x).to_owned()));
            names.sort();
            names.dedup();
            for name in &names {
                if !query.is_empty() && !fish_key(name).contains(&query) {
                    continue;
                }
                if let Some(list) = &active {
                    let n = list.get(name).copied().unwrap_or_default();
                    if n > 0 || arr(&f["fish"]).iter().any(|a| a == name) {
                        choice(ui, &mut f["fish"], name, &format!("{name}    {n}"));
                    }
                } else {
                    choice(ui, &mut f["fish"], name, name);
                }
            }
        });
    if f["tab"] != "cafe" {
        ui.collapsing(
            format!("Серверы   ·   {}", arr(&f["countries"]).len()),
            |ui| {
                ScrollArea::vertical()
                    .id_salt("countries")
                    .max_height(height * 0.7)
                    .show(ui, |ui| {
                        for (id, name) in &v.db.countries {
                            choice(
                                ui,
                                &mut f["countries"],
                                id,
                                if name.is_empty() { id } else { name },
                            );
                        }
                    });
            },
        );
    }
    ui.separator();
    if ui.button("Сбросить фильтры").clicked() {
        let mut clear = data::default_filters();
        for key in ["tab", "view", "wbs"] {
            clear[key] = f[key].clone()
        }
        *f = clear;
        fish_q.clear();
    }
}

fn choice(ui: &mut Ui, list: &mut Value, key: &str, label: &str) {
    let mut on = arr(list).iter().any(|f| f == key);
    if ui.checkbox(&mut on, label).changed()
        && let Some(items) = list.as_array_mut()
    {
        if on {
            items.push(json!(key))
        } else {
            items.retain(|f| f != key)
        }
    }
}

fn status(ui: &mut Ui, v: &mut View, update: &Update, sync: &SyncData, assets: &Value) {
    let st = sync.status();
    let up = update.status();
    ui.label(
        RichText::new(format!("FishPoint   {}   ·   Rust", s(&up["version"])))
            .size(18.)
            .color(colors(ui).accent),
    );
    ui.label(match s(&up["state"]) {
        "current" => "Установлена последняя версия",
        "off" => "Автообновление отключено",
        "downloading" => "Скачиваем обновление…",
        "error" => "Не удалось проверить обновление приложения",
        "ready" => "Можно установить новую версию",
        _ => "Проверяем обновления…",
    });
    if update.ready()
        && ui
            .button(format!("Обновить до {}", s(&up["latest"])))
            .clicked()
    {
        v.action = Action::Restart;
    }
    ui.separator();
    for (label, val) in [
        ("Сбор заказов", &v.cafe["sharedAt"]),
        ("База проверена", &st["checkedAt"]),
        ("База обновлена", &st["updatedAt"]),
    ] {
        ui.horizontal(|ui| {
            ui.colored_label(colors(ui).muted, label);
            ui.label(msk(
                val.as_i64().unwrap_or_default(),
                "%d.%m.%Y   %H:%M МСК",
            ));
        });
    }
    ui.label(format!(
        "Точек  {}    ·    Новых постов  {}",
        v.db.spots.len(),
        st["newPosts"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into())
    ));
    ui.label(format!(
        "Карты офлайн   {} из {}    ·    Значки   {}",
        assets["maps"],
        assets["totalMaps"],
        assets["fish"].as_u64().unwrap_or(0) + assets["gear"].as_u64().unwrap_or(0)
    ));
    ui.colored_label(colors(ui).muted, s(&st["log"]).trim());
    if ui
        .add_enabled(st["running"] != true, Button::new("Обновить базу"))
        .clicked()
    {
        v.action = Action::Refresh;
    }
    ui.separator();
    ui.strong("Что нового");
    ui.label(
        RichText::new("1.9.3   FishPoint на Rust")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Приложение открывается в собственном окне без браузера. Интерфейс подстраивается под масштаб Windows. В «Оформлении» можно сразу примерить фон, палитру и вид карточек.");
    ui.label("К записи в журнале можно прикрепить одно фото из файла или буфера обмена. При переносе журнала скопируйте JSON вместе с папкой .photos.");
    ui.label("В галерее появился режим 1:1 для просмотра деталей. Ctrl + колесо меняет масштаб под курсором.");
    ui.label("На карточках сборок игроков остались основные снасти, улов и цена. Полный состав и посты открываются по кнопке «Подробнее».");
    ui.label("Название водоёма возвращает к нему, а «Все водоёмы» открывает общий список. У даты базы появилась подпись. Добавлены значки наживок.");
    ui.label("Сбор заказов кафе и точек запланирован на начало каждого часа. Публикация может задержаться.");
    ui.label("1.9.2   До трёх новых фотографий одновременно, общий кэш и загрузка только видимых обложек.");
    ui.label("1.9.1   Боковая кнопка мыши или Alt + ← возвращает на шаг назад.");
}

pub(super) fn filter_button(ui: &mut Ui, v: &mut View) {
    let f = &mut v.user["filters"];
    let mode = s(&f["tab"]);
    let days = f["days"].as_u64().unwrap_or(0);
    let title = if days == 0 || mode == "cafe" {
        "Фильтры".to_owned()
    } else {
        format!("Фильтры  ·  {days} дн.")
    };
    if ui.button(title).clicked() {
        v.action = Action::Filters;
    }
    let n = arr(&f["fish"]).len() + arr(&f["countries"]).len();
    if n > 0 || !s(&f["level"]).is_empty() || days > 0 {
        if n > 0 {
            ui.colored_label(colors(ui).muted, format!("Выбрано   {n}"));
        }
        if ui.link("Сбросить").clicked() {
            let mut clear = data::default_filters();
            for k in ["tab", "view", "wbs"] {
                clear[k] = f[k].clone();
            }
            *f = clear;
        }
    }
}
impl Chrome {
    pub fn open_theme(&mut self, theme: &Value) {
        self.draft = Some(theme.clone());
        self.panel = Dialog::Theme;
    }
    pub fn preview(&self) -> Option<&Value> {
        self.draft.as_ref()
    }
    pub fn open_filters(&mut self) {
        self.panel = Dialog::Filters;
    }

    pub fn back(&mut self) -> bool {
        if self.panel == Dialog::None {
            return false;
        }
        self.panel = Dialog::None;
        self.draft = None;
        true
    }
    pub fn top(
        &mut self,
        ctx: &Context,
        v: &mut View,
        page: &Page,
        available: bool,
        ready: bool,
    ) -> bool {
        let mut go_back = false;
        let width = ctx.screen_rect().width();
        let compact = width < 1050.;
        let small = width < 960.;
        let wide = width >= 1400.;
        let root = matches!(page.screen, Screen::Root);
        let mode = page.tab.as_str();
        let waters = root && page.water.is_empty() && matches!(mode, "spots" | "builds");
        let c = appearance::palette(s(&v.theme["panels"]));
        let show_search = root || matches!(page.screen, Screen::Fish(..));
        egui::TopBottomPanel::top("navigation")
            .frame(
                Frame::new()
                    .fill(c.panel)
                    .inner_margin(egui::Margin::symmetric(
                        if small { 12 } else { 20 },
                        if small { 7 } else { 11 },
                    )),
            )
            .show(ctx, |ui| {
                let header = egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(width, if small { 58. } else { 66. }),
                );
                gradient(
                    ui,
                    header,
                    c.raised.gamma_multiply(0.42),
                    c.bg.gamma_multiply(0.36),
                );
                ui.spacing_mut().item_spacing = vec2(if width >= 1250. { 14. } else { 8. }, 7.);
                ui.horizontal(|ui| {
                    brand(ui);
                    if !small {
                        tabs(ui, v, mode, false);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().button_padding = vec2(if small { 7. } else { 11. }, 8.);
                        let ghost = |title: &str| {
                            Button::new(RichText::new(title).size(14.)).fill(Color32::TRANSPARENT)
                        };
                        if !small && ui.add(ghost("Обновить базу")).clicked() {
                            v.action = Action::Refresh;
                        }
                        if ui
                            .add(ghost(if ready {
                                "Обновить"
                            } else if small {
                                "Версия"
                            } else {
                                "Обновления"
                            }))
                            .on_hover_text("Обновления")
                            .clicked()
                        {
                            self.panel = Dialog::Updates;
                            self.stats = Value::Null;
                        }
                        if theme_button(ui, wide) {
                            self.open_theme(&v.user["theme"]);
                        }
                        if width >= 1250. && matches!(mode, "spots" | "builds") {
                            database_time(ui, &v.db.stamp);
                        }
                        clocks(ui, v.now);
                        if !compact && show_search {
                            search(ui, &mut v.user["filters"], mode, ui.available_width());
                        }
                    });
                });
                if small {
                    ui.horizontal(|ui| tabs(ui, v, mode, true));
                }
                if compact && show_search {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - if small { 132. } else { 0. };
                        search(ui, &mut v.user["filters"], mode, w);
                        if small && ui.button("Обновить базу").clicked() {
                            v.action = Action::Refresh;
                        }
                    });
                }
                if waters {
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    if available && ui.button("← Назад").clicked() {
                        go_back = true
                    }
                    if mode == "cafe" && root {
                        ComboBox::from_id_salt("cafe-water")
                            .width(176.)
                            .selected_text(if page.water.is_empty() {
                                "Все водоёмы"
                            } else {
                                v.db.name(&page.water)
                            })
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(page.water.is_empty(), "Все водоёмы")
                                    .clicked()
                                {
                                    v.action = Action::Water(String::new())
                                }
                                let (counts, _) =
                                    cafe::counts(v.db, v.cafe, &v.user["filters"], v.water, v.now);
                                for wb in &v.db.waters {
                                    let slug = s(&wb["slug"]);
                                    if slug == "bear" {
                                        continue;
                                    }
                                    let title = format!(
                                        "{}    {}",
                                        s(&wb["name"]),
                                        counts.get(slug).copied().unwrap_or_default()
                                    );
                                    if ui.selectable_label(page.water == slug, title).clicked() {
                                        v.action = Action::Water(slug.to_owned());
                                    }
                                }
                            });
                    } else if !page.water.is_empty() {
                        if ui.link("Все водоёмы").clicked() {
                            v.action = Action::Water(String::new());
                        }
                        ui.colored_label(c.muted, "›");
                        let name = v.db.name(&page.water);
                        if root {
                            ui.label(RichText::new(name).font(bold(ui, 15.)).color(c.text));
                        } else if ui.link(name).clicked() {
                            v.action = Action::Water(page.water.clone());
                        }
                    }
                    if mode == "spots" && !page.water.is_empty() && root {
                        for (key, label) in [
                            ("fish", "По рыбе"),
                            ("spots", "По точкам"),
                            ("map", "Карта"),
                        ] {
                            if chip(ui, label, page.mode == key) && page.mode != key {
                                v.action = Action::Mode(key);
                            }
                        }
                    }
                    if root || matches!(page.screen, Screen::Fish(..)) {
                        if mode == "journal" {
                            if ui.button("Экспорт").clicked() {
                                v.action = Action::Export;
                            }
                            if ui.button("Импорт").clicked() {
                                v.action = Action::Import;
                            }
                        } else {
                            filter_button(ui, v);
                        }
                    } else {
                        ui.strong(match &page.screen {
                            Screen::Grounds(..) => "Актуальность точек",
                            Screen::Spot(..) => "Карточка точки",
                            _ => "Пост игрока",
                        });
                    }
                });
            });
        go_back
    }
    pub fn dialog(
        &mut self,
        ctx: &Context,
        v: &mut View,
        update: &Update,
        sync: &SyncData,
        assets: &Assets,
    ) {
        if self.panel == Dialog::None {
            return;
        }
        if let Some(theme) = &mut self.draft {
            let id = "appearance".into();
            let area = egui::Modal::default_area(id).anchor(Align2::RIGHT_TOP, vec2(-12., 12.));
            let c = appearance::palette(s(&theme["panels"]));
            let mut save = false;
            let mut cancel = false;
            let response = egui::Modal::new(id)
                .area(area)
                .frame(
                    Frame::popup(&ctx.style())
                        .fill(c.panel)
                        .inner_margin(18)
                        .corner_radius(12),
                )
                .backdrop_color(Color32::TRANSPARENT)
                .show(ctx, |ui| {
                    ui.set_width(348.);
                    ui.horizontal(|ui| {
                        ui.heading("Оформление");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            cancel = ui.link("Отмена").clicked()
                        });
                    });
                    ScrollArea::vertical()
                        .id_salt("themes")
                        .max_height((ctx.screen_rect().height() - 158.).max(190.))
                        .show(ui, |ui| {
                            appearance::options(ui, v.images, theme, v.now);
                        });
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        if ui.link("Как раньше").clicked() {
                            *theme =
                                json!({"panels":"classic","cards":"classic","scene":"classic"});
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            save = chip(ui, "Сохранить", true)
                        });
                    });
                });
            if save {
                v.user["theme"] = theme.clone();
                v.dirty = true;
            }
            if save || cancel || response.should_close() {
                self.back();
            }
            return;
        }
        let title = match self.panel {
            Dialog::Theme => "Оформление",
            Dialog::Updates => "Обновления",
            _ => "Фильтры",
        };
        let mut close = false;
        let response = egui::Modal::new("settings".into()).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 72.).clamp(280., 475.));
            ui.horizontal(|ui| {
                ui.heading(title);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("×").clicked() {
                        close = true;
                    }
                });
            });
            ui.separator();
            ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 164.).max(200.))
                .show(ui, |ui| match self.panel {
                    Dialog::Filters => filters(ui, v, &mut self.fish_q),
                    Dialog::Updates => {
                        if self.stats.is_null()
                            || self.checked.is_none_or(|t| t.elapsed().as_secs() >= 3)
                        {
                            self.stats = assets.info();
                            self.checked = Some(Instant::now());
                        }
                        status(ui, v, update, sync, &self.stats);
                    }

                    _ => {}
                });
            ui.add_space(4.);
            if chip(ui, "Готово", true) {
                close = true;
            }
        });
        if close || response.should_close() {
            self.back();
        }
    }
}
