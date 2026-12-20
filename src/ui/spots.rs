use super::data::{Rows, activity, valid_marker, value};
use super::*;
use egui::{Align2, CursorIcon, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, pos2};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
pub(super) struct Spots {
    signature: String,
    rows: Rows,
    species: Vec<(String, usize, usize, i64)>,
    only_favs: bool,
    subset: bool,
}

fn filter(v: &View, only_favs: bool) -> Rows {
    let f = &v.user["filters"];
    let terms = norm(s(&f["q"]));
    let tokens = terms
        .split([',', ' ', '\t'])
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>();
    let days = f["days"].as_i64().unwrap_or(0);
    let lvl = s(&f["level"]).parse::<u64>().unwrap_or(0);
    let fish = arr(&f["fish"]);
    let countries = arr(&f["countries"]);
    let flags = arr(&f["flags"]);
    let mut rows = Vec::new();
    for (si, spot) in v.db.spots.iter().enumerate() {
        if (!v.water.is_empty() && spot["waterbody"] != v.water)
            || (lvl > 0 && spot["level"].as_u64().unwrap_or(0) > lvl)
            || (only_favs && !arr(&v.user["favs"]).contains(&spot["id"]))
        {
            continue;
        }
        let common = if tokens.is_empty() {
            String::new()
        } else {
            let coord = s(&spot["coord"]);
            norm(&format!(
                "{} {} {} {} {} {} {}",
                s(&spot["waterbodyName"]),
                s(&spot["label"]),
                s(&spot["square"]),
                coord,
                coord.replace(':', "-"),
                coord.replace(':', " "),
                s(&v.user["notes"][s(&spot["id"])]["t"])
            ))
        };
        let mut ix = Vec::new();
        for (pi, p) in arr(&spot["posts"]).iter().enumerate() {
            if days > 0 && p["_ts"].as_i64().unwrap_or(0) < v.now - days * DAY {
                continue;
            }
            if !fish.is_empty() && !arr(&p["species"]).iter().any(|a| fish.contains(a)) {
                continue;
            }
            if !flags.is_empty() && !arr(&p["flags"]).iter().any(|a| flags.contains(a)) {
                continue;
            }
            let country = s(&p["country"]);
            if !countries.is_empty()
                && !countries
                    .iter()
                    .any(|c| c == if country.is_empty() { "none" } else { country })
            {
                continue;
            }
            if !tokens.is_empty() && !tokens.iter().all(|t| common.contains(t)) {
                let mut details = String::new();
                for a in ["species", "flags", "extra"] {
                    for val in arr(&p[a]) {
                        details.push_str(s(val));
                        details.push(' ');
                    }
                }
                for val in p["values"].as_object().into_iter().flat_map(|x| x.values()) {
                    details.push_str(data::field(val));
                    details.push(' ');
                }
                details.push_str(s(&p["comment"]));
                if let Some(kit) = builds::best_rig(p, v.rigs) {
                    details.push_str(&kit.to_string());
                }
                let details = norm(&details);
                if !tokens
                    .iter()
                    .all(|t| common.contains(t) || details.contains(t))
                {
                    continue;
                }
            }
            ix.push(pi);
        }
        if !ix.is_empty()
            || (arr(&spot["posts"]).is_empty()
                && days == 0
                && fish.is_empty()
                && flags.is_empty()
                && countries.is_empty()
                && tokens.is_empty())
        {
            rows.push((si, ix));
        }
    }
    let latest = |(i, p): &(usize, Vec<usize>)| {
        p.first()
            .and_then(|j| v.db.spots[*i]["posts"][*j]["_ts"].as_i64())
            .unwrap_or_default()
    };
    match s(&f["sort"]) {
        "hot" => rows.sort_by_cached_key(|r| {
            Reverse((activity(&v.db.spots[r.0], &r.1, v.now).score, latest(r)))
        }),
        "recent" => rows.sort_by_key(|r| Reverse(latest(r))),
        "posts" => rows.sort_by_key(|r| Reverse((r.1.len(), latest(r)))),
        "level" => rows.sort_by_key(|r| (v.db.spots[r.0]["level"].as_u64(), Reverse(latest(r)))),
        _ => rows.sort_by_key(|(i, _)| {
            let a = &v.db.spots[*i];
            (
                a["x"].as_i64().unwrap_or(i64::MAX),
                a["y"].as_i64().unwrap_or(i64::MAX),
            )
        }),
    }
    rows
}

