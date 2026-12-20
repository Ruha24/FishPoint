//! Общие цвета интерфейса и панорама под панелями.
use super::*;
use egui::{Align2, Rect, Stroke, StrokeKind, pos2};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub water: Color32,
    pub ink: Color32,
}

const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
const SEA: Palette = Palette {
    bg: BG,
    panel: PANEL,
    raised: rgb(0x163549),
    line: rgb(0x28485b),
    text: TEXT,
    muted: MUTED,
    accent: ACCENT,
    water: rgb(0x85d4ff),
    ink: rgb(0x05212c),
};
const KHAKI: Palette = Palette {
    bg: rgb(0x161912),
    panel: rgb(0x262a21),
    raised: rgb(0x363b2d),
    line: rgb(0x565a46),
    text: rgb(0xf3efdf),
    muted: rgb(0xbec1ac),
    accent: rgb(0xf2bf6a),
    water: rgb(0xc3d89a),
    ink: rgb(0x1c1406),
};
const GRAPHITE: Palette = Palette {
    bg: rgb(0x111419),
    panel: rgb(0x20252b),
    raised: rgb(0x303842),
    line: rgb(0x48535d),
    text: rgb(0xf0f3f5),
    muted: rgb(0xb6c0cd),
    accent: rgb(0xffbf66),
    water: rgb(0x98cdeb),
    ink: rgb(0x1c1406),
};
pub(super) fn palette(key: &str) -> Palette {
    match key {
        "graphite" => GRAPHITE,
        "khaki" => KHAKI,
        _ => SEA,
    }
}
pub(super) fn colors(ui: &Ui) -> Palette {
    match ui.visuals().panel_fill {
        x if x == KHAKI.bg => KHAKI,
        x if x == GRAPHITE.bg => GRAPHITE,
        _ => SEA,
    }
}
impl Palette {
    pub fn apply(self, ctx: &Context) {
        if ctx.style().visuals.panel_fill == self.bg {
            return;
        }
        ctx.style_mut(|style| {
            let vis = &mut style.visuals;
            vis.panel_fill = self.bg;
            vis.window_fill = self.panel;
            vis.extreme_bg_color = self.panel;
            vis.faint_bg_color = self.raised;
            vis.hyperlink_color = self.water;
            vis.interact_cursor = Some(egui::CursorIcon::PointingHand);
            vis.window_corner_radius = 12.into();
            vis.window_stroke = Stroke::new(1_f32, self.line);
            vis.selection.bg_fill = self.accent.gamma_multiply(0.26);
            vis.selection.stroke = Stroke::new(1_f32, self.accent);
            vis.widgets.noninteractive.fg_stroke.color = self.text;
            vis.widgets.noninteractive.bg_stroke.color = self.line;
            vis.widgets.noninteractive.bg_fill = self.panel;
            for (state, fill, fg, line) in [
                (&mut vis.widgets.inactive, self.raised, self.text, self.line),
                (&mut vis.widgets.hovered, self.line, self.text, self.water),
                (
                    &mut vis.widgets.active,
                    self.raised,
                    self.accent,
                    self.accent,
                ),
                (&mut vis.widgets.open, self.raised, self.accent, self.water),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.corner_radius = 8.into();
                state.fg_stroke.color = fg;
                state.bg_stroke = Stroke::new(1_f32, line);
                state.expansion = 0.;
            }
        });
    }
}
pub(super) fn bold(ui: &Ui, size: f32) -> FontId {
    let mut font = TextStyle::Heading.resolve(ui.style());
    font.size = size;
    font
}

pub(super) fn gradient(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    if !ui.is_rect_visible(rect) || !rect.is_positive() {
        return;
    }
    ui.painter().add(gradient_mesh(rect, top, bottom));
}

pub(super) fn gradient_mesh(rect: Rect, top: Color32, bottom: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for (p, col) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.left_bottom(), bottom),
        (rect.right_bottom(), bottom),
    ] {
        mesh.colored_vertex(p, col);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    mesh
}

