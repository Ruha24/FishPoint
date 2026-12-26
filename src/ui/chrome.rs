use super::*;
use crate::update::Status as UpdateStatus;
use egui::{Align2, Button, Frame, ScrollArea, Stroke, TextEdit};
mod controls;
mod waters;
use controls::{Icon, tool};
pub(super) use controls::{back_button, clear_field, favorite, primary, segments};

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
    hidden_release: Option<String>,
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

fn brand(ui: &mut Ui, stacked: bool) {
    let c = colors(ui);
    if stacked {
        let (r, _) = ui.allocate_exact_size(vec2(82., 40.), egui::Sense::hover());
        ui.painter().text(
            r.center() - vec2(0., 9.),
            Align2::CENTER_CENTER,
            "FishPoint",
            bold(ui, 18.),
            c.text,
        );
        ui.painter().text(
            r.center() + vec2(0., 11.),
            Align2::CENTER_CENTER,
            env!("CARGO_PKG_VERSION"),
            FontId::monospace(13.),
            c.accent,
        );
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(162., 40.), egui::Sense::hover());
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

const TABS_WIDTH: f32 = 478.;
fn tabs(ui: &mut Ui, v: &mut View, mode: &str, stretch: bool) {
    let width = if stretch {
        ui.available_width()
    } else {
        TABS_WIDTH
    };
    let tabs = ["spots", "cafe", "builds", "journal", "catch", "quests"];
    let selected = tabs.iter().position(|&tab| tab == mode);
    if let Some(i) = controls::sized_segments(
        ui,
        &[
            "Точки",
            "Кафе",
            "Сборки",
            "Журнал",
            "Улов",
            "Новогодние задания",
        ],
        selected,
        width,
        92.,
    ) {
        v.action = Action::Tab(tabs[i]);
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
        "journal" => "Рыба, водоём, снасть, заметка…",
        "catch" => "Рыба, удилище, наживка…",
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
        if clear_field(ui, close, response.id, "Очистить поиск") {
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
        reset_filters(f);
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

fn release_controls(ui: &mut Ui, v: &mut View, state: &UpdateStatus) {
    match state {
        UpdateStatus::Ready(_) => {
            if primary(ui, "Установить и перезапустить").clicked() {
                v.action = Action::Restart;
            }
        }
        UpdateStatus::Error(_) => {
            if ui.button("Повторить загрузку").clicked() {
                v.action = Action::CheckUpdate;
            }
            if ui.available_width() > 185. {
                ui.colored_label(GOLD, "Не удалось скачать");
            }
        }
        _ => {
            ui.spinner();
            ui.label("Загружаем обновление…");
        }
    }
}

fn status(ui: &mut Ui, v: &mut View, update: &Update, sync: &SyncData, assets: &Value) {
    let st = sync.status();
    let up = update.status();
    ui.label(
        RichText::new(format!(
            "FishPoint   {}   ·   Rust",
            env!("CARGO_PKG_VERSION")
        ))
        .size(18.)
        .color(colors(ui).accent),
    );
    if let Some(version) = up.available() {
        ui.colored_label(
            colors(ui).accent,
            format!("Вышла новая версия FishPoint {version}"),
        );
        if matches!(up, UpdateStatus::Ready(_)) {
            ui.label("Обновление загружено. Установите его сейчас или при закрытии FishPoint.");
        }
        ui.horizontal(|ui| release_controls(ui, v, &up));
    } else {
        ui.label(match up {
            UpdateStatus::Current => "Установлена последняя версия",
            UpdateStatus::Off => "Автообновление отключено",
            UpdateStatus::Error(_) => "Не удалось проверить обновление приложения",
            _ => "Проверяем обновления…",
        });
        if matches!(up, UpdateStatus::Current | UpdateStatus::Error(_))
            && ui.button("Проверить обновления FishPoint").clicked()
        {
            v.action = Action::CheckUpdate;
        }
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
        RichText::new("2.0.4   Водоёмы и зачёт улова")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("FishPoint распознаёт по Player.log 14 водоёмов без ручного обучения. Добавлены Белая, Комариное, Старый Острог, Куори, Медвежье, Волхов, Северский Донец, Сура, Ладожское озеро, Янтарное, Ладожский архипелаг и Ахтуба. Исправлены пропуски на Вьюнке и Лосином.");
    ui.label("При запуске FishPoint сверяет журнал РР4 с сохранённым уловом. Если совпали время и число сигналов между двумя отметками на одном водоёме, программа уточняет место поимки и проверяет новогодние задания. Уже указанные водоёмы сохраняются.");
    ui.label("Если место осталось неизвестным, выберите водоём на вкладке «Улов». Для отдельной рыбы откройте «Подробности поимки».");
    ui.separator();
    ui.label(
        RichText::new("2.0.3   Подсчёт видов в новогоднем пассе")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Исправлена ошибка в «Экстра» №10 на Лосином. При 11 видах из 12 FishPoint мог отметить задание выполненным и начислить два лишних очка.");
    ui.label("Сканер точнее отличает зелёную дугу от галочки и распознаёт числа с пробелами между цифрами. Если задание уже отмечено ошибочно, нажмите «Сканировать пасс». FishPoint сверит прогресс с карточкой РР4 и сохранит известные виды.");
    ui.label("Проверка заказов кафе запланирована на 50-ю минуту каждого часа. Фактическое время обновления может отличаться.");
    ui.separator();
    ui.label(
        RichText::new("2.0.2   Сканирование новогоднего пасса РР4")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("В «Новогодних заданиях» нажмите «Сканировать пасс» и откройте пасс в РР4. FishPoint сам проверит 71 задание в двух ветках и закроет пасс. Во время сканирования не двигайте мышь. Для остановки нажмите Esc.");
    ui.label("Сканер прокручивает списки рыб внутри карточек, включая выполненные задания. Повторно видимые строки не дублируются. Снимки не сохраняются на диск.");
    ui.label("Общий счёт теперь показывается из 55 очков в обычной ветке и из 90 в «Экстра». Последние подарки по-прежнему открываются за 36 и 62 очка. Очки РР4 и местные отметки отображаются отдельно.");
    ui.separator();
    ui.label(
        RichText::new("2.0.1   Точки для маха и восстановление улова")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("В заданиях на мах появились поплавочные отчёты с карповой волосяной оснасткой без указанной клипсы и катушки. Если удилище неизвестно, проверьте его на фото в посте.");
    ui.label("При запуске FishPoint восстанавливает пропущенные поимки из CSV без повторного зачёта. Если в пассе РР4 видна только часть списка, счётчик игры сохраняется отдельно от распознанных видов.");
    ui.label("Для «Экстра» №32 откройте садок в РР4 и подтвердите предложенные виды до 100 г, пойманные махом с леской до 1,5 кг. В №11 золотистый линь теперь засчитывается и при неизвестном водоёме.");
    ui.separator();
    ui.label(
        RichText::new("2.0   Чтение новогоднего пасса РР4")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Во вкладке «Улов» включите «Авточтение снасти и пасса». Откройте в РР4 карточку задания MMXXVII на 3–4 секунды. Оставьте видимыми номер, состояние и строки с рыбой.");
    ui.label("В разделе «Поимки из пасса РР4» можно проверить распознанные виды, вес, длину, оснастку и наживку. Повторное чтение не удваивает прогресс.");
    ui.label("FishPoint определяет Лосиное по Player.log и уточняет пропущенный водоём по характерным видам в журнале. Из карточки №32 убран блок подтверждения удилищ. Прежние отметки сохранены.");
    ui.separator();
    ui.label(
        RichText::new("1.9.16   Выбор снасти в новогодних заданиях")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Если задание допускает несколько удилищ, откройте «Актуальные точки» → «Снасть · Все подходящие». Выберите, например, донку или мах. Список точек и подсказка «Можно поймать» обновятся сразу.");
    ui.label("FishPoint сверяет снасть с условиями каждого задания. Если в отчёте не хватает данных о классе удилища, катушке или прочности лески, карточка подскажет, что проверить.");
    ui.label("При смене задания фильтр сбрасывается. Автозачёт учитывает все разрешённые снасти независимо от фильтра.");
    ui.separator();
    ui.label(
        RichText::new("1.9.15   Подбор точек для ловли на мах")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("В семи заданиях на мах FishPoint показывает отчёты, где упоминается мах или глухая оснастка. Одной пометки «Поплавочная ловля» теперь недостаточно.");
    ui.label("Донные отчёты исключены из рекомендаций и раздела «Другие условия». Они больше не влияют на рейтинг, дату последнего подходящего поста и подсказку «Можно поймать».");
    ui.separator();
    ui.label(
        RichText::new("1.9.14   Леска и оснастка каждой удочки")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Возьмите удочку в руки и откройте её оснастку на 3–5 секунд. На вкладке «Улов» проверьте леску и время чтения. Остальные детали видны в разделе «Снасть в руках». Повторите для каждой удочки и после смены лески.");
    ui.label("FishPoint учитывает прочность основной лески в заданиях «Экстра» №14, 18, 20 и 32.");
    ui.label("При быстрой смене наживки время чтения лески сохраняется. Кадры освобождаются сразу после обработки. Через сутки без обновления временные данные снасти очищаются. Журнал и прогресс сохраняются.");
    ui.separator();
    ui.label(
        RichText::new("1.9.13   Уведомления о новых версиях")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("FishPoint проверяет обновления при запуске и каждые 15 минут. Когда выходит новая версия, под шапкой появляется уведомление с её номером и статусом загрузки.");
    ui.label("После загрузки нажмите «Установить и перезапустить» или продолжайте работу. Обновление установится при закрытии FishPoint.");
    ui.label("Крестик скрывает уведомление. Выделенный номер справа вверху открывает окно обновлений. Там можно проверить наличие новой версии вручную и повторить загрузку после ошибки.");
    ui.separator();
    ui.label(
        RichText::new("1.9.12   Общая база водоёмов")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("FishPoint получает подсказки от других игроков. Чтобы поделиться своими отметками, откройте «Улов» и разверните «Общая база водоёмов». Отправка по умолчанию выключена.");
    ui.separator();
    ui.label(
        RichText::new("1.9.11   Обучение по журналу РР4")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("В текущем сеансе «Улова» оставьте «Авто» включённым. Когда обучение доступно, выберите водоём в списке. FishPoint запомнит загрузку на этом компьютере и сверит с ней следующие поездки.");
    ui.separator();
    ui.label(
        RichText::new("1.9.10   Вьюнок по журналу игры")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("FishPoint проверяет последнюю загрузку в Player.log даже при запуске посреди рыбалки. Во вкладке «Улов» включите «Только Player.log», чтобы отключить поиск водоёма на экране.");
    ui.separator();
    ui.label(
        RichText::new("1.9.9   Автоопределение водоёма")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("При входе и переезде FishPoint ищет название в окне РР4 и сохраняет водоём вместе с поимкой. На вкладке «Улов» можно выбрать место вручную или снова включить «Авто».");
    ui.separator();
    ui.label(
        RichText::new("1.9.8   Автозапись улова и зачёт в MMXXVII")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Запись начинается при запуске. Укажите водоём во вкладке «Улов». Распознанные поимки сразу учитываются в подходящих заданиях. Без водоёма учитываются только задания без ограничения по месту. Прогресс хранится в FishPoint.");
    ui.separator();
    ui.label(
        RichText::new("1.9.7   Один улов для нескольких заданий")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Отметьте рыбу один раз. FishPoint зачтёт её и в других новогодних заданиях, если условия совпадают. Например, ёрш-носарь из задания «Экстра» №3 на Вьюнке подходит для №11 и №30.");
    ui.label("При запуске и импорте профиля FishPoint учитывает уже отмеченный улов. Если для зачёта не хватает данных о водоёме, весе или снасти, отметьте рыбу в нужном задании вручную.");
    ui.label("Рядом с автоматически добавленным видом указано исходное задание. Снимите отметку в нём, чтобы пересчитать прогресс. Независимые ручные отметки сохранятся.");
    ui.separator();
    ui.label(
        RichText::new("1.9.6   Новогодние задания и награды")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("На вкладке «Новогодние задания» собраны 29 обычных заданий и 42 задания «Экстра». Выберите водоём, отфильтруйте задания по очкам или пройдите предложенный маршрут до последней награды.");
    ui.label("Нажмите «Где ловить», чтобы посмотреть условия, советы и актуальные точки. По умолчанию в подборке остаются виды, которых вы ещё не отметили.");
    ui.label("В карточке можно отмечать пойманные виды и записывать общий вес улова. При достижении цели FishPoint засчитает задание и добавит очки. Выполненные задания выделены зелёным.");
    ui.label("В «Наградах» обе ветки видны сразу. Нажмите на этап, чтобы рассмотреть подарки. Прогресс сохраняется в профиле FishPoint, а награды нужно забрать в игре.");
    ui.separator();
    ui.label(
        RichText::new("1.9.5   Снасти и фотографии в журнале")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Начните вводить вид рыбы и выберите подсказку или оставьте своё название. Поиск по журналу теперь находит записи и по снастям, и по наживкам.");
    ui.label("Для каждой рыбы и каждого трофея можно указать оснастку, монтаж, компоненты снасти, наживки и дип. Доступные варианты зависят от монтажа. Каждое зерно искусственной кукурузы выбирается отдельно.");
    ui.label("К рыбалке можно добавить несколько фото сразу. Выберите файлы, перетащите их в окно или отметьте снимки в буфере обмена. Ctrl+A выбирает все доступные фото. Для предыдущих скриншотов нужна включённая история Windows (Win+V).");
    ui.label("В «Кафе» сортировка, число заказов и таймер теперь на общем фоне шапки. В «Точках» и «Сборках» убрали лишний отступ над водоёмами. В «Кафе» и «Журнале» убрали кнопку «Назад».");
    ui.separator();
    ui.label(
        RichText::new("1.9.4   Навигация и фильтры")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Кнопки «Назад», «Все водоёмы» и «Фильтры» оформлены одинаково во всех разделах. Дата базы и кнопка её обновления теперь видны в шапке только на вкладке «Точки».");
    ui.label("В «Кафе» уровень водоёма и число действующих заказов показаны в отдельных столбцах. При прокрутке пункт «Все водоёмы» остаётся сверху.");
    ui.label("В «Сборках» выбор источника и бюджет собраны на одной панели. Крестик в поле суммы сбрасывает ограничение по цене.");
    ui.label("В журнале увеличены фотографии водоёмов. Число рыбалок, улов и трофеи видны на карточках с записями.");
    ui.separator();
    ui.label(
        RichText::new("1.9.3   FishPoint на Rust")
            .font(bold(ui, 16.))
            .color(colors(ui).accent),
    );
    ui.label("Приложение открывается в собственном окне без браузера. Интерфейс подстраивается под масштаб Windows. В «Оформлении» можно сразу примерить фон, палитру и вид карточек.");
    ui.label("В журнале появилась возможность прикрепить фото из файла или буфера обмена. При переносе журнала скопируйте JSON вместе с папкой .photos.");
    ui.label("В галерее появился режим 1:1 для просмотра деталей. Ctrl + колесо меняет масштаб под курсором.");
    ui.label("На карточках сборок игроков остались основные снасти, улов и цена. Полный состав и посты открываются по кнопке «Подробнее».");
    ui.label("Название водоёма возвращает к нему, а «Все водоёмы» открывает общий список. У даты базы появилась подпись. Добавлены значки наживок.");
    ui.label("Сбор заказов кафе и точек запланирован на начало каждого часа. Публикация может задержаться.");
    ui.label("1.9.2   До трёх новых фотографий одновременно, общий кэш и загрузка только видимых обложек.");
    ui.label("1.9.1   Боковая кнопка мыши или Alt + ← возвращает на шаг назад.");
}

fn filter_state(f: &Value) -> (String, bool) {
    let cafe = f["tab"] == "cafe";
    let days = if cafe {
        0
    } else {
        f["days"].as_u64().unwrap_or_default()
    };
    let selected = arr(&f["fish"]).len() + if cafe { 0 } else { arr(&f["countries"]).len() };
    let active = selected > 0 || !s(&f["level"]).is_empty() || days > 0;
    let title = if days > 0 {
        format!("Фильтры · {days} дн.")
    } else if selected > 0 {
        format!("Фильтры · {selected}")
    } else {
        "Фильтры".into()
    };
    (title, active)
}

pub(super) fn filter_button(ui: &mut Ui, v: &mut View) {
    let f = &mut v.user["filters"];
    let (title, active) = filter_state(f);
    let (open, clear) = controls::filter(ui, &title, active);
    if open.clicked() {
        v.action = Action::Filters;
    }
    if clear {
        reset_filters(f);
    }
}

fn reset_filters(f: &mut Value) {
    let mut clear = data::default_filters();
    for key in ["tab", "view", "wbs"] {
        clear[key] = f[key].clone();
    }
    *f = clear;
}

pub(super) fn filter_width(ui: &Ui, filters: &Value) -> f32 {
    let (title, active) = filter_state(filters);
    controls::tool_width(ui, &title, active)
}

// В «Кафе» и «Журнале» ставим действия рядом с поиском. Ширину
// определяем по подписям, включая счётчик и крестик сброса фильтра.
fn actions_width(ui: &Ui, v: &View, page: &Page) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    if page.tab == "cafe" {
        waters::WIDTH + gap + filter_width(ui, &v.user["filters"])
    } else {
        let water = if page.water.is_empty() {
            0.
        } else {
            controls::tool_width(ui, "Все водоёмы", false) + gap
        };
        water
            + controls::tool_width(ui, "Импорт", false)
            + gap
            + controls::tool_width(ui, "Экспорт", false)
    }
}

// Вызывается справа налево, чтобы поле поиска занимало оставшееся место.
fn section_actions(ui: &mut Ui, v: &mut View, page: &Page) {
    if page.tab == "cafe" {
        filter_button(ui, v);
        waters::picker(ui, v);
    } else {
        if tool(ui, Icon::Import, "Импорт", false).clicked() {
            v.action = Action::Import;
        }
        if tool(ui, Icon::Export, "Экспорт", false).clicked() {
            v.action = Action::Export;
        }
        if !page.water.is_empty() && tool(ui, Icon::Grid, "Все водоёмы", false).clicked()
        {
            v.action = Action::Water(String::new());
        }
    }
}

const MIN_SEARCH: f32 = 110.;

fn section_search(ui: &mut Ui, v: &mut View, page: &Page) {
    section_actions(ui, v, page);
    search(ui, &mut v.user["filters"], &page.tab, ui.available_width());
}

fn navigation(ui: &mut Ui, v: &mut View, page: &Page, available: bool) -> bool {
    let mut back = false;
    let root = matches!(page.screen, Screen::Root);
    let mode = page.tab.as_str();
    let views = root && mode == "spots";
    let filters = root || matches!(page.screen, Screen::Fish(..));
    ui.spacing_mut().interact_size.y = 38.;
    ui.spacing_mut().item_spacing = vec2(9., 8.);
    let needed = filter_width(ui, &v.user["filters"]) + if views { 293. } else { 0. };
    let actions = |ui: &mut Ui, v: &mut View| {
        filter_button(ui, v);
        if views {
            let modes = ["fish", "spots", "map"];
            let current = modes.iter().position(|&key| page.mode == key);
            let width = ui.available_width().min(284.);
            if let Some(i) = segments(ui, &["По рыбе", "По точкам", "Карта"], current, width)
                && Some(i) != current
            {
                v.action = Action::Mode(modes[i]);
            }
        }
    };
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    let mut wrap = false;
    ui.horizontal_wrapped(|ui| {
        if available && !matches!(mode, "cafe" | "journal") {
            back = back_button(ui, "Назад")
                .on_hover_text("На шаг назад  ·  Alt + ←")
                .clicked();
        }
        if !page.water.is_empty() {
            if tool(ui, Icon::Grid, "Все водоёмы", false).clicked() {
                v.action = Action::Water(String::new());
            }
            let name = v.db.name(&page.water);
            if root {
                ui.add_space(4.);
                ui.label(RichText::new(name).font(bold(ui, 17.)));
            } else if tool(ui, Icon::Lake, name, false)
                .on_hover_text("Открыть водоём")
                .clicked()
            {
                v.action = Action::Water(page.water.clone());
            }
        }
        if filters {
            wrap = ui.available_size_before_wrap().x < needed;
            if !wrap {
                ui.with_layout(rtl, |ui| actions(ui, v));
            }
        } else {
            ui.label(
                RichText::new(match &page.screen {
                    Screen::Grounds(..) => "Актуальность точек",
                    Screen::Spot(..) => "Карточка точки",
                    _ => "Пост игрока",
                })
                .font(bold(ui, 16.)),
            );
        }
    });
    if wrap {
        ui.horizontal(|ui| ui.with_layout(rtl, |ui| actions(ui, v)));
    }
    back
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
    fn release_banner(&mut self, ui: &mut Ui, v: &mut View, state: &UpdateStatus) {
        let Some(version) = state.available() else {
            return;
        };
        if self.hidden_release.as_deref() == Some(version) {
            return;
        }
        let c = colors(ui);
        let banner = Frame::new()
            .fill(c.panel.lerp_to_gamma(c.accent, 0.10))
            .stroke(Stroke::new(1_f32, c.accent.gamma_multiply(0.55)))
            .corner_radius(9)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().interact_size.y = 34.;
                ui.horizontal(|ui| {
                    let width = ui.available_width();
                    let title = if width < 610. {
                        format!("Вышла версия {version}")
                    } else {
                        format!("Вышла новая версия FishPoint {version}")
                    };
                    ui.label(RichText::new(title).font(bold(ui, 16.)).color(c.accent));
                    if width >= 960. && matches!(state, UpdateStatus::Ready(_)) {
                        ui.label("Обновление установится при закрытии приложения.");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("×")
                            .on_hover_text("Скрыть уведомление об этой версии")
                            .clicked()
                        {
                            self.hidden_release = Some(version.to_owned());
                        }
                        release_controls(ui, v, state);
                    });
                });
            });
        // В первом проходе egui ограничивает шапку её высотой из прошлого кадра.
        if banner.response.rect.bottom() > ui.clip_rect().bottom() + 1. {
            ui.ctx().request_discard("Показать уведомление целиком");
        }
    }

    pub fn top<'a>(
        &mut self,
        ctx: &Context,
        v: &mut View<'a>,
        page: &Page,
        available: bool,
        update: &UpdateStatus,
    ) -> cafe::Orders<'a> {
        let width = ctx.screen_rect().width();
        let compact = width < 1210.;
        let small = width < 1090.;
        let root = matches!(page.screen, Screen::Root);
        let mode = page.tab.as_str();
        let waters = root && page.water.is_empty() && matches!(mode, "spots" | "builds");
        let c = appearance::palette(s(&v.theme["panels"]));
        let quests = root && mode == "quests";
        let show_search = (root && !quests) || matches!(page.screen, Screen::Fish(..));
        let section = root && matches!(mode, "cafe" | "journal");
        let wide = width >= if section { 1540. } else { 1400. };
        let gap = if width >= 1540. {
            14.
        } else if section && width >= 1280. {
            5.
        } else {
            8.
        };
        let mut inline = false;
        let mut pair_tabs = false;
        let margin = egui::Margin::symmetric(
            if width < 920. { 12 } else { 22 },
            if small { 7 } else { 11 },
        );
        egui::TopBottomPanel::top("navigation")
            .frame(Frame::new().fill(c.panel).inner_margin(margin))
            .show(ctx, |ui| {
                let background = ui.painter().add(egui::Shape::Noop);
                ui.spacing_mut().item_spacing = vec2(gap, 7.);
                ui.spacing_mut().interact_size.y = 44.;
                let inner_width = ui.available_width();
                ui.horizontal(|ui| {
                    brand(ui, !small && width < 1610.);
                    if !small {
                        tabs(ui, v, mode, false);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().interact_size.y = 36.;
                        ui.spacing_mut().button_padding = vec2(if small { 7. } else { 11. }, 7.);
                        let button = if let Some(version) = update.available() {
                            let text = if small {
                                format!("↑ {version}")
                            } else {
                                format!("Новая {version}")
                            };
                            Button::new(RichText::new(text).font(bold(ui, 14.)).color(c.ink))
                                .fill(c.accent)
                                .stroke(Stroke::NONE)
                                .corner_radius(8)
                        } else {
                            let text = if small {
                                "Версия"
                            } else {
                                "Обновления"
                            };
                            Button::new(RichText::new(text).size(14.)).fill(Color32::TRANSPARENT)
                        };
                        if ui.add(button).on_hover_text("Обновления").clicked() {
                            self.panel = Dialog::Updates;
                            self.stats = Value::Null;
                        }
                        if theme_button(ui, wide) {
                            self.open_theme(&v.user["theme"]);
                        }
                        if matches!(mode, "spots" | "quests")
                            && !small
                            && controls::database(ui, &v.db.stamp, width < 1280.).clicked()
                        {
                            v.action = Action::Refresh;
                        }
                        clocks(ui, v.now);
                        if section {
                            let actions = actions_width(ui, v, page) + gap;
                            if small {
                                pair_tabs = ui.available_width() >= MIN_SEARCH
                                    && inner_width >= TABS_WIDTH + actions;
                                if pair_tabs {
                                    search(ui, &mut v.user["filters"], mode, ui.available_width());
                                }
                            } else if ui.available_width() >= actions + MIN_SEARCH {
                                section_search(ui, v, page);
                                inline = true;
                            }
                        } else if !compact && show_search {
                            search(ui, &mut v.user["filters"], mode, ui.available_width());
                        }
                    });
                });
                ui.spacing_mut().interact_size.y = 38.;
                if pair_tabs {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            section_actions(ui, v, page);
                            tabs(ui, v, mode, true);
                        });
                    });
                    inline = true;
                } else if small {
                    ui.horizontal(|ui| tabs(ui, v, mode, true));
                }
                if section && !inline {
                    ui.spacing_mut().item_spacing.x = 9.;
                    let rtl = egui::Layout::right_to_left(egui::Align::Center);
                    let min = actions_width(ui, v, page) + ui.spacing().item_spacing.x + MIN_SEARCH;
                    if ui.available_width() >= min {
                        ui.horizontal(|ui| ui.with_layout(rtl, |ui| section_search(ui, v, page)));
                    } else {
                        ui.horizontal(|ui| {
                            search(ui, &mut v.user["filters"], mode, ui.available_width())
                        });
                        let w = actions_width(ui, v, page);
                        ui.allocate_ui_with_layout(vec2(w, 38.), rtl, |ui| {
                            section_actions(ui, v, page)
                        });
                    }
                } else if !section && compact && show_search {
                    ui.horizontal(|ui| {
                        let refresh = small && mode == "spots";
                        let w = ui.available_width() - if refresh { 148. } else { 0. };
                        search(ui, &mut v.user["filters"], mode, w);
                        if refresh && controls::database(ui, &v.db.stamp, false).clicked() {
                            v.action = Action::Refresh;
                        }
                    });
                }
                if !waters
                    && !section
                    && !quests
                    && mode != "catch"
                    && navigation(ui, v, page, available)
                {
                    v.action = Action::Back;
                }
                let orders = if root && mode == "cafe" {
                    cafe::header(ui, v)
                } else {
                    cafe::Orders::default()
                };
                self.release_banner(ui, v, update);
                // Переносы уже известны. Рисуем один фон по всей высоте шапки.
                ui.painter().set(
                    background,
                    appearance::gradient_mesh(
                        ui.min_rect() + margin,
                        c.raised.gamma_multiply(0.42),
                        c.bg.gamma_multiply(0.36),
                    ),
                );
                orders
            })
            .inner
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
                            save = primary(ui, "Сохранить").clicked()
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
            if primary(ui, "Готово").clicked() {
                close = true;
            }
        });
        if close || response.should_close() {
            self.back();
        }
    }
}
