//! Просмотр полного исходного кадра с привязкой к физическим пикселям.

use super::{Action, View, colors, images::UV};
use egui::{
    Align2, Color32, CursorIcon, FontId, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};

#[derive(Default)]
pub(super) struct Gallery {
    key: String,
    zoom: Zoom,
}

struct Zoom {
    scale: f32,
    pan: Vec2,
    native: bool,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            scale: 1.0,
            pan: Vec2::ZERO,
            native: false,
        }
    }
}

impl Zoom {
    fn active(&self) -> bool {
        self.native || self.scale > 1.0
    }

    fn set(&mut self, scale: f32, anchor: Vec2, native: bool) {
        let scale = if native { scale } else { scale.clamp(1.0, 5.0) };
        if !native && scale <= 1.0 {
            *self = Self::default();
            return;
        }
        // Относительное положение точки под курсором не меняется.
        self.pan = anchor + (self.pan - anchor) * (scale / self.scale);
        self.scale = scale;
        self.native = native;
    }

    fn destination(&mut self, frame: Rect, natural: Vec2, ppp: f32) -> Rect {
        let actual = natural / ppp;
        let fit = (frame.width() / actual.x)
            .min(frame.height() / actual.y)
            .min(1.0);
        if self.native {
            self.set(fit.recip(), Vec2::ZERO, true);
        }
        let size = if self.native {
            actual
        } else {
            actual * (fit * self.scale)
        };
        let limit = (size - frame.size()).max(Vec2::ZERO) * 0.5;
        self.pan = self.pan.clamp(-limit, limit);
        let corner = frame.center() + self.pan - size * 0.5;
        let aligned = pos2(
            (corner.x * ppp).round() / ppp,
            (corner.y * ppp).round() / ppp,
        );
        Rect::from_min_size(aligned, size)
    }
}

impl Gallery {
    pub fn back(&mut self) -> bool {
        let active = self.zoom.active();
        self.zoom = Zoom::default();
        active
    }

