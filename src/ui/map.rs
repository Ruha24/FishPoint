//! Карта текущего водоёма. Позиции хранятся в координатах игры,
//! слои карты и тепловой карты используют одно преобразование экрана.

use super::{ACCENT, Action, BG, DAY, GOLD, MUTED, View, arr, colors, data, images::UV, s};
use egui::{
    Align2, Color32, ColorImage, CursorIcon, FontId, Painter, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, vec2,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    sync::LazyLock,
};

const FRESH: Color32 = Color32::from_rgb(95, 211, 138);
const WEEK: Color32 = Color32::from_rgb(133, 212, 255);
const OLD: Color32 = Color32::from_rgb(141, 167, 180);
const UNIQUE: Color32 = Color32::from_rgb(233, 140, 195);
const ME: Color32 = Color32::from_rgb(243, 79, 99);

#[derive(Clone, Copy)]
struct Calibration {
    base: Vec2,
    slope: Vec2,
}

impl Calibration {
    fn new(water: &Value) -> Option<Self> {
        let fit = &water["mapFit"];
        let base = vec2(fit["bx"].as_f64()? as f32, fit["by"].as_f64()? as f32);
        let slope = vec2(fit["kx"].as_f64()? as f32, fit["ky"].as_f64()? as f32);
        (base.is_finite() && slope.is_finite() && slope.x != 0.0 && slope.y != 0.0)
            .then_some(Self { base, slope })
    }

    fn location(self, input: &str) -> Option<Vec2> {
        let (x, y) = coordinates(input)?;
        let uv = self.base + self.slope * vec2(x as f32, y as f32);
        UV.contains(uv.to_pos2()).then_some(uv)
    }

    fn game(self, uv: Vec2) -> Option<String> {
        if !UV.contains(uv.to_pos2()) {
            return None;
        }
        let xy = (uv - self.base) / self.slope;
        let (x, y) = (xy.x.round() as i32, xy.y.round() as i32);
        ((0..=999).contains(&x) && (0..=999).contains(&y)).then(|| format!("{x}:{y}"))
    }
}

fn coordinates(input: &str) -> Option<(u32, u32)> {
    static RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^([0-9]{1,3})\s*[:.,\s-]\s*([0-9]{1,3})$").unwrap());
    let groups = RE.captures(input.trim())?;
    Some((groups[1].parse().ok()?, groups[2].parse().ok()?))
}

struct Marker {
    index: usize,
    uv: Vec2,
    count: usize,
    score: u32,
    color: Color32,
    area: bool,
    favorite: bool,
    trophy: bool,
    unique: bool,
    radius: f32,
}

impl Marker {
    fn weight(&self) -> f32 {
        self.score as f32 + 0.05 * self.count as f32
    }

    fn paint(&self, p: &Painter, center: Pos2, focus: bool, heat: bool) {
        let r = self.radius;
        let color = if heat && !focus {
            self.color.gamma_multiply(0.65)
        } else {
            self.color
        };
        let corner = if self.area { 4.0 } else { r };
        let rect = Rect::from_center_size(center, Vec2::splat(2.0 * r));
        if self.favorite || focus {
            p.rect_stroke(
                rect.expand(3.0),
                corner + 3.0,
                Stroke::new(2.0_f32, if focus { ACCENT } else { Color32::WHITE }),
                StrokeKind::Inside,
            );
        }
        p.rect(
            rect,
            corner,
            color,
            Stroke::new(1.7_f32, BG),
            StrokeKind::Inside,
        );
        if self.count > 1 {
            p.text(
                center,
                Align2::CENTER_CENTER,
                self.count.to_string(),
                FontId::proportional(11.5),
                BG,
            );
        }
        for (active, offset, glyph, color) in [
            (self.trophy, 1.0, "★", GOLD),
            (self.unique, -1.0, "◆", UNIQUE),
        ] {
            if active {
                let badge = center + vec2(offset * r, -r) * 0.84;
                p.circle_filled(badge, 6.6, BG);
                p.text(
                    badge,
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::proportional(10.),
                    color,
                );
            }
        }
    }