fn hour(ms: i64) -> f32 {
    ms.rem_euclid(3600000) as f32 / 150000.
}
fn phase(ms: i64) -> &'static str {
    match hour(ms) {
        4.0..7.0 => "Рассвет",
        7.0..10.0 => "Утро",
        10.0..17.0 => "День",
        17.0..18.5 => "Вечер",
        18.5..22.0 => "Закат",
        _ => "Ночь",
    }
}
fn layers(now: i64) -> [(&'static str, f32); 4] {
    let fade = |a: f32, b: f32| {
        let t = ((hour(now) - a) / (b - a)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    [
        ("night.jpg", 1.),
        ("dawn.jpg", fade(4., 6.) * (1. - fade(11., 13.))),
        ("sunset.jpg", fade(13., 15.) * (1. - fade(19.5, 22.))),
        ("day.jpg", fade(6., 10.) * (1. - fade(17., 19.5))),
    ]
}
pub(super) fn landscape(ui: &Ui, v: &mut View, scene: &str, waters: bool) {
    if scene == "classic" {
        return;
    }
    let r = ui.max_rect();
    let height = (r.height() * 1.2).max(r.width() * 0.5628);
    let offset = if scene == "north" { 0.51 } else { 0.27 };
    let lake = Rect::from_min_size(
        r.min + vec2(0., r.height() * 0.09 - height * offset),
        vec2(r.width(), height),
    );
    let game = layers(v.now);
    let fixed = [(
        if scene == "north" {
            "north.jpg"
        } else {
            "dawn.jpg"
        },
        1.,
    )];
    let stack = if scene == "game" {
        &game[..]
    } else {
        &fixed[..]
    };
    let start = stack
        .iter()
        .rposition(|(_, a)| *a >= 1.)
        .unwrap_or_default();
    for &(key, opacity) in &stack[start..] {
        if opacity <= 0. {
            continue;
        }
        if let Some((id, size)) = v.images.texture(ui.ctx(), key, 0) {
            let scale = lake.size() / size;
            let uv = scale / scale.x.max(scale.y);
            let origin = (egui::Vec2::splat(1.) - uv) * vec2(0.63, 0.5);
            ui.painter_at(r).image(
                id,
                lake,
                Rect::from_min_size(origin.to_pos2(), uv),
                Color32::WHITE.gamma_multiply(opacity),
            );
        }
    }
    let fade = Rect::from_min_max(pos2(lake.left(), lake.top() + height * 0.68), lake.max);
    gradient(ui, fade, Color32::TRANSPARENT, colors(ui).bg);
    let split = r.top() + r.height() * if waters { 0.46 } else { 0.3 };
    let shade = |a| Color32::from_rgba_unmultiplied(6, 11, 16, a);
    let mid = shade(if waters { 166 } else { 142 });
    gradient(
        ui,
        Rect::from_min_max(r.min, pos2(r.right(), split)),
        shade(if waters { 52 } else { 172 }),
        mid,
    );
    gradient(
        ui,
        Rect::from_min_max(pos2(r.left(), split), r.max),
        mid,
        shade(180),
    );
}

fn sample(ui: &Ui, images: &mut Images, r: Rect, field: &str, key: &str) {
    let c = colors(ui);
    let p = ui.painter();
    p.rect_filled(r, 3, c.bg);
    let block = |x: f32, y: f32, w: f32, h: f32, col| {
        p.rect_filled(
            Rect::from_min_size(r.min + vec2(x, y) * r.size(), vec2(w, h) * r.size()),
            2,
            col,
        );
    };
    match field {
        "scene" => {
            if key != "classic" {
                let name = if key == "game" { "sunset" } else { key };
                images.draw(ui, &format!("{name}.jpg"), r, true);
            }
        }
        "panels" => {
            let a = palette(key);
            p.rect_filled(r, 3, a.panel);
            for (x, color) in [(0.55, a.line), (0.88, a.accent)] {
                let pt = |u, v| r.min + vec2(u, v) * r.size();
                p.add(egui::Shape::convex_polygon(
                    vec![pt(x, 0.), r.right_top(), r.right_bottom(), pt(x - 0.21, 1.)],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        _ if key == "showcase" => {
            for x in [0.05, 0.52] {
                block(x, 0.12, 0.43, 0.56, c.line);
                let center = r.min + vec2(x + 0.215, 0.4) * r.size();
                p.circle_stroke(center, 7., Stroke::new(2_f32, c.muted));
                p.circle_filled(center, 2., c.muted);
            }
            block(0.07, 0.8, 0.86, 0.08, c.accent);
        }
        _ if key == "inventory" => {
            block(0., 0., 1., 0.22, c.raised);
            block(0., 0., 0.05, 0.22, c.water);
            for y in [0.31, 0.53, 0.75] {
                block(0.06, y, 0.15, 0.15, c.muted);
                block(0.27, y, 0.66, 0.15, c.line);
            }
        }
        _ => {
            block(0.08, 0.12, 0.32, 0.09, c.muted);
            for y in [0.32, 0.54, 0.76] {
                block(0.08, y, 0.84, 0.13, c.line);
            }
        }
    }
}

pub(super) fn options(ui: &mut Ui, images: &mut Images, theme: &mut Value, now: i64) {
    let c = colors(ui);
    ui.spacing_mut().item_spacing = vec2(7., 6.);
    for (field, title, options) in [
        (
            "cards",
            "Карточки сборок",
            [
                ("inventory", "Инвентарь"),
                ("showcase", "Витрина"),
                ("classic", "Классика"),
            ],
        ),
        (
            "scene",
            "Фон меню",
            [
                ("dawn", "Рассвет"),
                ("north", "Север"),
                ("classic", "Однотонный"),
            ],
        ),
        (
            "panels",
            "Фон панелей",
            [
                ("classic", "Морской"),
                ("khaki", "Хаки"),
                ("graphite", "Графит"),
            ],
        ),
    ] {
        ui.add_space(6.);
        ui.label(RichText::new(title).font(bold(ui, 14.)));
        let w = ((ui.available_width() - 14.) / 3.).floor();
        let mut choice = |ui: &mut Ui, key: &str, label: &str| {
            let game = key == "game";
            let size = if game {
                vec2(ui.available_width(), 46.)
            } else {
                vec2(w, 78.)
            };
            let (r, response) = ui.allocate_exact_size(size, egui::Sense::click());
            let selected = theme[field] == key;
            let on = response.hovered() || response.has_focus();
            let fg = if selected { c.accent } else { c.text };
            ui.painter().rect_filled(r, 6, c.bg);
            ui.painter().rect_stroke(
                r,
                6,
                Stroke::new(
                    if selected { 2_f32 } else { 1_f32 },
                    if selected {
                        c.accent
                    } else if on {
                        c.water
                    } else {
                        c.line
                    },
                ),
                StrokeKind::Inside,
            );
            let thumb = Rect::from_min_size(
                r.min + vec2(5., 5.),
                if game {
                    vec2(w - 10., 36.)
                } else {
                    vec2(w - 10., 46.)
                },
            );
            sample(ui, images, thumb, field, key);
            let (pos, align) = if game {
                (thumb.right_center() + vec2(10., 0.), Align2::LEFT_CENTER)
            } else {
                (r.center_bottom() - vec2(0., 14.), Align2::CENTER_CENTER)
            };
            ui.painter().text(pos, align, label, bold(ui, 13.5), fg);
            if game {
                ui.painter().text(
                    r.right_center() - vec2(10., 0.),
                    Align2::RIGHT_CENTER,
                    phase(now),
                    FontId::proportional(12.),
                    c.muted,
                );
            }
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                theme[field] = json!(key);
                ui.ctx().request_repaint();
            }
        };
        if field == "scene" {
            choice(ui, "game", "По времени игры");
        }
        ui.horizontal(|ui| {
            for (key, label) in options {
                choice(ui, key, label);
            }
        });
    }
}
