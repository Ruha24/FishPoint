use super::*;
use egui::{CursorIcon, Pos2, Rect, Response, Sense, Shape, StrokeKind};

pub(super) enum Icon {
    Back,
    Grid,
    Star,
    Lake,
    Filters,
    Export,
    Import,
    Refresh,
}

fn icon(ui: &Ui, center: Pos2, icon: Icon, fg: Color32) {
    let p = ui.painter();
    let pt = |x, y| center + vec2(x, y);
    let pen = Stroke::new(1.6_f32, fg);
    match icon {
        Icon::Back => {
            p.line_segment([pt(-6., 0.), pt(7., 0.)], pen);
            p.add(Shape::line(
                vec![pt(-1., -5.), pt(-6., 0.), pt(-1., 5.)],
                pen,
            ));
        }
        Icon::Star => {
            let points = (0..10)
                .map(|i| {
                    let a = std::f32::consts::PI * (i as f32 / 5. - 0.5);
                    let r = if i % 2 == 0 { 8. } else { 3.8 };
                    pt(r * a.cos(), r * a.sin())
                })
                .collect();
            p.add(Shape::closed_line(points, pen));
        }
        Icon::Lake => {
            for y in [-3., 3.] {
                p.add(Shape::line(
                    vec![
                        pt(-7., y),
                        pt(-3.5, y - 1.6),
                        pt(0., y),
                        pt(3.5, y - 1.6),
                        pt(7., y),
                    ],
                    pen,
                ));
            }
        }
        Icon::Grid => {
            for x in [-4., 4.] {
                for y in [-4., 4.] {
                    p.rect_stroke(
                        Rect::from_center_size(pt(x, y), vec2(5.5, 5.5)),
                        1,
                        Stroke::new(1.3_f32, fg),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        Icon::Filters => {
            for (x, y) in [(-3., -4.), (3., 4.)] {
                p.line_segment([pt(-7., y), pt(x - 2., y)], pen);
                p.line_segment([pt(x + 2., y), pt(7., y)], pen);
                p.circle_stroke(pt(x, y), 2.2, pen);
            }
        }
        Icon::Export | Icon::Import => {
            let d = if matches!(icon, Icon::Export) {
                -1.
            } else {
                1.
            };
            p.line_segment([pt(0., -7.), pt(0., 3.)], pen);
            p.add(Shape::line(
                vec![pt(-4., -2. + d), pt(0., -2. + 5. * d), pt(4., -2. + d)],
                pen,
            ));
            p.add(Shape::line(
                vec![pt(-7., 3.), pt(-7., 7.), pt(7., 7.), pt(7., 3.)],
                pen,
            ));
        }
        Icon::Refresh => {
            let arc = (0..=24)
                .map(|i| {
                    let t = i as f32 * 0.225;
                    pt(6.6 * t.cos(), 6.6 * t.sin())
                })
                .collect();
            p.add(Shape::line(arc, pen));
            p.add(Shape::line(
                vec![pt(5., -9.), pt(5., -4.), pt(0., -4.)],
                pen,
            ));
        }
    }
}

fn clickable(ui: &mut Ui, size: egui::Vec2, label: &str) -> (Rect, Response) {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    (r, resp.on_hover_cursor(CursorIcon::PointingHand))
}

fn surface(ui: &Ui, r: Rect, resp: &Response, active: bool) {
    let c = colors(ui);
    let hover = resp.hovered() || resp.has_focus();
    let (fill, edge) = if active || resp.is_pointer_button_down_on() {
        (c.raised, c.accent)
    } else if hover {
        (c.raised, c.water)
    } else {
        (c.panel, c.line)
    };
    ui.painter()
        .rect(r, 8, fill, Stroke::new(1_f32, edge), StrokeKind::Inside);
}

pub(super) fn tool(ui: &mut Ui, glyph: Icon, label: &str, active: bool) -> Response {
    tool_with_reset(ui, glyph, label, active, false).0
}

pub(super) fn filter(ui: &mut Ui, label: &str, active: bool) -> (Response, bool) {
    tool_with_reset(ui, Icon::Filters, label, active, active)
}

const TOOL_PADDING: f32 = 49.;
const RESET_WIDTH: f32 = 34.;

pub(super) fn tool_width(ui: &Ui, label: &str, reset: bool) -> f32 {
    ui.painter()
        .layout_no_wrap(label.into(), bold(ui, 14.5), colors(ui).text)
        .size()
        .x
        .ceil()
        + TOOL_PADDING
        + if reset { RESET_WIDTH } else { 0. }
}

fn tool_with_reset(
    ui: &mut Ui,
    glyph: Icon,
    label: &str,
    active: bool,
    reset: bool,
) -> (Response, bool) {
    let c = colors(ui);
    let text = ui.painter().layout_no_wrap(
        label.into(),
        bold(ui, 14.5),
        if active { c.accent } else { c.text },
    );
    let body = text.size().x.ceil() + TOOL_PADDING;
    let (r, group) = ui.allocate_exact_size(
        vec2(body + if reset { RESET_WIDTH } else { 0. }, 36.),
        Sense::hover(),
    );
    let resp = ui
        .interact(
            r.with_max_x(r.left() + body),
            group.id.with("button"),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    surface(ui, r, &resp, active);
    icon(ui, r.left_center() + vec2(19., 0.), glyph, c.accent);
    ui.painter().galley(
        r.left_center() + vec2(36., -text.size().y / 2.),
        text,
        c.text,
    );
    let mut clear = false;
    if reset {
        let area = r.with_min_x(r.left() + body);
        let reset = ui
            .interact(area, group.id.with("clear"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Сбросить фильтры");
        reset.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                ui.is_enabled(),
                "Сбросить фильтры",
            )
        });
        ui.painter().vline(
            area.left(),
            r.y_range().shrink(8.),
            Stroke::new(1_f32, c.line),
        );
        if reset.hovered() || reset.has_focus() {
            ui.painter().rect_filled(area.shrink(4.), 5, c.line);
        }
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            "×",
            bold(ui, 18.),
            c.text,
        );
        clear = reset.clicked();
    }
    (resp, clear)
}

pub(in crate::ui) fn clear_field(ui: &mut Ui, area: Rect, id: egui::Id, hint: &str) -> bool {
    let resp = ui
        .interact(area, id.with("clear"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(hint);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), hint));
    let c = colors(ui);
    let hover = resp.hovered() || resp.has_focus();
    if hover {
        ui.painter().rect_filled(area.shrink(2.), 6, c.raised);
    }
    ui.painter().text(
        area.center(),
        Align2::CENTER_CENTER,
        "×",
        bold(ui, 18.),
        if hover { c.accent } else { c.muted },
    );
    resp.clicked()
}

pub(in crate::ui) fn favorite(ui: &mut Ui, active: bool) -> Response {
    tool(ui, Icon::Star, "Избранное", active)
}

pub(in crate::ui) fn back_button(ui: &mut Ui, label: &str) -> Response {
    tool(ui, Icon::Back, label, false)
}

pub(in crate::ui) fn primary(ui: &mut Ui, label: &str) -> Response {
    let c = colors(ui);
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), bold(ui, 14.5), c.ink);
    let (r, resp) = clickable(ui, vec2(text.size().x.ceil() + 26., 34.), label);
    let bg = if resp.is_pointer_button_down_on() {
        c.accent.gamma_multiply(0.84)
    } else if resp.hovered() || resp.has_focus() {
        c.accent.lerp_to_gamma(Color32::WHITE, 0.18)
    } else {
        c.accent
    };
    ui.painter().rect_filled(r, 8, bg);
    ui.painter()
        .galley(r.center() - text.size() / 2., text, c.ink);
    resp
}

