//! Краткая карточка в сетке. Полный состав и все посты открываются отдельно.
use super::{
    Action, Build, Calculator, Cards, Part, View, arr, availability, bold, calculation,
    calculator_button, catches, colors, location, money, paint_gear, position, shop, source, text,
};
use crate::ui::fish_img;
use egui::{Align, Button, Frame, Label, Layout, Rect, RichText, Sense, Ui, vec2};

fn row(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_size(size);
        add(ui);
    });
}

fn heading(ui: &mut Ui, b: &Build) {
    let c = colors(ui);
    row(ui, 26., |ui| {
        if b.levels_known {
            Frame::new()
                .fill(c.accent.linear_multiply(0.13))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(availability(b))
                            .font(bold(ui, 13.))
                            .color(c.accent),
                    );
                });
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(Label::new(RichText::new(&b.title).font(bold(ui, 17.))).truncate());
        });
    });
}

fn model(ui: &mut Ui, v: &mut View, part: &Part, style: Cards) {
    let c = colors(ui);
    let (edge, height) = match style {
        Cards::Inventory => (40., 48.),
        Cards::Classic => (52., 56.),
        Cards::Showcase => (92., 144.),
    };
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let showcase = style == Cards::Showcase;
    if style != Cards::Classic {
        ui.painter()
            .rect_filled(r, if showcase { 9 } else { 5 }, c.bg);
    }
    let (icon, label) = if showcase {
        let icon = Rect::from_center_size(r.center_top() + vec2(0., 52.), vec2(edge, edge));
        (
            icon,
            Rect::from_min_max(
                r.left_top() + vec2(7., 98.),
                r.right_bottom() - vec2(7., 4.),
            ),
        )
    } else {
        let icon =
            Rect::from_center_size(r.left_center() + vec2(edge / 2. + 4., 0.), vec2(edge, edge));
        (
            icon,
            Rect::from_min_max(
                r.left_top() + vec2(edge + 14., 0.),
                r.right_bottom() - vec2(5., 0.),
            ),
        )
    };
    paint_gear(ui, v, part, icon);
    let mut job =
        egui::text::LayoutJob::simple(part.name.clone(), bold(ui, 14.5), c.text, label.width());
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('…');
    let anchor = if showcase {
        job.halign = Align::Center;
        label.center()
    } else {
        label.left_center()
    };
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(anchor - vec2(0., galley.size().y / 2.), galley, c.text);
    response.on_hover_ui(|ui| {
        ui.small(source(part));
        ui.strong(&part.name);
        if let Some(item) = shop::item(part.id) {
            ui.label(format!("{} серебра", money(item.price)));
        }
    });
}

fn catch_row(ui: &mut Ui, v: &mut View, all: &[Build], group: &[usize], si: usize) {
    let spot = &v.db.spots[si];
    let fish = catches(v.db, all, group);
    row(ui, 30., |ui| {
        let coord = if text(&spot["coord"]).is_empty()
            && matches!(text(&spot["label"]), "" | "unlocated")
        {
            "К точке".into()
        } else {
            position(spot)
        };
        let link = ui
            .add(egui::Link::new(RichText::new(coord).font(bold(ui, 14.))))
            .on_hover_text(location(spot));
        if link.clicked() {
            v.action = Action::Spot(si);
        }
        let response = ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let Some(&(name, _)) = fish.first() else {
                ui.colored_label(colors(ui).muted, RichText::new("Улов не указан").size(14.));
                return;
            };
            super::icon(ui, v, &fish_img(name), 29.);
            ui.scope(|ui| {
                if fish.len() > 1 {
                    ui.set_max_width((ui.available_width() - 43.).max(1.));
                }
                ui.add(Label::new(RichText::new(name).size(14.)).truncate());
            });
            if fish.len() > 1 {
                ui.colored_label(colors(ui).muted, format!("+{}", fish.len() - 1));
            }
        });
        if fish.len() > 1 {
            response.response.on_hover_ui(|ui| {
                for &(name, _) in &fish {
                    ui.label(name);
                }
            });
        }
    });
}

fn price(b: &Build) -> String {
    if b.priced == 0 {
        return "Цена неизвестна".into();
    }
    let prefix = if b.price.is_some() { "" } else { "от " };
    format!("{prefix}{} серебра", money(b.sum))
}

pub(super) fn card(
    ui: &mut Ui,
    v: &mut View,
    all: &[Build],
    group: &[usize],
    calc: &mut Option<Calculator>,
) -> Option<String> {
    let b = &all[group[0]];
    let (si, pi) = b.post?;
    let p = &v.db.spots[si]["posts"][pi];
    let style = Cards::read(v);
    let mut open = false;
    style.frame(ui).show(ui, |ui| {
        style.arrange(ui);
        let c = colors(ui);
        heading(ui, b);
        if style == Cards::Showcase {
            ui.columns(2, |cols| {
                for (col, part) in cols.iter_mut().zip(&b.parts) {
                    model(col, v, part, style);
                }
            });
        } else {
            for part in &b.parts[..2] {
                model(ui, v, part, style);
            }
        }
        catch_row(ui, v, all, group, si);
        ui.separator();
        row(ui, 26., |ui| {
            if !arr(&p["media"]).is_empty() {
                let label = if b.photo.is_some() {
                    "Фото снасти"
                } else {
                    "Фото поста"
                };
                if ui.link(RichText::new(label).size(14.)).clicked() {
                    v.action = Action::Post(si, pi, b.photo.unwrap_or(0));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(
                    Label::new(RichText::new(price(b)).font(bold(ui, 16.)).color(c.accent))
                        .truncate(),
                )
                .on_hover_ui(|ui| {
                    for part in b.parts.iter().filter(|p| !p.name.is_empty()) {
                        let cost = shop::item(part.id)
                            .map_or_else(|| "без цены".into(), |i| money(i.price));
                        ui.label(format!("{} · {cost}", part.name));
                    }
                });
            });
        });
        ui.columns(2, |cols| {
            let size = vec2(cols[0].available_width(), cols[0].spacing().interact_size.y);
            let details = Button::new(RichText::new("Подробнее").color(c.ink))
                .fill(c.accent)
                .stroke(egui::Stroke::NONE);
            open = cols[0]
                .add_sized(size, details)
                .on_hover_text("Состав сборки и посты игроков")
                .clicked();
            calculator_button(&mut cols[1], calc, &b.key, &b.parts);
        });
        calculation(ui, v, calc, &b.key, &b.parts);
    });
    open.then(|| text(&p["id"]).to_owned())
}
