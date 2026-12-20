//! До сохранения записи оригинал доступен только в памяти редактора.
use super::clipboard::{Decision, Picker};
use super::{Action, View, colors, journal_photos};
use crate::ui::Images;
use anyhow::{Context, Result};
use egui::{Align2, CursorIcon, FontId, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};

type Loaded = (String, Vec<u8>);

pub(super) const DRAFT_LIMIT: usize = 256 << 20;
pub(super) fn file_bytes(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path).context("Не удалось открыть выбранный файл")?;
    let mut bytes = Vec::new();
    file.take(journal_photos::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .context("Не удалось прочитать фото")?;
    Ok(bytes)
}
fn load_file(path: &Path) -> Result<Loaded> {
    let bytes = file_bytes(path)?;
    journal_photos::validate(&bytes)?;
    Ok((journal_photos::id(&bytes), bytes))
}

#[derive(Default)]
pub(super) struct Attachment {
    pending: std::collections::HashMap<String, Arc<Vec<u8>>>,
    task: Option<mpsc::Receiver<Result<Loaded>>>,
    picker: Option<Picker>,
    replace: Option<usize>,
    pub(super) error: Option<String>,
}

impl Attachment {
    pub(super) fn close_picker(&mut self) -> bool {
        self.picker.take().is_some()
    }

