//! Временный выбор фотографий. До подтверждения ни один файл не попадает
//! в журнал, в общий кэш изображений или на диск.
use super::{attachment, card, chrome, colors, journal_photos};
use anyhow::Result;
use egui::{
    Align2, ColorImage, Context, FontId, Modal, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, vec2,
};
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

mod system;

pub(super) enum Decision {
    Wait,
    Cancel,
    Refresh,
    Add,
}

#[derive(Clone, Copy)]
enum Origin {
    Current,
    History,
    File,
}

struct Photo {
    key: String,
    bytes: Vec<u8>,
    texture: TextureHandle,
    caption: String,
    selected: bool,
}

#[derive(Default)]
struct Report {
    history: Option<&'static str>,
    failed: usize,
    attached: usize,
    full: bool,
}

enum Message {
    Photo(Photo),
    Done(Report),
}

struct Batch {
    ctx: Context,
    send: mpsc::SyncSender<Message>,
    cancel: Arc<AtomicBool>,
    attached: HashSet<String>,
    seen: HashSet<String>,
    report: Report,
    used: usize,
}

impl Batch {
    fn closed(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn push(&mut self, data: Result<Vec<u8>>, origin: Origin) {
        let Ok(bytes) = data else {
            self.report.failed += 1;
            return;
        };
        let key = journal_photos::id(&bytes);
        if !self.seen.insert(key.clone()) {
            return;
        }
        if self.attached.contains(&key) {
            self.report.attached += 1;
            return;
        }
        if bytes.len() > journal_photos::MAX_BYTES {
            self.report.failed += 1;
            return;
        }
        if self.used + bytes.len() > attachment::DRAFT_LIMIT {
            self.report.full = true;
            return;
        }
        let Ok(image) = journal_photos::decode(&bytes) else {
            self.report.failed += 1;
            return;
        };
        let label = match origin {
            Origin::Current => "Сейчас",
            Origin::History => "История",
            Origin::File => "Файл",
        };
        let caption = format!("{label} · {} × {}", image.width(), image.height());
        let thumb = if image.width() <= 360 && image.height() <= 236 {
            image.into_rgba8()
        } else {
            image.thumbnail(360, 236).into_rgba8()
        };
        let pixels = ColorImage::from_rgba_unmultiplied(
            [thumb.width() as usize, thumb.height() as usize],
            &thumb,
        );
        if self.closed() {
            return;
        }
        let texture =
            self.ctx
                .load_texture("journal-clipboard", pixels, egui::TextureOptions::LINEAR);
        self.used += bytes.len();
        let photo = Photo {
            key,
            bytes,
            texture,
            caption,
            selected: false,
        };
        if self.send.send(Message::Photo(photo)).is_ok() {
            self.ctx.request_repaint();
        }
    }
}

pub(super) struct Picker {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Message>,
    photos: Vec<Photo>,
    report: Option<Report>,
    all: bool,
}

impl Drop for Picker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Picker {
    pub(super) fn open(ctx: &Context, attached: &[String]) -> Self {
        #[cfg(test)]
        if let Some(files) = ctx.data_mut(|d| d.remove_temp::<Vec<String>>("fixture-photos".into()))
        {
            return Self::start(ctx, attached, move |batch| {
                for (i, file) in files.iter().enumerate() {
                    let origin = if i == 0 {
                        Origin::Current
                    } else {
                        Origin::History
                    };
                    batch.push(Ok(crate::web(file).unwrap().to_vec()), origin);
                }
            });
        }
        Self::start(ctx, attached, system::scan)
    }

    fn start(
        ctx: &Context,
        attached: &[String],
        scan: impl FnOnce(&mut Batch) + Send + 'static,
    ) -> Self {
        let (send, rx) = mpsc::sync_channel(3);
        let cancel = Arc::new(AtomicBool::new(false));
        let mut batch = Batch {
            ctx: ctx.clone(),
            send,
            cancel: cancel.clone(),
            attached: attached.iter().cloned().collect(),
            seen: HashSet::new(),
            report: Report::default(),
            used: 0,
        };
        std::thread::spawn(move || {
            scan(&mut batch);
            let _ = batch.send.send(Message::Done(batch.report));
            batch.ctx.request_repaint();
        });
        Self {
            cancel,
            rx,
            photos: Vec::new(),
            report: None,
            all: false,
        }
    }

