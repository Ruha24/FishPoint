//! Пороги подарков и сумма очков всех заданий у каждой ветки различаются.
use super::*;
use egui::{Align2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, pos2};

#[derive(Default)]
pub(super) struct Pass {
    pub open: Option<(usize, usize)>,
    start: [Option<usize>; 2],
}

const ATLAS: &[u8] = include_bytes!("prizes.png");
const BLUE: Color32 = Color32::from_rgb(125, 207, 255);
const GAP: f32 = 8.;

fn texture(ctx: &Context) -> TextureHandle {
    let key = egui::Id::new("mmxxvii-rewards");
    if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        return handle;
    }
    let img = image::load_from_memory(ATLAS)
        .expect("MMXXVII")
        .into_rgba8();
    let data = egui::ColorImage::from_rgba_unmultiplied([512, 256], &img);
    let handle = ctx.load_texture("mmxxvii-rewards", data, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, handle.clone()));
    handle
}

// В атласе 8 × 4 ячейки. Отступ в полпикселя не даёт соседним
// предметам попасть на границу текстуры при дробном масштабе Windows.
fn icon(ui: &Ui, atlas: &TextureHandle, index: usize, rect: Rect) {
    let x = (index % 8) as f32 * 64.;
    let y = (index / 8) as f32 * 64.;
    let uv = Rect::from_min_max(
        pos2((x + 0.5) / 512., (y + 0.5) / 256.),
        pos2((x + 63.5) / 512., (y + 63.5) / 256.),
    );
    ui.painter().image(atlas.id(), rect, uv, Color32::WHITE);
}

fn bundle(ui: &Ui, atlas: &TextureHandle, gift: &Gift, area: Rect) {
    let n = gift.items.len();
    let cols = if n <= 2 || area.width() >= n as f32 * 46. {
        n
    } else {
        n.div_ceil(2)
    };
    let rows = n.div_ceil(cols);
    let step = (area.width() / cols as f32)
        .min(area.height() / rows as f32)
        .min(88.);
    for i in 0..n {
        let row = i / cols;
        let width = (n - row * cols).min(cols);
        let x = (i % cols) as f32 + 0.5 - width as f32 / 2.;
        let y = row as f32 + 0.5 - rows as f32 / 2.;
        let center = area.center() + vec2(x, y) * step;
        icon(
            ui,
            atlas,
            gift.first + i,
            Rect::from_center_size(center, egui::Vec2::splat(step - 3.)),
        );
    }
}

fn lane_name(i: usize) -> &'static str {
    if i == 1 {
        "Обычные"
    } else {
        "Экстра"
    }
}

struct Lane<'a> {
    book: &'a Book,
    atlas: &'a TextureHandle,
    points: usize,
    unlocked: usize,
    accent: Color32,
}