    fn tip(&self, spot: &Value, indices: &[usize]) -> String {
        let mut species = HashMap::<&str, usize>::new();
        for &idx in indices {
            for fish in arr(&spot["posts"][idx]["species"]) {
                *species.entry(s(fish)).or_default() += 1;
            }
        }
        let mut ranked = species.into_iter().collect::<Vec<_>>();
        ranked.sort_unstable_by_key(|&(fish, n)| (std::cmp::Reverse(n), fish));
        let list = ranked
            .iter()
            .take(4)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join(" · ");
        let mut tip = format!(
            "{}  {}\n{}\nПостов {}   ·   Актуальность {} / 100",
            s(&spot["waterbodyName"]),
            s(&spot["label"]),
            list,
            self.count,
            self.score
        );
        if let Some(&post) = indices.first() {
            for (name, k) in [("Клипса", "clip"), ("Глубина", "depth")] {
                let value = data::value(&spot["posts"][post], k);
                if !value.is_empty() {
                    tip += &format!("\n{name}  {value}");
                }
            }
        }
        tip
    }
}

fn heat(markers: &[Marker], size: Vec2) -> ColorImage {
    let factor = 900.0 / size.x.max(size.y);
    let w = (size.x * factor).round().max(1.0) as usize;
    let h = (size.y * factor).round().max(1.0) as usize;
    let mut alpha = vec![0.0f32; w * h];
    let radius = (w.min(h) as f32 * 0.05).max(10.0);
    let max = markers.iter().map(Marker::weight).fold(1e-6, f32::max);
    for marker in markers {
        let center = marker.uv * vec2(w as f32, h as f32);
        let intensity = 0.2 + 0.8 * (marker.weight() / max).sqrt();
        for y in (center.y - radius) as usize..h.min((center.y + radius).ceil() as usize) {
            for x in (center.x - radius) as usize..w.min((center.x + radius).ceil() as usize) {
                let strength =
                    1.0 - (vec2(x as f32 + 0.5, y as f32 + 0.5) - center).length() / radius;
                if strength > 0.0 {
                    let a = &mut alpha[y * w + x];
                    *a += (1.0 - *a) * strength * intensity;
                }
            }
        }
    }
    let pixels = alpha
        .into_iter()
        .map(|a| {
            if a == 0.0 {
                return Color32::TRANSPARENT;
            }
            let (low, high, t) = if a < 0.5 {
                ([79., 179., 201.], [233., 180., 76.], 2. * a)
            } else {
                ([233., 180., 76.], [232., 76., 61.], 2. * a - 1.)
            };
            let channel = |i: usize| (low[i] + t * (high[i] - low[i])).round() as u8;
            Color32::from_rgba_unmultiplied(
                channel(0),
                channel(1),
                channel(2),
                (a * 382.5).min(230.) as u8,
            )
        })
        .collect();
    ColorImage::new([w, h], pixels)
}

#[derive(Default)]
pub(super) struct Map {
    slug: String,
    zoom: f32,
    offset: Vec2,
    input: String,
    saved: String,
    hash: Option<u64>,
    markers: Vec<Marker>,
    unplaced: usize,
    heat: Option<TextureHandle>,
}

impl Map {
    fn fit(&mut self) {
        self.zoom = 1.0;
        self.offset = Vec2::ZERO;
    }

    fn scale(&mut self, k: f32, anchor: Vec2, fit: f32) {
        let next = (self.zoom * k).clamp(0.8, (6. / fit).max(1.0));
        self.offset = anchor + (self.offset - anchor) * (next / self.zoom);
        self.zoom = next;
    }