pub(in crate::ui) fn segments(
    ui: &mut Ui,
    options: &[&str],
    selected: Option<usize>,
    width: f32,
) -> Option<usize> {
    sized_segments(ui, options, selected, width, 0.)
}

pub(super) fn sized_segments(
    ui: &mut Ui,
    options: &[&str],
    selected: Option<usize>,
    width: f32,
    last_extra: f32,
) -> Option<usize> {
    let c = colors(ui);
    let (r, group) = ui.allocate_exact_size(vec2(width, 38.), Sense::hover());
    ui.painter()
        .rect(r, 10, c.bg, Stroke::new(1_f32, c.line), StrokeKind::Inside);
    let stride = (width - 6. - last_extra) / options.len() as f32;
    let mut clicked = None;
    for (i, &label) in options.iter().enumerate() {
        let rect = Rect::from_min_size(
            r.min + vec2(4. + stride * i as f32, 4.),
            vec2(
                stride - 2.
                    + if i + 1 == options.len() {
                        last_extra
                    } else {
                        0.
                    },
                30.,
            ),
        );
        let resp = ui
            .interact(rect, group.id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let on = selected == Some(i);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                on,
                label,
            )
        });
        let fg = if on {
            ui.painter().rect_filled(rect, 6, c.accent);
            c.ink
        } else if resp.hovered() || resp.has_focus() {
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
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

pub(super) fn database(ui: &mut Ui, stamp: &str, compact: bool) -> Response {
    let Ok(stamp) = chrono::DateTime::parse_from_rfc3339(stamp) else {
        return tool(ui, Icon::Refresh, "Обновить базу", false);
    };
    let c = colors(ui);
    let (r, resp) = clickable(
        ui,
        vec2(
            if compact { 38. } else { 136. },
            if compact { 36. } else { 44. },
        ),
        "Обновить базу",
    );
    surface(ui, r, &resp, false);
    icon(
        ui,
        r.right_center() - vec2(19., 0.),
        Icon::Refresh,
        c.accent,
    );
    let ms = stamp.timestamp_millis();
    if !compact {
        for (dy, label, size, fg) in [
            (-10., "База точек".into(), 12.5, c.muted),
            (9., msk(ms, "%d.%m %H:%M"), 14.5, c.text),
        ] {
            ui.painter().text(
                r.left_center() + vec2(12., dy),
                Align2::LEFT_CENTER,
                label,
                bold(ui, size),
                fg,
            );
        }
    }
    resp.on_hover_text(format!(
        "Обновить базу точек\nДанные от {}",
        msk(ms, "%d.%m.%Y %H:%M МСК")
    ))
}