    fn poll(&mut self) {
        while self.report.is_none() {
            match self.rx.try_recv() {
                Ok(Message::Photo(mut p)) => {
                    p.selected = self.all;
                    self.photos.push(p);
                }
                Ok(Message::Done(report)) => self.report = Some(report),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.report = Some(Report {
                        history: Some("Не удалось прочитать буфер. Нажмите «Обновить»."),
                        ..Default::default()
                    })
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
    }

    fn selected_bytes(&self) -> usize {
        self.photos
            .iter()
            .filter(|p| p.selected)
            .map(|p| p.bytes.len())
            .sum()
    }

    fn select_all(&mut self, on: bool) {
        self.all = on;
        for photo in &mut self.photos {
            photo.selected = on;
        }
    }

    pub(super) fn selected(mut self) -> Vec<(String, Vec<u8>)> {
        self.photos
            .drain(..)
            .filter(|p| p.selected)
            .map(|p| (p.key, p.bytes))
            .collect()
    }

    fn grid(&mut self, ui: &mut Ui) {
        let gap = 10.;
        let columns = ((ui.available_width() + gap) / 182.).floor().clamp(2., 4.) as usize;
        let width = ((ui.available_width() - 8. + gap) / columns as f32 - gap).floor();
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in self.photos.chunks_mut(columns) {
            ui.horizontal(|ui| {
                for photo in row {
                    if tile(ui, photo, width) {
                        self.all = false;
                    }
                }
            });
        }
    }

    pub(super) fn show(&mut self, ui: &Ui, left: usize) -> Decision {
        self.poll();
        let mut decision = Decision::Wait;
        let screen = ui.ctx().screen_rect().size();
        let width = (screen.x - 62.).clamp(245., 784.);
        let c = colors(ui);
        let picker = Modal::new("journal-clipboard".into()).frame(card(ui).inner_margin(18));
        let content = |ui: &mut Ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.heading("Фото из буфера");
                if self.report.is_none() {
                    ui.spinner();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Обновить").clicked() {
                        decision = Decision::Refresh;
                    }
                });
            });
            let total = self.photos.len();
            let count = self.photos.iter().filter(|p| p.selected).count();
            let all = self.all || total > 0 && count == total && self.report.is_some();
            ui.horizontal_wrapped(|ui| {
                let toggle = if all {
                    "Снять выделение"
                } else {
                    "Выбрать все"
                };
                if ui
                    .add_enabled(
                        total > 0 || self.report.is_none(),
                        egui::Button::new(toggle),
                    )
                    .clicked()
                {
                    self.select_all(!all);
                }
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
                    self.select_all(true);
                }
                ui.colored_label(
                    c.muted,
                    format!(
                        "Выбрано {} из {total}",
                        self.photos.iter().filter(|p| p.selected).count()
                    ),
                );
            });
            let bytes = self.selected_bytes();
            let mut notices = Vec::new();
            if let Some(report) = &self.report {
                if let Some(message) = report.history {
                    notices.push(message.to_owned());
                }
                if report.attached > 0 {
                    notices.push(format!("Уже в записи · {}", report.attached));
                }
                if report.failed > 0 {
                    notices.push(format!("Не удалось открыть · {}", report.failed));
                }
                if report.full {
                    notices.push("Показано до 256 МиБ. Добавьте часть снимков, сохраните запись и откройте буфер ещё раз.".into());
                }
            }
            if bytes > left {
                notices.push("Выбрано больше, чем помещается в черновик. Сохраните запись и добавьте остальные фото позже.".into());
            }
            let notice = notices.join("   ");
            if !notice.is_empty() {
                ui.colored_label(c.muted, RichText::new(&notice).small());
            }
            ui.separator();
            let height =
                (screen.y - 235. - if notice.is_empty() { 0. } else { 72. }).clamp(105., 506.);
            let grid = ScrollArea::vertical()
                .id_salt("clipboard-grid")
                .max_height(height)
                .auto_shrink([false, false]);
            grid.show(ui, |ui| {
                if total > 0 {
                    self.grid(ui);
                } else {
                    ui.add_space(height*0.22);
                    ui.vertical_centered(|ui| {
                        if self.report.is_none(){
                            ui.label("Ищем фотографии…");
                        }else{
                            ui.strong("Нет новых фотографий");
                            let hint="Скопируйте изображение или несколько файлов JPG, PNG, WebP и нажмите «Обновить».";
                            ui.colored_label(c.muted,hint);
                        }
                    });
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Отмена").clicked() {
                    decision = Decision::Cancel;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let selected = self.photos.iter().filter(|p| p.selected).count();
                    ui.add_enabled_ui(
                        selected > 0
                            && self.selected_bytes() <= left
                            && (!self.all || self.report.is_some()),
                        |ui| {
                            if chrome::primary(ui, &format!("Добавить · {selected}")).clicked()
                            {
                                decision = Decision::Add;
                            }
                        },
                    );
                });
            });
        };
        let modal = picker.show(ui.ctx(), content);
        if modal.backdrop_response.clicked() {
            Decision::Cancel
        } else {
            decision
        }
    }
}

fn tile(ui: &mut Ui, photo: &mut Photo, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, width * 0.62 + 32.), Sense::click());
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let changed = response.clicked();
    if changed {
        photo.selected = !photo.selected;
    }
    let c = colors(ui);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    p.rect_filled(rect, 8, if photo.selected { c.raised } else { c.bg });
    let area = Rect::from_min_max(rect.min + vec2(5., 5.), rect.max - vec2(5., 29.));
    let size = photo.texture.size_vec2();
    let scale = (area.width() / size.x).min(area.height() / size.y);
    p.image(
        photo.texture.id(),
        Rect::from_center_size(area.center(), size * scale),
        crate::ui::images::UV,
        egui::Color32::WHITE,
    );
    let line = if photo.selected || response.hovered() || response.has_focus() {
        c.accent
    } else {
        c.line
    };
    p.rect_stroke(
        rect,
        8,
        Stroke::new(if photo.selected { 2_f32 } else { 1_f32 }, line),
        StrokeKind::Inside,
    );
    let check = Rect::from_center_size(rect.left_top() + vec2(19., 19.), vec2(22., 22.));
    p.rect_filled(check, 6, if photo.selected { c.accent } else { c.bg });
    p.rect_stroke(
        check,
        6,
        Stroke::new(1.5_f32, if photo.selected { c.accent } else { c.text }),
        StrokeKind::Inside,
    );
    if photo.selected {
        let at = check.center();
        p.add(egui::Shape::line(
            vec![at + vec2(-5., 0.), at + vec2(-1., 4.), at + vec2(6., -4.)],
            Stroke::new(2.5_f32, c.bg),
        ));
    }
    p.text(
        rect.center_bottom() - vec2(0., 15.),
        Align2::CENTER_CENTER,
        &photo.caption,
        FontId::proportional(13.),
        if photo.selected { c.accent } else { c.text },
    );
    changed
}