pub(super) fn plural(n: usize, forms: [&str; 3]) -> String {
    let i = if (11..=14).contains(&(n % 100)) {
        2
    } else {
        match n % 10 {
            1 => 0,
            2..=4 => 1,
            _ => 2,
        }
    };
    format!("{} {}", n, forms[i])
}
fn count(n: usize) -> String {
    plural(n, ["точка", "точки", "точек"])
}
fn posts(n: usize) -> String {
    plural(n, ["пост", "поста", "постов"])
}
fn position(spot: &Value) -> &str {
    if s(&spot["coord"]).is_empty() {
        s(&spot["label"])
    } else {
        s(&spot["coord"])
    }
}
fn caption(ui: &Ui, at: Pos2, text: &str, width: f32, size: f32, max_rows: usize, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        if size >= 16. {
            bold(ui, size)
        } else {
            FontId::proportional(size)
        },
        color,
        width,
    );
    job.wrap.max_rows = max_rows;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(at, galley, color);
}
pub(super) fn badge(ui: &Ui, at: Pos2, text: &str, fg: Color32) {
    let label = ui.painter().layout_no_wrap(text.into(), bold(ui, 13.), fg);
    let r = Rect::from_min_size(at, label.size() + vec2(16., 7.));
    ui.painter()
        .rect_filled(r, 7, colors(ui).bg.gamma_multiply(0.9));
    ui.painter().galley(at + vec2(8., 3.), label, fg);
}
fn tile(ui: &mut Ui, size: egui::Vec2) -> (Rect, egui::Response) {
    let (r, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect_filled(r, 11, colors(ui).panel);
    (r, response.on_hover_cursor(CursorIcon::PointingHand))
}
fn outline(ui: &Ui, r: Rect, response: &egui::Response) {
    let on = response.hovered() || response.has_focus();
    ui.painter().rect_stroke(
        r,
        10,
        Stroke::new(
            if on { 2.0_f32 } else { 1.0_f32 },
            if on {
                colors(ui).accent
            } else {
                colors(ui).line
            },
        ),
        StrokeKind::Inside,
    );
}
fn rounded_cover(ui: &Ui, images: &mut Images, key: &str, r: Rect) {
    if !ui.is_rect_visible(r) || key.is_empty() {
        return;
    }
    let edge = (r.width().max(r.height()) * ui.ctx().pixels_per_point() * 1.45).ceil() as u32;
    if let Some((id, size)) = images.texture(ui.ctx(), key, edge) {
        let ratio = r.size() / size;
        let uv = Rect::from_center_size(pos2(0.5, 0.5), ratio / ratio.x.max(ratio.y));
        egui::Image::new((id, r.size()))
            .uv(uv)
            .corner_radius(10)
            .paint_at(ui, r);
    }
}
pub(super) fn water_tile(
    ui: &mut Ui,
    images: &mut Images,
    size: egui::Vec2,
    slug: &str,
    name: &str,
    subtitle: Option<&str>,
) -> (Rect, egui::Response) {
    let (r, response) = tile(ui, size);
    if !ui.is_rect_visible(r) {
        return (r, response);
    }
    rounded_cover(ui, images, &format!("waterbodies/{slug}.webp"), r);
    let shade = Color32::from_rgba_unmultiplied(3, 13, 20, 240);
    gradient(
        ui,
        Rect::from_min_max(r.min + vec2(0., r.height() * 0.22), r.max - vec2(0., 10.)),
        Color32::TRANSPARENT,
        shade,
    );
    ui.painter().rect_filled(
        Rect::from_min_max(r.left_bottom() - vec2(0., 10.), r.max),
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: 10,
            se: 10,
        },
        shade,
    );
    let font = bold(
        ui,
        (ui.ctx().screen_rect().width() * 0.0105).clamp(16.5, 21.),
    );
    let mut job = egui::text::LayoutJob::simple(name.into(), font, Color32::WHITE, r.width() - 28.);
    job.wrap.max_rows = 2;
    let title = ui.painter().layout_job(job);
    let bottom = if subtitle.is_some() { 34. } else { 12. };
    let pos = r.left_bottom() + vec2(14., -bottom - title.size().y);
    ui.painter().galley(pos, title, Color32::WHITE);
    if let Some(line) = subtitle {
        caption(
            ui,
            r.left_bottom() + vec2(14., -32.),
            line,
            r.width() - 28.,
            14.5,
            1,
            Color32::from_rgb(196, 218, 228),
        );
    }
    outline(ui, r, &response);
    (r, response)
}

