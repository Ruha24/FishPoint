//! Свободный ввод остаётся доступен, даже если в каталоге нет совпадений.
use super::{colors, norm};
use egui::{Button, Key, Popup, PopupCloseBehavior, ScrollArea, TextEdit, Ui, vec2};

pub(super) fn input(ui: &mut Ui, value: &mut String, hint: &str, choices: &[String], limit: usize) {
    let width = ui.available_width();
    let (edit, arrow) = ui
        .horizontal(|ui| {
            let edit = ui.add(
                TextEdit::singleline(value)
                    .margin(egui::Margin::symmetric(8, 5))
                    .background_color(colors(ui).bg)
                    .hint_text(hint)
                    .char_limit(limit)
                    .desired_width((width - 61.).max(40.)),
            );
            let arrow = ui
                .add_sized(vec2(32., 32.), Button::new("▼"))
                .on_hover_text("Показать весь список");
            (edit, arrow)
        })
        .inner;
    let id = edit.id.with("matches");
    let ctx = ui.ctx().clone();
    let all = id.with("all");
    if arrow.clicked() {
        ctx.data_mut(|d| d.insert_temp(all, true));
        Popup::toggle_id(&ctx, id);
        if Popup::is_id_open(&ctx, id) {
            edit.request_focus();
            if let Some(mut state) = TextEdit::load_state(&ctx, edit.id) {
                use egui::text::{CCursor, CCursorRange};
                state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(value.chars().count()),
                )));
                state.store(&ctx, edit.id);
            }
        }
    } else if edit.clicked()
        || edit.changed()
        || (edit.gained_focus() && !Popup::is_id_open(&ctx, id))
    {
        ctx.data_mut(|d| d.insert_temp(all, false));
        Popup::open_id(&ctx, id);
    }
    if !Popup::is_id_open(&ctx, id) {
        return;
    }
    if !ui.is_rect_visible(edit.rect) || !ui.is_enabled() {
        Popup::close_id(&ctx, id);
        return;
    }
    let query = if ctx.data(|d| d.get_temp::<bool>(all)).unwrap_or(false) {
        String::new()
    } else {
        norm(value)
    };
    let tokens = query.split_whitespace().collect::<Vec<_>>();
    let mut list = choices
        .iter()
        .filter(|s| {
            if tokens.is_empty() {
                return true;
            }
            let lower = norm(s);
            tokens.iter().all(|word| lower.contains(word))
        })
        .collect::<Vec<_>>();
    if !tokens.is_empty() {
        list.sort_by_key(|s| !norm(s).starts_with(query.trim()));
    }
    if edit.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab)) {
        if !tokens.is_empty()
            && ctx.input(|i| i.key_pressed(Key::Enter))
            && let Some(first) = list.first()
        {
            value.clone_from(first);
        }
        Popup::close_id(&ctx, id);
        return;
    }
    let panel_width = width.clamp(310., 520.).min(ctx.screen_rect().width() - 24.);
    Popup::from_response(&edit)
        .id(id)
        .open_memory(None)
        .width(panel_width)
        .gap(3.)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(panel_width - 16.);
            ui.spacing_mut().item_spacing.y = 2.;
            if list.is_empty() {
                ui.small("Нет совпадений. Можно оставить своё название.");
            } else {
                ScrollArea::vertical()
                    .id_salt((id, &query))
                    .max_height(207.)
                    .show_rows(ui, 32., list.len(), |ui, range| {
                        for name in &list[range] {
                            let option =
                                Button::selectable(*name == value, name.as_str()).truncate();
                            if ui
                                .add_sized(vec2(ui.available_width() - 8., 32.), option)
                                .on_hover_text(name.as_str())
                                .clicked()
                            {
                                value.clone_from(name);
                                ui.close();
                            }
                        }
                    });
            }
        });
}