    fn refresh(&mut self, v: &View, spots: &[(usize, Vec<usize>)]) {
        let mut state = DefaultHasher::new();
        (v.water, v.revision, v.now / 60000, spots).hash(&mut state);
        for id in arr(&v.user["favs"]) {
            s(id).hash(&mut state);
        }
        let signature = state.finish();
        if self.hash == Some(signature) {
            return;
        }
        self.hash = Some(signature);
        self.heat = None;
        self.markers.clear();
        self.unplaced = 0;
        for (idx, posts) in spots {
            let spot = &v.db.spots[*idx];
            if spot["waterbody"] != v.water || posts.is_empty() {
                continue;
            }
            if !data::valid_marker(spot) {
                self.unplaced += 1;
                continue;
            }
            let activity = data::activity(spot, posts, v.now);
            let age = v.now - activity.latest;
            let color = if age < 3 * DAY {
                FRESH
            } else if age < 30 * DAY {
                WEEK
            } else {
                OLD
            };
            let has = |flag: &str| {
                posts
                    .iter()
                    .any(|&i| arr(&spot["posts"][i]["flags"]).iter().any(|f| f == flag))
            };
            let uv = vec2(
                spot["map"]["fx"].as_f64().unwrap() as f32,
                spot["map"]["fy"].as_f64().unwrap() as f32,
            );
            self.markers.push(Marker {
                index: *idx,
                uv,
                count: posts.len(),
                score: activity.score,
                color,
                area: spot["isArea"] == true,
                favorite: arr(&v.user["favs"]).contains(&spot["id"]),
                trophy: has("трофей"),
                unique: has("уникальная"),
                radius: 8.0,
            });
        }
        self.markers.sort_by_key(|m| m.count);
        let max = self.markers.last().map_or(1, |m| m.count) as f32;
        for marker in &mut self.markers {
            marker.radius = 8.0 + 7.0 * (marker.count as f32 / max).sqrt();
        }
    }

    fn save_position(&mut self, v: &mut View, c: Option<String>) {
        if let Some(pos) = c {
            v.user["me"][v.water] = json!(pos);
        } else if let Some(me) = v.user["me"].as_object_mut() {
            me.remove(v.water);
        }
        self.saved = s(&v.user["me"][v.water]).to_owned();
        self.input.clone_from(&self.saved);
        v.dirty = true;
    }

    fn toolbar(&mut self, ui: &mut Ui, v: &mut View, fit: Option<Calibration>) -> (f32, bool) {
        let mut factor = 1.0;
        let mut center = false;
        ui.horizontal_wrapped(|ui|{
            if ui.button("−").on_hover_text("Отдалить").clicked(){factor=1.0/1.4;}
            if ui.button("+").on_hover_text("Приблизить").clicked(){factor=1.4;}
            if ui.button("Вся карта").clicked(){self.fit();}
            if ui.selectable_label(v.user["heat"]==true,"Тепловая карта")
                .on_hover_text("Тёплые цвета обозначают места с более свежими и частыми постами").clicked(){
                v.user["heat"]=json!(v.user["heat"]!=true);
                v.dirty=true;
            }
            ui.separator();
            if let Some(fit)=fit {
                ui.label("Я здесь");
                let field=ui.add(egui::TextEdit::singleline(&mut self.input).desired_width(80.0).hint_text("60:112").char_limit(14));
                let enter=field.lost_focus() && ui.input(|i|i.key_pressed(egui::Key::Enter));
                if ui.button("К метке").on_hover_text("Поставить метку и перейти к ней").clicked() || enter {
                    if let Some((x,y))=coordinates(&self.input) {
                        let c=format!("{x}:{y}");
                        if fit.location(&c).is_some(){
                            self.save_position(v,Some(c));
                            center=true;
                        } else {v.action=Action::Toast("Эти координаты за границами карты".into());}
                    } else {v.action=Action::Toast("Введите координаты, например 60:112".into());}
                }
                if ui.button("×").on_hover_text("Убрать мою метку").clicked(){self.save_position(v,None);}
                ui.separator();
            }
            let mut count=format!("На карте {}",self.markers.len());
            if self.unplaced>0 {count+=&format!(" · без метки {}",self.unplaced);}
            ui.label(RichText::new(count).color(MUTED));
            ui.menu_button("Обозначения",|ui|{
                for (label,color) in [("До 3 дней",FRESH),("До месяца",WEEK),("Больше месяца",OLD)] {
                    ui.colored_label(color,format!("●  {label}"));
                }
                ui.separator();
                for (key,label,color) in [("трофей","★  Трофей",GOLD),("уникальная","◆  Уникальная",UNIQUE)] {
                    let flags=&mut v.user["filters"]["flags"];
                    let active=arr(flags).iter().position(|f| f==key);
                    if ui.selectable_label(active.is_some(),RichText::new(label).color(color)).clicked(){
                        let mut updated=arr(flags).to_vec();
                        if let Some(i)=active {updated.remove(i);} else {updated.push(json!(key));}
                        *flags=json!(updated);
                        v.dirty=true;
                    }
                }
                ui.separator();
                ui.label("Размер и число на метке показывают\nколичество постов.");
                ui.label("Квадрат — точное место неизвестно.\nБелый контур — в избранном.");
                ui.colored_label(ME,"Я — ваша позиция");
                ui.separator();
                ui.label("Колесо меняет масштаб.\nКарта перемещается мышью.\nЛКМ по карте копирует координаты.\nПКМ ставит метку «Я здесь».");
            });
        });
        (factor, center)
    }