pub(super) fn water_columns(screen: f32) -> usize {
    match screen {
        ..=420. => 1,
        ..=680. => 2,
        ..=940. => 3,
        ..=1330. => 4,
        _ => 6,
    }
}

enum Grid {
    Waters,
    Fish,
    Spots,
    Feed,
}
impl Grid {
    fn layout(&self, screen: f32, width: f32) -> (usize, egui::Vec2) {
        let fit = |min: f32| ((width + 14.) / (min + 14.)).floor().max(1.) as usize;
        let cols = match self {
            Self::Waters => water_columns(screen),
            Self::Fish => fit(210.),
            Self::Spots => fit(300.),
            Self::Feed => fit(310.),
        };
        let w = ((width + 14.) / cols as f32 - 14.).floor();
        let h = match self {
            Self::Waters => (w / 1.48).max(160.),
            Self::Fish => w / 2.45 + 86.,
            Self::Spots => w / 2.45 + 126.,
            Self::Feed => w * 9. / 16. + 180.,
        };
        (cols, vec2(w, h.round()))
    }
}
fn cells(ui: &mut Ui, n: usize, grid: Grid, mut paint: impl FnMut(&mut Ui, usize, egui::Vec2)) {
    if n == 0 {
        ui.colored_label(
            colors(ui).muted,
            "Ничего не найдено. Измените запрос или сбросьте фильтры.",
        );
        return;
    }
    ui.spacing_mut().item_spacing = vec2(14., 14.);
    let (cols, size) = grid.layout(ui.ctx().screen_rect().width(), ui.available_width() - 8.);
    let row_count = n.div_ceil(cols);
    let id = ui.id().with("cards");
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show_rows(ui, size.y, row_count, |ui, range| {
            for row in range {
                ui.push_id(row, |ui| {
                    ui.horizontal(|ui| {
                        for idx in row * cols..((row + 1) * cols).min(n) {
                            ui.push_id(idx, |ui| paint(ui, idx, size));
                        }
                    });
                });
            }
        });
}