    pub(super) fn show_picker(
        &mut self,
        ui: &Ui,
        images: &mut Images,
        ids: &mut Vec<String>,
    ) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };
        let left = DRAFT_LIMIT.saturating_sub(self.pending.values().map(|b| b.len()).sum());
        match picker.show(ui, left) {
            Decision::Wait => {}
            Decision::Cancel => self.picker = None,
            Decision::Refresh => self.picker = Some(Picker::open(ui.ctx(), ids)),
            Decision::Add => {
                for (key, bytes) in self.picker.take().unwrap().selected() {
                    let data = Arc::new(bytes);
                    images.stage_photo(&key, &data);
                    self.pending.insert(key.clone(), data);
                    ids.push(key);
                }
            }
        }
        true
    }

    pub(super) fn loading(&self) -> bool {
        self.task.is_some() || self.picker.is_some()
    }

    fn start(&mut self, ctx: egui::Context, sources: Vec<PathBuf>, replace: Option<usize>) {
        let (send, receive) = mpsc::sync_channel(1);
        self.task = Some(receive);
        self.replace = replace;
        self.error = None;
        std::thread::spawn(move || {
            for source in sources {
                if send.send(load_file(&source)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            drop(send);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, images: &mut Images, ids: &mut Vec<String>) {
        let Some(task) = &self.task else { return };
        loop {
            match task.try_recv() {
                Ok(Ok((key, bytes))) => {
                    if ids.contains(&key) {
                        self.error = Some("Повторное фото пропущено".into());
                        continue;
                    }
                    // Ограничиваем память только для ещё не сохранённых оригиналов.
                    let old = self.replace.and_then(|i| ids.get(i));
                    let used: usize = self
                        .pending
                        .iter()
                        .filter(|(k, _)| Some(*k) != old)
                        .map(|(_, data)| data.len())
                        .sum();
                    if used + bytes.len() > DRAFT_LIMIT {
                        self.error = Some("Новые фото занимают больше 256 МиБ. Сохраните запись и добавьте остальные.".into());
                        self.task = None;
                        return;
                    }
                    if let Some(i) = self.replace.take() {
                        self.pending.remove(&ids[i]);
                        ids[i] = key.clone();
                    } else {
                        ids.push(key.clone());
                    }
                    let data = Arc::new(bytes);
                    images.stage_photo(&key, &data);
                    self.pending.insert(key, data);
                }
                Ok(Err(e)) => self.error = Some(e.to_string()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.task = None;
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => return,
            }
        }
    }

    pub(super) fn save(&mut self, dir: &Path, ids: &[String]) -> bool {
        if self.loading() {
            return false;
        }
        for id in ids {
            if let Some(data) = self.pending.get(id)
                && !matches!(journal_photos::store_validated(dir, data), Ok(key) if &key == id)
            {
                self.error = Some("Не удалось сохранить фото. Проверьте свободное место.".into());
                return false;
            }
        }
        true
    }

    pub(super) fn show(&mut self, ui: &mut Ui, v: &mut View, ids: &mut Vec<String>) {
        self.poll(v.images, ids);
        ui.separator();
        let mut next = Vec::new();
        let mut replace = None;
        let mut remove = None;
        let dialog = || {
            rfd::FileDialog::new()
                .set_title("Фото рыбалки")
                .add_filter("Фотографии", &["png", "jpg", "jpeg", "webp"])
        };
        let busy = self.loading();
        if ui.is_enabled() && !busy {
            ui.input(|i| next.extend(i.raw.dropped_files.iter().filter_map(|f| f.path.clone())));
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Фото рыбалки · {}", ids.len()));
            if busy {
                ui.spinner();
                ui.label("Проверяем фото…");
            } else {
                if ui.button("+ Добавить фото").clicked()
                    && let Some(paths) = dialog().pick_files()
                {
                    next.extend(paths);
                }
                if ui.button("Вставить из буфера").clicked() {
                    self.error = None;
                    self.picker = Some(Picker::open(ui.ctx(), ids));
                    ui.ctx().request_repaint();
                }
            }
        });
        if ids.is_empty() {
            ui.colored_label(colors(ui).muted,egui::RichText::new(
                "Перетащите один или несколько файлов JPG, PNG или WebP. До 32 МиБ и 32 Мп на снимок."
            ).small());
        } else {
            egui::ScrollArea::horizontal()
                .id_salt("draft-photos")
                .max_height(142.)
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        for (i, key) in ids.iter().enumerate() {
                            ui.push_id(key, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(176.);
                                    preview(
                                        ui,
                                        v.images,
                                        ids,
                                        i,
                                        &mut v.action,
                                        egui::vec2(176., 96.),
                                    );
                                    ui.add_enabled_ui(!busy, |ui| {
                                        ui.horizontal(|ui| {
                                            if ui.small_button("Заменить").clicked()
                                                && let Some(path) = dialog().pick_file()
                                            {
                                                replace = Some(i);
                                                next = vec![path];
                                            }
                                            if ui.link("Убрать фото").clicked() {
                                                remove = Some(i);
                                            }
                                        });
                                    });
                                });
                            });
                        }
                    });
                });
        }
        if let Some(i) = remove {
            self.pending.remove(&ids.remove(i));
            self.error = None;
        } else if !next.is_empty() && self.picker.is_none() {
            self.start(ui.ctx().clone(), next, replace);
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn album(ui: &mut Ui, images: &mut Images, ids: &[String], action: &mut Action) {
    let width = ui.available_width();
    match ids.len() {
        0 => {}
        1 => preview(
            ui,
            images,
            ids,
            0,
            action,
            egui::vec2(width, (width * 0.56).clamp(142., 260.)),
        ),
        n => {
            ui.colored_label(colors(ui).muted, format!("Фото рыбалки · {n}"));
            let count = ((width / 164.) as usize).max(2).min(n);
            let w = ((width + ui.spacing().item_spacing.x) / count as f32
                - ui.spacing().item_spacing.x)
                .floor();
            egui::ScrollArea::horizontal()
                .id_salt("album")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for i in 0..n {
                            preview(
                                ui,
                                images,
                                ids,
                                i,
                                action,
                                egui::vec2(w, (w * 0.65).clamp(92., 200.)),
                            );
                        }
                    });
                });
        }
    }
}

fn preview(
    ui: &mut Ui,
    images: &mut Images,
    ids: &[String],
    i: usize,
    action: &mut Action,
    size: Vec2,
) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let key = format!("/journal/{}", ids[i]);
    let c = colors(ui);
    ui.painter().rect_filled(rect, 8, c.bg);
    if !images.draw(ui, &key, rect.shrink(4.), false) {
        let message = if images.failed(&key) {
            "Фото недоступно"
        } else {
            "Загружаем фото…"
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            message,
            FontId::proportional(14.),
            c.muted,
        );
    }
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_stroke(rect, 8, Stroke::new(1_f32, c.accent), StrokeKind::Inside);
    }
    if response.on_hover_cursor(CursorIcon::ZoomIn).clicked() {
        *action = Action::JournalPhoto(ids.iter().map(|id| format!("/journal/{id}")).collect(), i);
    }
}
