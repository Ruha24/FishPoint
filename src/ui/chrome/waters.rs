use super::*;
use egui::{CursorIcon, Rect, Sense, StrokeKind};

pub(super) const WIDTH: f32 = 238.;
const ROW: f32 = 34.;

fn row(ui: &mut Ui, title: &str, level: u64, count: usize, active: bool) -> bool {
    let c = colors(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            active,
            title,
        )
    });
    let p = ui.painter();
    if active || resp.hovered() || resp.has_focus() {
        p.rect_filled(r, 6, c.raised);
    }
    if active {
        p.rect_filled(
            Rect::from_center_size(r.left_center() + vec2(2., 0.), vec2(3., 18.)),
            2,
            c.accent,
        );
    }
    p.text(
        r.left_center() + vec2(12., 0.),
        Align2::LEFT_CENTER,
        title,
        bold(ui, 14.5),
        if active { c.accent } else { c.text },
    );
    if level > 0 {
        p.text(
            r.right_center() - vec2(90., 0.),
            Align2::CENTER_CENTER,
            level.to_string(),
            FontId::proportional(14.),
            c.muted,
        );
    }
    let badge = Rect::from_center_size(r.right_center() - vec2(32., 0.), vec2(40., 22.));
    p.rect_filled(badge, 6, c.bg);
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        count.to_string(),
        bold(ui, 14.),
        if count > 0 { c.accent } else { c.muted },
    );
    resp.clicked()
}

pub(super) fn picker(ui: &mut Ui, v: &mut View) {
    let c = colors(ui);
    let all = "Все водоёмы";
    let name = if v.water.is_empty() {
        all
    } else {
        v.db.name(v.water)
    };
    let (r, resp) = ui.allocate_exact_size(vec2(WIDTH, 36.), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, ui.is_enabled(), name)
    });
    let popup = egui::Popup::menu(&resp);
    let open = popup.is_open();
    let line = if open {
        c.accent
    } else if resp.hovered() || resp.has_focus() {
        c.water
    } else {
        c.line
    };
    ui.painter()
        .rect(r, 8, c.panel, Stroke::new(1_f32, line), StrokeKind::Inside);
    ui.painter().text(
        r.left_center() + vec2(13., 0.),
        Align2::LEFT_CENTER,
        name,
        bold(ui, 14.5),
        c.text,
    );
    let p = r.right_center() - vec2(19., 0.);
    let dy = if open { 2. } else { -2. };
    ui.painter().add(egui::Shape::line(
        vec![p + vec2(-5., dy), p - vec2(0., dy), p + vec2(5., dy)],
        Stroke::new(1.7_f32, c.accent),
    ));

    // Заголовки и переход ко всем заказам остаются видимыми при прокрутке.
    let available = ui.ctx().screen_rect().bottom() - r.bottom() - 104.;
    let stride = ROW + 2.;
    let height = (available / stride).floor().max(2.) * stride - 2.;
    popup
        .width(336.)
        .gap(5.)
        .align_alternatives(&[])
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(Frame::popup(ui.style()).inner_margin(8).corner_radius(10))
        .show(|ui| {
            ui.set_width(318.);
            ui.set_max_height(height + 76.);
            let scroll = &mut ui.spacing_mut().scroll;
            scroll.dormant_handle_opacity = 0.6;
            scroll.floating_width = 4.;
            scroll.bar_width = 6.;
            ui.spacing_mut().item_spacing.y = 2.;
            let (counts, _) = cafe::counts(v.db, v.cafe, &v.user["filters"], v.water, v.now);
            let (header, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
            for (p, align, label) in [
                (
                    header.left_center() + vec2(12., 0.),
                    Align2::LEFT_CENTER,
                    "Водоём",
                ),
                (
                    header.right_center() - vec2(90., 0.),
                    Align2::CENTER_CENTER,
                    "Ур.",
                ),
                (
                    header.right_center() - vec2(32., 0.),
                    Align2::CENTER_CENTER,
                    "Заказы",
                ),
            ] {
                ui.painter().text(p, align, label, bold(ui, 12.5), c.muted);
            }
            if row(ui, all, 0, counts.values().sum(), v.water.is_empty()) {
                if !v.water.is_empty() {
                    v.action = Action::Water(String::new());
                }
                ui.close();
            }
            ui.separator();
            ScrollArea::vertical()
                .id_salt("cafe-water-list")
                .max_height(height)
                .show(ui, |ui| {
                    for wb in &v.db.waters {
                        let slug = s(&wb["slug"]);
                        if slug == "bear" {
                            continue;
                        }
                        let count = counts.get(slug).copied().unwrap_or_default();
                        if row(
                            ui,
                            s(&wb["name"]),
                            wb["level"].as_u64().unwrap_or_default(),
                            count,
                            v.water == slug,
                        ) {
                            if v.water != slug {
                                v.action = Action::Water(slug.to_owned());
                            }
                            ui.close();
                        }
                    }
                });
        });
}