impl Spots {
    pub fn filtered(&mut self) {
        self.subset = true;
    }
    fn ensure(&mut self, v: &View) {
        let signature = format!(
            "{}:{}:{}:{}:{}:{}",
            v.revision,
            v.water,
            v.user["filters"],
            self.only_favs,
            v.now / 60000,
            if self.only_favs {
                v.user["favs"].to_string()
            } else {
                String::new()
            }
        );
        if self.signature == signature {
            return;
        }
        self.signature = signature;
        self.rows = filter(v, self.only_favs);
        let mut counts = BTreeMap::<String, (usize, usize, i64, usize)>::new();
        for (si, ps) in &self.rows {
            for &pi in ps {
                let p = &v.db.spots[*si]["posts"][pi];
                for f in arr(&p["species"]) {
                    let x = counts.entry(s(f).to_owned()).or_default();
                    if x.0 == 0 || x.3 != *si {
                        x.1 += 1;
                        x.3 = *si;
                    }
                    x.0 += 1;
                    x.2 = x.2.max(p["_ts"].as_i64().unwrap_or(0));
                }
            }
        }
        self.species = counts
            .into_iter()
            .map(|(f, (p, c, t, _))| (f, p, c, t))
            .collect();
        self.species.sort_by_cached_key(|r| norm(&r.0));
    }
    pub fn waters(
        &mut self,
        ui: &mut Ui,
        v: &mut View,
        builds: &mut builds::Builds,
        is_builds: bool,
    ) {
        let (mut counts, tips) = (
            HashMap::<String, usize>::new(),
            if is_builds {
                builds.counts_guides(v)
            } else {
                HashMap::new()
            },
        );
        if is_builds {
            counts = builds.counts(v);
        } else {
            self.ensure(v);
            for (si, _) in &self.rows {
                *counts
                    .entry(s(&v.db.spots[*si]["waterbody"]).to_owned())
                    .or_default() += 1;
            }
        }
        let f = &v.user["filters"];
        let level = s(&f["level"]).parse::<u64>().unwrap_or_default();
        let guided = f["buildSource"] == "guide";
        let active = !s(&f["q"]).trim().is_empty()
            || !arr(&f["fish"]).is_empty()
            || !arr(&f["countries"]).is_empty()
            || f["days"] != 0
            || if is_builds {
                !s(&f["budget"]).is_empty() || f["buildSource"] != ""
            } else {
                self.only_favs
            };
        let waters =
            v.db.waters
                .iter()
                .filter(|w| {
                    (level == 0 || w["level"].as_u64().unwrap_or(0) <= level)
                        && (!active || counts.get(s(&w["slug"])).copied().unwrap_or(0) > 0)
                })
                .collect::<Vec<_>>();
        let screen = ui.ctx().screen_rect().size();
        let scenic = v.theme["scene"] != "classic";
        if scenic && screen.x > 680. && screen.y > 600. {
            ui.add_space((screen.y * 0.14).clamp(90., 166.) - 66.);
        }
        let count_text = plural(waters.len(), ["водоём", "водоёма", "водоёмов"]);
        let mut controls = |ui: &mut Ui| {
            egui::Frame::new()
                .fill(colors(ui).bg.gamma_multiply(0.83))
                .inner_margin(5)
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        chrome::filter_button(ui, v);
                        if !is_builds && chrome::favorite(ui, self.only_favs).clicked() {
                            self.only_favs = !self.only_favs;
                        }
                    });
                });
        };
        ui.horizontal_wrapped(|ui| {
            let (n, word) = count_text.split_once(' ').unwrap();
            ui.add_space(if scenic { 12. } else { 0. });
            ui.label(
                RichText::new(n)
                    .font(bold(ui, if scenic { 29. } else { 19. }))
                    .color(colors(ui).accent),
            );
            ui.label(
                RichText::new(word)
                    .font(bold(ui, if scenic { 20. } else { 16. }))
                    .color(Color32::WHITE),
            );
            if screen.x >= 760. {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), controls);
            } else {
                controls(ui);
            }
        });
        if is_builds {
            builds.options(ui, v);
        }
        ui.add_space(6.);
        cells(ui, waters.len(), Grid::Waters, |ui, idx, size| {
            let wb = waters[idx];
            let slug = s(&wb["slug"]);
            let name = s(&wb["name"]);
            let n = counts.get(slug).copied().unwrap_or(0);
            let guides = tips.get(slug).copied().unwrap_or(0);
            let line = if is_builds {
                if guided {
                    plural(guides, ["рекомендация", "рекомендации", "рекомендаций"])
                } else {
                    plural(n.saturating_sub(guides), ["сборка", "сборки", "сборок"])
                }
            } else {
                count(n)
            };
            let (r, response) = water_tile(ui, v.images, size, slug, name, Some(&line));
            let level = wb["level"].as_u64().unwrap_or_default();
            let level = if level == 0 {
                "Любой уровень".into()
            } else {
                format!("{level} ур.")
            };
            badge(ui, r.min + vec2(14., 14.), &level, colors(ui).accent);
            if guides > 0 && !guided {
                let y = if r.width() < 236. && level == "Любой уровень" {
                    41.
                } else {
                    14.
                };
                badge(
                    ui,
                    r.right_top() + vec2(-102., y),
                    &format!("NEREST · {guides}"),
                    colors(ui).water,
                );
            }
            if response.clicked() {
                v.action = Action::Water(slug.into());
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, v: &mut View, map: &mut map::Map, mode: &str) {
        self.ensure(v);
        ui.horizontal_wrapped(|ui| {
            if mode == "fish" {
                ui.heading(format!("Виды рыб   ·   {}", self.species.len()));
            } else {
                ui.heading(count(self.rows.len()));
            }
            if chrome::favorite(ui, self.only_favs).clicked() {
                self.only_favs = !self.only_favs;
            }
            if mode == "spots" {
                let sort = &mut v.user["filters"]["sort"];
                let choices = [
                    ("name", "По координатам"),
                    ("recent", "По дате"),
                    ("posts", "По числу постов"),
                    ("hot", "По актуальности"),
                ];
                egui::ComboBox::from_id_salt("sort")
                    .selected_text(
                        choices
                            .iter()
                            .find(|r| r.0 == sort)
                            .unwrap_or(&choices[0])
                            .1,
                    )
                    .show_ui(ui, |ui| {
                        for (k, name) in choices {
                            if ui.selectable_label(k == sort, name).clicked() {
                                *sort = json!(k);
                            }
                        }
                    });
            }
        });
        if mode == "map" {
            map.show(ui, v, &self.rows);
            return;
        }
        if mode == "fish" {
            cells(ui, self.species.len(), Grid::Fish, |ui, idx, size| {
                let (name, p, c, last) = &self.species[idx];
                let (r, response) = tile(ui, size);
                let pic =
                    Rect::from_min_max(r.min + vec2(12., 8.), r.right_bottom() - vec2(12., 82.));
                ui.painter().rect_filled(r, 10, colors(ui).raised);
                gradient(
                    ui,
                    Rect::from_min_max(r.min + vec2(1., 10.), r.right_bottom() - vec2(1., 42.)),
                    colors(ui).raised,
                    colors(ui).panel,
                );
                ui.painter().rect_filled(
                    Rect::from_min_max(r.left_bottom() - vec2(0., 42.), r.max),
                    egui::CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 10,
                        se: 10,
                    },
                    colors(ui).panel,
                );
                v.images.draw(ui, &fish_img(name), pic, false);
                caption(
                    ui,
                    r.left_bottom() + vec2(14., -76.),
                    name,
                    r.width() - 26.,
                    16.,
                    2,
                    colors(ui).text,
                );
                caption(
                    ui,
                    r.left_bottom() + vec2(14., -30.),
                    &format!("{}   ·   {}", posts(*p), count(*c)),
                    r.width() - 67.,
                    12.5,
                    1,
                    colors(ui).muted,
                );
                let time = msk(*last, "%d.%m");
                ui.painter().text(
                    r.right_bottom() - vec2(12., 22.),
                    Align2::RIGHT_CENTER,
                    time,
                    FontId::proportional(12.5),
                    colors(ui).water,
                );
                outline(ui, r, &response);
                if response.on_hover_text(name).clicked() {
                    v.action = Action::Fish(name.clone());
                }
            });
        } else {
            cells(ui, self.rows.len(), Grid::Spots, |ui, idx, size| {
                let (si, ps) = &self.rows[idx];
                let spot = &v.db.spots[*si];
                let a = activity(spot, ps, v.now);
                let (r, response) = tile(ui, size);
                let top = Rect::from_min_size(r.min, vec2(r.width(), r.height() - 126.));
                rounded_cover(ui, v.images, &format!("waterbodies/{}.webp", v.water), top);
                gradient(
                    ui,
                    Rect::from_min_max(top.left_bottom() - vec2(0., 58.), top.max),
                    Color32::TRANSPARENT,
                    colors(ui).bg,
                );
                ui.painter().text(
                    top.left_bottom() + vec2(14., -20.),
                    Align2::LEFT_CENTER,
                    position(spot),
                    bold(ui, 21.),
                    colors(ui).accent,
                );
                let fav = arr(&v.user["favs"]).contains(&spot["id"]);
                let star = Rect::from_min_size(r.right_top() + vec2(-43., 9.), vec2(34., 34.));
                ui.painter()
                    .rect_filled(star, 17, colors(ui).bg.gamma_multiply(0.9));
                ui.painter().text(
                    star.center(),
                    Align2::CENTER_CENTER,
                    if fav { "★" } else { "☆" },
                    FontId::proportional(20.),
                    if fav {
                        colors(ui).accent
                    } else {
                        colors(ui).muted
                    },
                );
                let names = species(spot, ps);
                caption(
                    ui,
                    top.left_bottom() + vec2(14., 10.),
                    &names.join(" · "),
                    r.width() - 28.,
                    16.,
                    2,
                    colors(ui).text,
                );
                let status = if !spot["map"].is_null() && !valid_marker(spot) {
                    "  ·  Вне карты"
                } else if v.user["notes"][s(&spot["id"])].is_object() {
                    "  ·  Заметка"
                } else {
                    ""
                };
                caption(
                    ui,
                    top.left_bottom() + vec2(14., 61.),
                    &format!("Актуальность  {}/100{status}", a.score),
                    r.width() - 28.,
                    14.,
                    1,
                    colors(ui).accent,
                );
                caption(
                    ui,
                    top.left_bottom() + vec2(14., 90.),
                    &format!(
                        "{}   ·   {}",
                        posts(ps.len()),
                        msk(a.latest, "%d.%m.%Y  %H:%M")
                    ),
                    r.width() - 28.,
                    14.,
                    1,
                    colors(ui).muted,
                );
                outline(ui, r, &response);
                if response.clicked() {
                    if response
                        .interact_pointer_pos()
                        .is_some_and(|p| star.contains(p))
                    {
                        toggle(v, &spot["id"])
                    } else {
                        v.action = Action::Spot(*si);
                    }
                }
            });
        }
    }

    pub fn fish(&mut self, ui: &mut Ui, v: &mut View, fish: &str, only: Option<usize>) {
        self.ensure(v);
        let mut feed = vec![];
        for (si, ids) in &self.rows {
            if only.is_some_and(|i| i != *si) {
                continue;
            }
            for &pi in ids {
                if arr(&v.db.spots[*si]["posts"][pi]["species"])
                    .iter()
                    .any(|f| f == fish)
                {
                    feed.push((*si, pi));
                }
            }
        }
        feed.sort_by_key(|&(si, pi)| Reverse(v.db.spots[si]["posts"][pi]["_ts"].as_i64()));
        ui.horizontal_wrapped(|ui| {
            ui.heading(fish);
            ui.colored_label(colors(ui).muted, posts(feed.len()));
            if let Some(i) = only
                && ui
                    .button(format!("{}   ×", position(&v.db.spots[i])))
                    .clicked()
            {
                v.action = Action::Fish(fish.into());
            }
            let fresh = v.db.fresh(v.water, fish, v.now);
            if ui
                .button(
                    RichText::new(format!("Актуальность точек  ·  {fresh} за неделю"))
                        .color(colors(ui).accent),
                )
                .clicked()
            {
                v.action = Action::Grounds(v.water.into(), fish.into());
            }
        });
        if !feed.is_empty() {
            ui.collapsing("Сводка по рыбе", |ui| {
                for (key, label) in [
                    ("bait", "Наживка"),
                    ("clip", "Клипса"),
                    ("depth", "Глубина"),
                    ("speed", "Скорость"),
                    ("method", "Снасть"),
                ] {
                    let mut tally = BTreeMap::new();
                    for &(si, pi) in &feed {
                        let k = value(&v.db.spots[si]["posts"][pi], key);
                        if !k.is_empty() {
                            *tally.entry(k).or_insert(0) += 1;
                        }
                    }
                    let mut list = tally.into_iter().collect::<Vec<_>>();
                    list.sort_by_key(|r| Reverse(r.1));
                    if !list.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(colors(ui).muted, label);
                            for (name, n) in list.iter().take(4) {
                                ui.label(format!("{name}  ({n})"));
                            }
                        });
                    }
                }
            });
        }
        feed_grid(ui, v, &feed);
    }
    pub fn spot(&mut self, ui: &mut Ui, v: &mut View, si: usize) {
        self.ensure(v);
        let spot = &v.db.spots[si];
        let id = &spot["id"];
        let sid = s(id);
        let all = arr(&spot["posts"]);
        let selected = self.rows.iter().find(|r| r.0 == si).map(|r| &r.1);
        let use_all = !self.subset || selected.is_none_or(|x| x.is_empty());
        let feed = if use_all {
            (0..all.len()).map(|i| (si, i)).collect::<Vec<_>>()
        } else {
            selected.unwrap().iter().map(|&pi| (si, pi)).collect()
        };
        ui.horizontal_wrapped(|ui| {
            ui.heading(format!(
                "{}   ·   {}",
                s(&spot["waterbodyName"]),
                position(spot)
            ));
            if ui
                .button(if arr(&v.user["favs"]).contains(id) {
                    "★  В избранном"
                } else {
                    "☆  В избранное"
                })
                .clicked()
            {
                toggle(v, id);
            }
            copy(ui, v, spot);
            if let Some((_, pi)) = feed.first()
                && ui.button("Для чата").clicked()
            {
                ui.ctx().copy_text(super::post::share_text(spot, &all[*pi]));
                v.action = Action::Toast("Данные последнего поста скопированы".into());
            }
            if let Some(url) = spot["url"]
                .as_str()
                .filter(|x| x.starts_with("https://rf4-map.ru/"))
            {
                ui.hyperlink_to("RF4Map ↗", url);
            }
        });
        let mut note = s(&v.user["notes"][sid]["t"]).to_owned();
        if ui
            .add(
                egui::TextEdit::multiline(&mut note)
                    .hint_text("Моя заметка на этой точке…")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .char_limit(4096),
            )
            .changed()
        {
            if note.trim().is_empty() {
                v.user["notes"].as_object_mut().unwrap().remove(sid);
            } else {
                v.user["notes"][sid] = json!({"t":note,"ts":v.now});
            }
            self.signature.clear();
            v.dirty = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(posts(feed.len()));
            if let Some(ids) = selected
                && ids.len() < all.len()
                && ui
                    .selectable_label(!self.subset, "Показать все посты")
                    .clicked()
            {
                self.subset = !self.subset;
            }
            ui.collapsing("Все виды", |ui| {
                ui.label(species(spot, &(0..all.len()).collect::<Vec<_>>()).join(" · "));
            });
        });
        feed_grid(ui, v, &feed);
    }
}
fn species(spot: &Value, indices: &[usize]) -> Vec<String> {
    let mut tally = BTreeMap::new();
    for &pi in indices {
        for name in arr(&spot["posts"][pi]["species"]) {
            *tally.entry(s(name)).or_insert(0usize) += 1;
        }
    }
    let mut sorted = tally.into_iter().collect::<Vec<_>>();
    sorted.sort_by_key(|r| Reverse(r.1));
    sorted.into_iter().map(|(f, _)| f.to_owned()).collect()
}
fn copy(ui: &mut Ui, v: &mut View, spot: &Value) {
    if !s(&spot["coord"]).is_empty() && ui.button("Скопировать").clicked() {
        ui.ctx().copy_text(s(&spot["coord"]).to_owned());
        v.action = Action::Toast(format!("Скопировано   {}", position(spot)));
    }
}
fn toggle(v: &mut View, id: &Value) {
    let favs = v.user["favs"].as_array_mut().unwrap();
    if favs.contains(id) {
        favs.retain(|f| f != id)
    } else {
        favs.push(id.clone())
    }
    v.dirty = true;
}
fn feed_grid(ui: &mut Ui, v: &mut View, items: &[(usize, usize)]) {
    cells(ui, items.len(), Grid::Feed, |ui, idx, size| {
        let (si, pi) = items[idx];
        let spot = &v.db.spots[si];
        let p = &spot["posts"][pi];
        let (r, response) = tile(ui, size);
        let image = Rect::from_min_size(r.min, vec2(r.width(), r.height() - 180.));
        let photos = arr(&p["media"]);
        let key = s(&p["media"][0]);
        if key.is_empty() || v.images.failed(key) || !v.images.loaded(key) {
            rounded_cover(
                ui,
                v.images,
                &format!("waterbodies/{}.webp", s(&spot["waterbody"])),
                image,
            );
        }
        if key.is_empty() || v.images.failed(key) {
            badge(
                ui,
                r.min + vec2(12., 12.),
                if key.is_empty() {
                    "Без фото"
                } else {
                    "Фото недоступно"
                },
                colors(ui).text,
            );
        } else {
            rounded_cover(ui, v.images, key, image);
            if !photos.is_empty() {
                badge(
                    ui,
                    image.right_bottom() - vec2(89., 38.),
                    &format!("{} фото", photos.len()),
                    colors(ui).text,
                );
            }
        }
        let start = pos2(r.left() + 14., image.bottom() + 11.);
        let width = r.width() - 28.;
        let copy = (!s(&spot["coord"]).is_empty()).then(|| {
            let rect =
                Rect::from_min_size(egui::pos2(r.right() - 111., start.y - 2.), vec2(98., 28.));
            if ui
                .place(
                    rect,
                    egui::Button::new(RichText::new("Копировать").size(12.)).fill(colors(ui).panel),
                )
                .on_hover_text("Копировать координаты")
                .clicked()
            {
                ui.ctx().copy_text(position(spot).to_owned());
                v.action = Action::Toast(format!("Скопировано   {}", position(spot)));
            }
            rect
        });
        caption(
            ui,
            start,
            &format!("{}   ·   {}", position(spot), s(&spot["waterbodyName"])),
            width - if copy.is_some() { 104. } else { 0. },
            16.,
            1,
            colors(ui).accent,
        );
        let names = arr(&p["species"])
            .iter()
            .map(s)
            .collect::<Vec<_>>()
            .join(", ");
        caption(
            ui,
            start + vec2(0., 32.),
            &names,
            width,
            16.,
            2,
            colors(ui).text,
        );
        let facts = [
            ("clip", "Клипса"),
            ("depth", "Глубина"),
            ("bait", ""),
            ("lure", ""),
            ("rig", ""),
        ]
        .into_iter()
        .filter_map(|(k, label)| {
            let val = value(p, k);
            (!val.is_empty()).then(|| format!("{label} {val}").trim().to_owned())
        })
        .take(3)
        .collect::<Vec<_>>()
        .join("   ·   ");
        caption(
            ui,
            start + vec2(0., 80.),
            if facts.is_empty() {
                s(&p["comment"])
            } else {
                &facts
            },
            width,
            14.,
            2,
            colors(ui).muted,
        );
        let source = if p["source"] == "farmtrof" {
            "ФармТроф"
        } else {
            "RF4Map"
        };
        let stamp = msk(p["_ts"].as_i64().unwrap_or_default(), "%d.%m.%Y   %H:%M");
        caption(
            ui,
            r.left_bottom() + vec2(14., -30.),
            &format!("{source}    ·    {stamp} МСК"),
            width,
            13.,
            1,
            colors(ui).muted,
        );
        outline(ui, r, &response);
        if response.clicked()
            && !copy.is_some_and(|rect| {
                response
                    .interact_pointer_pos()
                    .is_some_and(|p| rect.contains(p))
            })
        {
            v.action = Action::Post(si, pi, 0);
        }
    });
}