impl Lane<'_> {
    fn milestone(&self, ui: &mut Ui, index: usize, rect: Rect) -> bool {
        let gift = &self.book.gifts[index];
        let c = colors(ui);
        let done = index < self.unlocked;
        let next = index == self.unlocked;
        let resp = ui
            .interact(rect, ui.id().with(("prize", index)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let highlight = resp.hovered() || resp.has_focus();
        let tone = if done {
            DONE_TEXT
        } else if next {
            self.accent
        } else {
            c.muted
        };
        let fill = if done {
            DONE_BG
        } else if next {
            c.raised.lerp_to_gamma(self.accent, 0.12)
        } else {
            c.raised
        };
        let line = if highlight {
            c.text
        } else if done {
            DONE_BORDER
        } else if next {
            self.accent
        } else {
            c.line
        };
        let p = ui.painter();
        let center = rect.center().x;
        let node = pos2(center, rect.top() + 9.);
        let tile = Rect::from_min_max(rect.min + vec2(0., 24.), rect.max);
        p.circle_filled(node, 8., if done { DONE_BORDER } else { c.panel });
        p.circle_stroke(node, if next { 8. } else { 6. }, Stroke::new(2_f32, tone));
        if done {
            p.line_segment(
                [node + vec2(-3.5, 0.), node + vec2(-1., 2.5)],
                Stroke::new(1.7_f32, Color32::WHITE),
            );
            p.line_segment(
                [node + vec2(-1., 2.5), node + vec2(4., -2.5)],
                Stroke::new(1.7_f32, Color32::WHITE),
            );
        } else if next {
            p.circle_filled(node, 3.8, tone);
        }
        p.rect(
            tile,
            10,
            if highlight {
                fill.lerp_to_gamma(c.text, 0.06)
            } else {
                fill
            },
            Stroke::new(if next || highlight { 2_f32 } else { 1_f32 }, line),
            StrokeKind::Inside,
        );
        p.text(
            tile.center_top() + vec2(0., 18.),
            Align2::CENTER_CENTER,
            format!("{} очк.", gift.points),
            bold(ui, 16.),
            if next || done { tone } else { c.text },
        );
        let area = Rect::from_min_max(tile.min + vec2(6., 33.), tile.max - vec2(6., 66.));
        bundle(ui, self.atlas, gift, area);
        let mut job = egui::text::LayoutJob::simple(
            gift.name.clone(),
            bold(ui, 14.),
            c.text,
            tile.width() - 10.,
        );
        job.wrap.max_rows = 2;
        job.wrap.overflow_character = Some('…');
        job.halign = egui::Align::Center;
        let text = p.layout_job(job);
        let y = tile.bottom() - 45. - text.size().y / 2.;
        p.galley(pos2(center, y), text, c.text);
        let status = if done {
            "Открыто".into()
        } else {
            format!("Ещё {} очк.", gift.points - self.points)
        };
        p.text(
            tile.center_bottom() - vec2(0., 15.),
            Align2::CENTER_CENTER,
            &status,
            bold(ui, 13.),
            tone,
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("{} · {status}", gift.name),
            )
        });
        resp.on_hover_text(gift.items.join("\n")).clicked()
    }

    fn draw(&self, ui: &mut Ui, branch: usize, start: &mut Option<usize>) -> Option<usize> {
        let c = colors(ui);
        let count = self.book.gifts.len();
        let target = self.book.maximum();
        let width = ui.available_width();
        let visible = (((width + GAP) / 109.).floor() as usize).clamp(1, count);
        let pos = start.get_or_insert_with(|| self.unlocked.saturating_sub(1));
        *pos = (*pos).min(count - visible);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(lane_name(branch))
                    .font(bold(ui, 20.))
                    .color(self.accent),
            );
            ui.label(RichText::new(format!("{} / {target} очк.", self.points)).font(bold(ui, 16.)));
            if width > 590. {
                ui.colored_label(c.muted, format!("Открыто {} из {count}", self.unlocked));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if visible < count {
                    if ui
                        .add_enabled(*pos + visible < count, egui::Button::new("→"))
                        .on_hover_text("Следующие награды")
                        .clicked()
                    {
                        *pos = (*pos + visible).min(count - visible);
                    }
                    ui.label(format!("{}–{} / {count}", *pos + 1, *pos + visible));
                    if ui
                        .add_enabled(*pos > 0, egui::Button::new("←"))
                        .on_hover_text("Предыдущие награды")
                        .clicked()
                    {
                        *pos = pos.saturating_sub(visible);
                    }
                }
                if width > 850. {
                    let msg = if let Some(g) = self.book.gifts.get(self.unlocked) {
                        format!("До следующей награды  ·  {} очк.", g.points - self.points)
                    } else {
                        "Все награды открыты".to_owned()
                    };
                    ui.colored_label(
                        if self.unlocked == count {
                            DONE_TEXT
                        } else {
                            self.accent
                        },
                        msg,
                    );
                }
            });
        });
        let stride = (width + GAP) / visible as f32;
        let height = (ui.ctx().screen_rect().height() * 0.25).clamp(201., 253.);
        let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let y = r.top() + 9.;
        let p = ui.painter();
        p.line_segment(
            [pos2(r.left(), y), pos2(r.right(), y)],
            Stroke::new(3_f32, c.line),
        );
        // Границы этапов у веток разные, интерполируем внутри текущего.
        let progress = if self.unlocked == count {
            count as f32
        } else {
            let last = if self.unlocked == 0 {
                0
            } else {
                self.book.gifts[self.unlocked - 1].points
            };
            let next = self.book.gifts[self.unlocked].points;
            let fraction = (self.points - last) as f32 / (next - last) as f32;
            if self.unlocked == 0 {
                fraction * 0.5
            } else {
                self.unlocked as f32 - 0.5 + fraction
            }
        };
        let end =
            (r.left() + (progress - *pos as f32) * stride - GAP / 2.).clamp(r.left(), r.right());
        if end > r.left() {
            p.line_segment(
                [pos2(r.left(), y), pos2(end, y)],
                Stroke::new(3_f32, DONE_BORDER),
            );
        }
        let mut clicked = None;
        for i in 0..visible {
            let rect = Rect::from_min_size(
                r.min + vec2(stride * i as f32, 0.),
                vec2(stride - GAP, height),
            );
            if self.milestone(ui, *pos + i, rect) {
                clicked = Some(*pos + i)
            }
        }
        clicked
    }
}