    pub fn show(&mut self, ui: &mut Ui, v: &mut View, spots: &[(usize, Vec<usize>)]) {
        let Some(water) = v.db.waters.iter().find(|wb| wb["slug"] == v.water) else {
            return;
        };
        let map = s(&water["mapImg"]);
        if map.is_empty() {
            ui.label("Для этого водоёма карта недоступна.");
            return;
        }
        let natural = vec2(
            water["mapW"].as_f64().unwrap_or(1944.) as f32,
            water["mapH"].as_f64().unwrap_or(1944.) as f32,
        );
        if natural.min_elem() <= 0.0 || !natural.is_finite() {
            return;
        }
        let calibration = Calibration::new(water);
        let saved = s(&v.user["me"][v.water]);
        if self.slug != v.water || self.saved != saved {
            if self.slug != v.water {
                self.fit();
            }
            self.slug = v.water.to_owned();
            self.saved = saved.to_owned();
            self.input.clone_from(&self.saved);
        }
        self.refresh(v, spots);
        let (factor, center) = self.toolbar(ui, v, calibration);
        let size = ui.available_size().max(Vec2::splat(1.0));
        let (response, p) = ui.allocate_painter(size, Sense::click_and_drag());
        let frame = response.rect;
        let fit = (size.x / natural.x).min(size.y / natural.y);
        let hover = response.hover_pos();
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        let me = calibration.and_then(|c| c.location(&self.saved));
        if factor != 1.0 {
            self.scale(factor, Vec2::ZERO, fit);
        }
        if let Some(pos) = hover
            && scroll != 0.0
        {
            self.scale(
                if scroll > 0.0 { 1.2 } else { 1.0 / 1.2 },
                pos - frame.center(),
                fit,
            );
        }
        if center && let Some(me) = me {
            self.zoom = self.zoom.max(fit.recip());
            self.offset = (Vec2::splat(0.5) - me) * natural * (self.zoom * fit);
        }
        let scale = self.zoom * fit;
        let extent = natural * scale;
        self.offset = (self.offset + response.drag_delta()).clamp(-extent * 0.5, extent * 0.5);
        let canvas = Rect::from_center_size(frame.center() + self.offset, extent);
        p.rect_filled(frame, 8.0, colors(ui).bg);
        let key = format!("/assets{map}");
        if let Some((id, _)) = v.images.texture(ui.ctx(), &key, 0) {
            p.image(id, canvas, UV, Color32::WHITE);
        } else {
            let status = if v.images.failed(&key) {
                "Карта недоступна. Проверьте подключение к интернету."
            } else {
                "Загружаем карту…"
            };
            p.text(
                frame.center(),
                Align2::CENTER_CENTER,
                status,
                FontId::proportional(16.0),
                colors(ui).muted,
            );
            return;
        }
        let enabled = v.user["heat"] == true;
        if enabled && !self.markers.is_empty() {
            let layer = self.heat.get_or_insert_with(|| {
                ui.ctx().load_texture(
                    "activity",
                    heat(&self.markers, natural),
                    TextureOptions::LINEAR,
                )
            });
            p.image(layer.id(), canvas, UV, Color32::WHITE);
        }
        let at = |uv: Vec2| canvas.min + uv * canvas.size();
        let target = hover.and_then(|pos| {
            self.markers
                .iter()
                .rev()
                .find(|m| pos.distance(at(m.uv)) <= m.radius + 2.0)
        });
        for marker in &self.markers {
            let point = at(marker.uv);
            if frame.expand(24.).contains(point) && !target.is_some_and(|t| t.index == marker.index)
            {
                marker.paint(&p, point, false, enabled);
            }
        }
        if let Some(marker) = target {
            marker.paint(&p, at(marker.uv), true, enabled);
        }
        if let Some(uv) = me {
            let point = at(uv);
            p.circle(point, 12.0, ME, Stroke::new(2.0_f32, Color32::WHITE));
            p.text(
                point,
                Align2::CENTER_CENTER,
                "Я",
                FontId::proportional(13.0),
                Color32::WHITE,
            );
        }
        let mut position = None;
        if let Some(pos) = hover {
            let coord = calibration.and_then(|c| c.game((pos - canvas.min) / canvas.size()));
            if let Some(text) = coord {
                let rect = Rect::from_min_size(frame.min + Vec2::splat(10.), vec2(93., 29.));
                p.rect_filled(rect, 7.0, colors(ui).panel);
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &text,
                    FontId::proportional(15.0),
                    colors(ui).text,
                );
                if response.secondary_clicked() {
                    position = Some(text);
                } else if response.clicked() && target.is_none() {
                    ui.ctx().copy_text(text.clone());
                    v.action = Action::Toast(format!("Скопировано {text}"));
                }
            }
        }
        if let Some(marker) = target {
            if response.clicked() {
                v.action = Action::Spot(marker.index);
            }
            if let Some((_, posts)) = spots.iter().find(|(i, _)| *i == marker.index) {
                let tip = marker.tip(&v.db.spots[marker.index], posts);
                response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text_at_pointer(tip);
            }
        } else {
            response.on_hover_cursor(CursorIcon::Grab);
        }
        if position.is_some() {
            self.save_position(v, position);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates_roundtrip_and_bounds() {
        let calibration = Calibration::new(
            &json!({"mapFit":{"bx":-0.2940866,"kx":0.0079719,"by":1.2956831,"ky":-0.007972}}),
        )
        .unwrap();
        for pos in ["114:106", "114 106", " 114 , 106 ", "114-106", "114.106"] {
            let uv = calibration.location(pos).unwrap();
            assert_eq!(calibration.game(uv).as_deref(), Some("114:106"));
        }
        assert!(calibration.location("999:999").is_none());
        assert!(calibration.game(vec2(-0.2, 0.3)).is_none());
        assert!(coordinates("1234:56").is_none());
    }
    #[test]
    fn zoom_preserves_pointer() {
        let mut map = Map::default();
        map.fit();
        let pos = vec2(129., 294.);
        map.scale(1.2, pos, 0.4);
        assert!(((pos - map.offset) / map.zoom - pos).length() < 0.001);
    }
}
