//! До сохранения записи оригинал доступен только в памяти редактора.
use super::{Action, View, colors, journal_photos};
use crate::ui::Images;
use anyhow::{Context, Result, ensure};
use egui::{Align2, CursorIcon, FontId, Sense, Stroke, StrokeKind, Ui, Vec2};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};

type Loaded = (String, Vec<u8>);

enum Source {
    File(PathBuf),
    Clipboard,
}

#[test]
fn clipboard_preserves_colors_and_alpha() {
    let rgba = [51, 107, 39, 255, 195, 91, 56, 128];
    let data = png(arboard::ImageData {
        width: 2,
        height: 1,
        bytes: (&rgba[..]).into(),
    })
    .unwrap();
    journal_photos::validate(&data).unwrap();
    assert_eq!(
        image::load_from_memory(&data).unwrap().to_rgba8().as_raw(),
        &rgba
    );
}

fn png(image: arboard::ImageData<'_>) -> Result<Vec<u8>> {
    let (w, h) = (image.width, image.height);
    ensure!(
        w > 0 && h > 0 && w <= 16384 && h <= 16384 && w * h <= 32_000_000,
        "Допустимы фото до 32 Мп"
    );
    ensure!(image.bytes.len() == w * h * 4, "Неверный размер снимка");
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes).write_image(
        &image.bytes,
        w as u32,
        h as u32,
        ExtendedColorType::Rgba8,
    )?;
    Ok(bytes)
}

impl Source {
    fn read(self) -> Result<Loaded> {
        let bytes = match self {
            Self::File(path) => {
                let file = File::open(path).context("Не удалось открыть выбранный файл")?;
                let mut bytes = Vec::new();
                file.take(journal_photos::MAX_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .context("Не удалось прочитать фото")?;
                bytes
            }
            Self::Clipboard => {
                let image = arboard::Clipboard::new()
                    .context("Буфер обмена недоступен")?
                    .get_image()
                    .context("В буфере обмена нет изображения")?;
                png(image)?
            }
        };
        journal_photos::validate(&bytes)?;
        Ok((journal_photos::id(&bytes), bytes))
    }
}

#[derive(Default)]
pub(super) struct Attachment {
    pending: Option<Arc<Vec<u8>>>,
    task: Option<mpsc::Receiver<Result<Loaded>>>,
    pub(super) error: Option<String>,
}

impl Attachment {
    pub(super) fn loading(&self) -> bool {
        self.task.is_some()
    }

    fn start(&mut self, ctx: egui::Context, source: Source) {
        let (send, receive) = mpsc::channel();
        self.task = Some(receive);
        self.error = None;
        std::thread::spawn(move || {
            let _ = send.send(source.read());
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, images: &mut Images, id: &mut String) {
        let Some(task) = &self.task else { return };
        match task.try_recv() {
            Ok(Ok((key, bytes))) => {
                let data = Arc::new(bytes);
                images.stage_photo(&key, &data);
                *id = key;
                self.pending = Some(data);
            }
            Ok(Err(e)) => self.error = Some(e.to_string()),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.error = Some("Не удалось загрузить фото".into())
            }
            Err(mpsc::TryRecvError::Empty) => return,
        }
        self.task = None;
    }

    pub(super) fn save(&mut self, dir: &Path, id: &str) -> bool {
        if self.loading() {
            return false;
        }
        if let Some(data) = &self.pending
            && !matches!(journal_photos::store_validated(dir, data), Ok(key) if key == id)
        {
            self.error = Some("Не удалось сохранить фото. Проверьте свободное место.".into());
            return false;
        }
        true
    }

    pub(super) fn show(&mut self, ui: &mut Ui, v: &mut View, id: &mut String) {
        self.poll(v.images, id);
        ui.separator();
        let mut next = None;
        if ui.is_enabled() && !self.loading() {
            ui.input(|i| match &i.raw.dropped_files[..] {
                [] => {}
                [file] => next = file.path.clone().map(Source::File),
                _ => self.error = Some("Выберите одно фото для рыбалки".into()),
            });
        }
        let mut remove = false;
        let controls = |ui: &mut Ui| {
            if self.loading() {
                ui.spinner();
                ui.label("Проверяем фото…");
                return;
            }
            let button = if id.is_empty() {
                "+ Прикрепить фото"
            } else {
                "Заменить фото"
            };
            if ui.button(button).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Фото рыбалки")
                    .add_filter("Фотографии", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
            {
                next = Some(Source::File(path));
            }
            if ui.button("Вставить из буфера").clicked() {
                next = Some(Source::Clipboard);
            }
            remove = !id.is_empty() && ui.link("Убрать фото").clicked();
        };
        if id.is_empty() {
            ui.horizontal_wrapped(controls);
            ui.colored_label(
                colors(ui).muted,
                egui::RichText::new("Можно перетащить в окно JPG, PNG или WebP до 32 МиБ и 32 Мп.")
                    .small(),
            );
        } else {
            ui.horizontal_top(|ui| {
                let width = if ui.available_width() < 610. {
                    124.
                } else {
                    176.
                };
                preview(ui, v.images, id, &mut v.action, egui::vec2(width, 98.));
                ui.vertical(|ui| {
                    if ui.available_width() > 425. {
                        ui.add_space(10.);
                        ui.label(
                            egui::RichText::new("Фото рыбалки").font(super::super::bold(ui, 16.)),
                        );
                    }
                    ui.horizontal_wrapped(controls);
                });
            });
        }
        if remove {
            id.clear();
            self.pending = None;
            self.error = None;
        } else if let Some(source) = next {
            self.start(ui.ctx().clone(), source);
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn preview(ui: &mut Ui, images: &mut Images, id: &str, action: &mut Action, size: Vec2) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let key = format!("/journal/{id}");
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
        *action = Action::JournalPhoto(key);
    }
}