impl Pass {
    pub fn show(&mut self, ui: &mut Ui, user: &Value) {
        let atlas = texture(ui.ctx());
        let hint = "Нажми «Сканировать пасс» и перейди в новогодние задания РР4. FishPoint проверит обе ветки, прокрутит списки рыб и закроет пасс. Esc — остановить.";
        ScrollArea::vertical()
            .id_salt("pass-2027")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.);
                for branch in [1, 0] {
                    let book = &BOOKS[branch];
                    let local = book.progress(user).0;
                    let game = book.game_points(user);
                    let points = game.unwrap_or(local);
                    let lane = Lane {
                        book,
                        atlas: &atlas,
                        points,
                        unlocked: book.gifts.partition_point(|g| g.points <= points),
                        accent: if branch == 1 { BLUE } else { GOLD },
                    };
                    ui.push_id(branch, |ui| {
                        card(ui).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if let Some(index) = lane.draw(ui, branch, &mut self.start[branch]) {
                                self.open = Some((branch, index));
                            }
                            let note = match game {
                                Some(n) if n != local => format!(
                                    "По последнему чтению РР4 · по отметкам FishPoint {local} очк."
                                ),
                                Some(_) => "По последнему чтению РР4".into(),
                                None => "По отметкам FishPoint · открой эту ветку в РР4 для сверки"
                                    .into(),
                            };
                            ui.colored_label(colors(ui).muted, note);
                        });
                    });
                }
                ui.colored_label(colors(ui).muted, hint);
            });
        if let Some((branch, index)) = self.open {
            let book = &BOOKS[branch];
            let gift = &book.gifts[index];
            let points = book
                .game_points(user)
                .unwrap_or_else(|| book.progress(user).0);
            let modal = egui::Modal::new("reward-items".into())
                .frame(card(ui))
                .show(ui.ctx(), |ui| {
                    ui.set_width((ui.ctx().screen_rect().width() - 72.).min(520.));
                    ui.set_max_height(ui.ctx().screen_rect().height() - 72.);
                    ui.horizontal(|ui| {
                        ui.heading(format!("{}  ·  {} очк.", lane_name(branch), gift.points));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Закрыть").clicked() {
                                self.open = None;
                            }
                        });
                    });
                    if points >= gift.points {
                        ui.colored_label(DONE_TEXT, "Открыто");
                    } else {
                        ui.colored_label(
                            GOLD,
                            format!("Осталось набрать {} очк.", gift.points - points),
                        );
                    }
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt(("reward", branch, index))
                        .max_height(ui.ctx().screen_rect().height() - 190.)
                        .show(ui, |ui| {
                            for (i, item) in gift.items.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(72., 72.), Sense::hover());
                                    icon(ui, &atlas, gift.first + i, r.shrink(4.));
                                    ui.add(
                                        egui::Label::new(RichText::new(item).font(bold(ui, 16.)))
                                            .wrap(),
                                    );
                                });
                            }
                        });
                });
            if modal.should_close() {
                self.open = None
            }
        }
    }
}