pub(super) fn grounds(ui: &mut Ui, v: &mut View, slug: &str, fish: &str) {
    let key = fish_key(fish);
    let name = v.db.names.get(&key).map(String::as_str).unwrap_or(fish);
    ui.heading(format!("{name}   ·   {}", v.db.name(slug)));
    ui.colored_label(
        colors(ui).muted,
        "За всё время. Баллы учитывают свежесть, авторов и повторные публикации за неделю.",
    );
    let mut list =
        v.db.grounds
            .get(&key)
            .into_iter()
            .flatten()
            .map(|(si, ids)| {
                let spot = &v.db.spots[*si];
                (
                    spot["waterbody"] != slug,
                    *si,
                    ids,
                    activity(spot, ids, v.now),
                )
            })
            .collect::<Vec<_>>();
    list.sort_by_key(|(other, _, _, a)| (*other, Reverse(a.score), Reverse(a.latest)));
    let count = list.iter().take_while(|r| !r.0).count();
    if count == 0 {
        ui.colored_label(GOLD, "На выбранном водоёме пока нет подходящих точек.");
    }
    ScrollArea::vertical().id_salt(v.page).show(ui, |ui| {
        let mut row = |ui: &mut Ui, i: usize| {
            let (_, si, indices, a) = &list[i];
            let spot = &v.db.spots[*si];
            let water = s(&spot["waterbody"]);
            let p = &spot["posts"][indices[0]];
            ui.push_id(i, |ui| {
                let frame = card(ui).fill(colors(ui).panel).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(RichText::new(position(spot)).size(20.)).clicked() {
                            v.action = Action::FilterSpot(water.into(), name.into(), *si);
                        }
                        copy(ui, v, spot);
                        ui.strong(v.db.name(water));
                        ui.colored_label(colors(ui).accent, format!("{} / 100", a.score))
                            .on_hover_text(format!(
                                "За неделю постов {}, авторов {}, дней {}",
                                a.recent, a.authors, a.days
                            ));
                        ui.colored_label(
                            colors(ui).muted,
                            format!(
                                "{}   ·   {}",
                                posts(indices.len()),
                                msk(a.latest, "%d.%m.%Y %H:%M")
                            ),
                        );
                        if ui.button("Последний пост").clicked() {
                            v.action = Action::Post(*si, indices[0], 0);
                        }
                    });
                    for (label, kinds) in [
                        ("Клипса", &["clip"][..]),
                        ("Наживка", &["bait", "lure", "lureset", "dip"][..]),
                        ("Прикормка", &["gbase", "gadd", "gflavor"][..]),
                    ] {
                        let text = kinds
                            .iter()
                            .map(|k| value(p, k))
                            .filter(|x| !x.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        if !text.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(colors(ui).muted, label);
                                ui.label(text);
                            });
                        }
                    }
                });
                if v.user["filters"]["tab"] == "spots"
                    && frame.response.contains_pointer()
                    && ui.input(|input| input.pointer.primary_clicked())
                    && matches!(v.action, Action::None)
                {
                    v.action = Action::FilterSpot(water.into(), name.into(), *si);
                }
            });
        };
        for i in 0..count {
            row(ui, i)
        }
        if list.len() > count {
            egui::CollapsingHeader::new(format!("Другие водоёмы  ·  {}", list.len() - count))
                .default_open(count == 0)
                .show(ui, |ui| {
                    for i in count..list.len() {
                        row(ui, i)
                    }
                });
        }
    });
}