    pub fn show(&mut self, ui: &mut Ui, v: &mut View, media: &[String], index: &mut usize) {
        if media.is_empty() {
            v.action = Action::Back;
            return;
        }
        *index = (*index).min(media.len() - 1);
        let key = &media[*index];
        if &self.key != key {
            self.zoom = Zoom::default();
            self.key.clone_from(key);
        }
        let source = v.images.texture(ui.ctx(), key, 0);
        let mut step = 0;
        if ui.input(|i| !i.modifiers.alt && i.key_pressed(Key::ArrowLeft)) {
            step = -1;
        }
        if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
            step = 1;
        }
        let mut native = false;
        let mut factor = 1.0;
        let wide = ui.available_width() > 760.0;
        ui.add_space(7.);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(9.);
            if ui.button("Закрыть").clicked() {
                self.back();
                v.action = Action::Back;
            }
            ui.separator();
            if media.len() > 1 && ui.button("←").on_hover_text("Предыдущий кадр").clicked()
            {
                step = -1;
            }
            ui.label(
                RichText::new(format!("{} / {}", *index + 1, media.len()))
                    .color(colors(ui).text)
                    .strong(),
            );
            if media.len() > 1 && ui.button("→").on_hover_text("Следующий кадр").clicked()
            {
                step = 1;
            }
            ui.separator();
            if ui.button("−").clicked() {
                factor = 0.8;
            }
            if ui.button("+").clicked() {
                factor = 1.25;
            }
            if ui
                .selectable_label(!self.zoom.active(), "Вписать")
                .clicked()
            {
                self.back();
            }
            let original = v.images.original_size_available(key);
            native = ui
                .add_enabled(
                    original,
                    egui::Button::new("1:1").selected(self.zoom.native),
                )
                .on_hover_text("Один пиксель снимка на один пиксель монитора")
                .on_disabled_hover_text("Для этого кадра исходное разрешение недоступно")
                .clicked();
            if let Some((_, size)) = source {
                ui.label(
                    RichText::new(format!("{} × {}", size.x as u32, size.y as u32))
                        .color(colors(ui).muted),
                );
                if !original {
                    ui.label(RichText::new("Предел видеокарты или памяти").color(colors(ui).muted));
                }
            }
            if wide && ui.available_width() > 305.0 {
                ui.label(RichText::new("Ctrl + колесо меняет масштаб").color(colors(ui).muted));
            }
        });
        let strip = if media.len() > 1 && ui.available_height() > 240.0 {
            86.0
        } else {
            0.0
        };
        let size = vec2(
            ui.available_width(),
            (ui.available_height() - strip).max(1.0),
        );
        let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let frame = response.rect;
        painter.rect_filled(frame, 8.0, Color32::from_rgb(3, 10, 16));
        let ppp = ui.ctx().pixels_per_point();
        let pointer = response.hover_pos();
        let (wheel, ctrl) = ui.input(|i| (i.raw_scroll_delta, i.modifiers.ctrl));
        if pointer.is_some() && !ctrl && !self.zoom.active() && wheel.y != 0.0 {
            step = if wheel.y < 0.0 { 1 } else { -1 };
        }
        if let Some((texture, natural)) = source {
            let initial = self.zoom.destination(frame, natural, ppp);
            if native {
                if self.zoom.native {
                    self.back();
                } else {
                    self.zoom.set(
                        natural.x / ppp / initial.width() * self.zoom.scale,
                        Vec2::ZERO,
                        true,
                    );
                }
            }
            if factor != 1.0 {
                self.zoom.set(self.zoom.scale * factor, Vec2::ZERO, false);
            }
            if let Some(pos) = pointer {
                if ctrl && wheel.y != 0.0 {
                    let k = if wheel.y > 0.0 { 1.25 } else { 0.8 };
                    self.zoom
                        .set(self.zoom.scale * k, pos - frame.center(), false);
                } else if self.zoom.active() {
                    self.zoom.pan += wheel;
                }
                if response.clicked() {
                    if !initial.contains(pos) {
                        self.back();
                        v.action = Action::Back;
                    } else if !self.back() {
                        self.zoom.set(2.0, pos - frame.center(), false);
                    }
                }
            }
            if self.zoom.active() {
                self.zoom.pan += response.drag_delta();
            }
            let dest = self.zoom.destination(frame, natural, ppp);
            painter.image(texture, dest, UV, Color32::WHITE);
            response.on_hover_cursor(if self.zoom.active() {
                CursorIcon::Grab
            } else {
                CursorIcon::ZoomIn
            });
            if self.zoom.active() && frame.width() > 260.0 {
                let text = format!("{:.0} %", 100.0 * dest.width() * ppp / natural.x);
                let label = Rect::from_min_size(frame.min + Vec2::splat(10.0), vec2(80.0, 28.0));
                painter.rect_filled(label, 8.0, colors(ui).bg.gamma_multiply(0.9));
                painter.text(
                    label.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(14.0),
                    colors(ui).text,
                );
            }
        } else {
            let status = if v.images.failed(key) {
                "Снимок недоступен"
            } else {
                "Загружаем снимок…"
            };
            painter.text(
                frame.center(),
                Align2::CENTER_CENTER,
                status,
                FontId::proportional(17.0),
                colors(ui).muted,
            );
        }

        let mut next = (*index as isize + step).rem_euclid(media.len() as isize) as usize;
        if strip > 0.0 {
            let strip_width = media.len() as f32 * (112. + ui.spacing().item_spacing.x)
                - ui.spacing().item_spacing.x;
            let inset = ((ui.available_width() - strip_width) * 0.5).max(0.);
            egui::ScrollArea::horizontal()
                .id_salt(("photos", v.page))
                .max_height(strip - 6.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(inset);
                        for (n, item) in media.iter().enumerate() {
                            let (rect, response) =
                                ui.allocate_exact_size(vec2(112.0, 68.0), Sense::click());
                            let selected = n == *index;
                            if ui.is_rect_visible(rect) {
                                ui.painter().rect_filled(rect, 6.0, colors(ui).panel);
                                v.images.draw(ui, item, rect.shrink(3.0), true);
                                if selected || response.hovered() {
                                    ui.painter().rect_stroke(
                                        rect,
                                        6.0,
                                        Stroke::new(
                                            2.0_f32,
                                            if selected {
                                                colors(ui).accent
                                            } else {
                                                colors(ui).text
                                            },
                                        ),
                                        StrokeKind::Inside,
                                    );
                                }
                            }
                            if next != *index && n == next {
                                response.scroll_to_me(Some(egui::Align::Center));
                            }
                            if response.clicked() {
                                next = n;
                            }
                        }
                    });
                });
        }
        if *index != next {
            *index = next;
            self.back();
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cyrillic_metrics_at_desktop_dpi() {
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx);
        let line = "Вписать снимок в окно";
        let mut baseline = None::<f32>;
        for dpi in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let mut input = egui::RawInput::default();
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(dpi);
            let _output = ctx.run(input, |ctx| {
                let font = egui::TextStyle::Button.resolve(&ctx.style());
                ctx.fonts(|fonts| {
                    assert_eq!(fonts.pixels_per_point(), dpi);
                    assert!(fonts.has_glyphs(&font, line));
                    assert!(fonts.glyph_width(&font, 'Ш') > fonts.glyph_width(&font, 'г'));
                    let width = fonts
                        .layout_no_wrap(line.to_owned(), font, Color32::WHITE)
                        .size()
                        .x;
                    let normal = baseline.get_or_insert(width);
                    assert!(
                        (width / *normal - 1.0).abs() < 0.08,
                        "dpi {dpi}, width {width}, 100% {normal}"
                    );
                });
            });
        }
    }

    #[test]
    fn exact_pixel_grid_at_fractional_scaling_and_odd_sizes() {
        let frame = Rect::from_min_size(pos2(0.7, 1.3), vec2(907.0, 511.0));
        let actual = vec2(1921.0, 1081.0);
        let mut zoom = Zoom::default();
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
            zoom.native = true;
            zoom.pan = vec2(57.7, -23.9);
            let rect = zoom.destination(frame, actual, ppp);
            assert!((rect.size() * ppp - actual).length() < 0.001);
            for c in [rect.min.x, rect.min.y] {
                assert!((c * ppp - (c * ppp).round()).abs() < 0.001);
            }
        }
    }

    #[test]
    fn anchored_click_zoom_limits_and_back() {
        let mut gallery = Gallery::default();
        let focus = vec2(-101.0, 56.0);
        gallery.zoom.set(2.0, focus, false);
        assert_eq!((focus - gallery.zoom.pan) / gallery.zoom.scale, focus);
        gallery.zoom.set(7.0, focus, false);
        assert_eq!(gallery.zoom.scale, 5.0);
        assert!(gallery.back());
        assert!(!gallery.back());
    }
}
