//! Потоки декодируют оригиналы. Только UI владеет текстурами и никогда не ждёт сеть.

use crate::{assets::Assets, photos::Photos};
use egui::{
    Color32, ColorImage, Context, Rect, TextureHandle, TextureId, TextureOptions, Ui, Vec2, pos2,
    vec2,
};
use image::{ImageDecoder, ImageReader, Limits, imageops::FilterType};
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const TEXTURE_BUDGET: usize = 192 << 20;
const MAX_INPUT_PIXELS: u64 = 32_000_000;
const MAX_TEXTURE_PIXELS: u64 = 16_777_216;
pub(super) const UV: Rect = Rect {
    min: egui::Pos2::ZERO,
    max: egui::Pos2::new(1.0, 1.0),
};

struct Request {
    ctx: Context,
    key: String,
    edge: u32,
    device_limit: u32,
    journal: Option<JournalSource>,
}

enum JournalSource {
    Draft(Arc<Vec<u8>>),
    Saved(PathBuf),
}

struct Decoded {
    pixels: ColorImage,
    natural: Vec2,
    // Готов либо исходный кадр, либо наибольшая версия для этого устройства.
    complete: bool,
}

struct Ready {
    key: String,
    decoded: Option<Decoded>,
}

struct Texture {
    handle: TextureHandle,
    natural: Vec2,
    edge: u32,
    used: u64,
    bytes: usize,
}

fn is_photo(key: &str) -> bool {
    key.starts_with("https://rr4farmtrof.com/media/")
        || key.starts_with("/media/")
        || key.starts_with("/photos/")
}

fn digest(key: &str) -> &str {
    key.rsplit('/')
        .next()
        .unwrap_or_default()
        .split('.')
        .next()
        .unwrap_or_default()
}

fn dimensions(width: u32, height: u32, requested: u32, max_side: u32) -> Option<(u32, bool)> {
    let count = u64::from(width) * u64::from(height);
    if count == 0 || count > MAX_INPUT_PIXELS || max_side == 0 {
        return None;
    }
    let edge = width.max(height);
    let scale = (MAX_TEXTURE_PIXELS as f64 / count as f64).sqrt().min(1.0);
    let cap = ((edge as f64 * scale).floor() as u32).min(max_side);
    let complete = requested == 0 || requested >= cap;
    Some((if complete { cap } else { requested }, complete))
}

fn decode(data: &[u8], edge: u32, device_limit: u32) -> Option<Decoded> {
    let reader = || {
        ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .ok()
    };
    let (w, h) = reader()?.into_dimensions().ok()?;
    let (target, complete) = dimensions(w, h, edge, device_limit)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(160 << 20);
    let mut reader = reader()?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    let (w, h) = (image.width(), image.height());
    let rgba = if target < w.max(h) {
        image
            .resize(target, target, FilterType::Lanczos3)
            .into_rgba8()
    } else {
        image.into_rgba8()
    };
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(Decoded {
        pixels: ColorImage::from_rgba_unmultiplied(size, &rgba),
        natural: vec2(w as f32, h as f32),
        complete,
    })
}

fn load(job: &Request, photos: &Photos, assets: &Assets) -> Option<Decoded> {
    let decode = |bytes: &[u8]| decode(bytes, job.edge, job.device_limit);
    let key = job.key.as_str();
    if let Some(id) = key.strip_prefix("/journal/") {
        return match job.journal.as_ref()? {
            JournalSource::Draft(data) => decode(data),
            JournalSource::Saved(dir) => decode(&crate::journal_photos::read(dir, id).ok()?),
        };
    }
    if let Some(asset) = key.strip_prefix("/assets/") {
        decode(&assets.get(asset)?.1)
    } else if is_photo(key) {
        // Photos повторно проверяет хеш по текущей базе и загружает оригинал без авторизации.
        decode(&photos.get(digest(key))?.1)
    } else {
        decode(crate::web(key.trim_start_matches('/'))?)
    }
}

struct Pool {
    sender: Sender<Request>,
    capacity: usize,
    busy: HashSet<String>,
}

impl Pool {
    fn new(
        capacity: usize,
        ready: Sender<Ready>,
        photos: &Arc<Photos>,
        assets: &Arc<Assets>,
    ) -> Self {
        let (sender, jobs) = mpsc::channel::<Request>();
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..capacity {
            let (jobs, ready, photos, assets) =
                (jobs.clone(), ready.clone(), photos.clone(), assets.clone());
            thread::spawn(move || {
                loop {
                    let next = jobs.lock().unwrap().recv();
                    let Ok(job) = next else { break };
                    let decoded = load(&job, &photos, &assets);
                    if ready
                        .send(Ready {
                            key: job.key,
                            decoded,
                        })
                        .is_err()
                    {
                        break;
                    }
                    job.ctx.request_repaint();
                }
            });
        }
        Self {
            sender,
            capacity,
            busy: HashSet::new(),
        }
    }

    fn request(&mut self, ctx: &Context, key: &str, edge: u32, journal: Option<JournalSource>) {
        // Не ставим в очередь длинный список обложек. Как только слот
        // освободится, новый кадр UI запросит только ещё видимые карточки.
        if self.busy.len() >= self.capacity || self.busy.contains(key) {
            return;
        }
        let task = Request {
            ctx: ctx.clone(),
            key: key.to_owned(),
            edge,
            device_limit: ctx.input(|i| i.max_texture_side) as u32,
            journal,
        };
        if self.sender.send(task).is_ok() {
            self.busy.insert(key.to_owned());
        }
    }
}

pub(super) struct Images {
    dir: PathBuf,
    drafts: HashMap<String, Weak<Vec<u8>>>,
    photos: Pool,
    cached: HashSet<String>,
    assets: Pool,
    bundled: Pool,
    ready: Receiver<Ready>,
    textures: HashMap<String, Texture>,
    failed: HashMap<String, (Instant, u64)>,
    bytes: usize,
    frame: u64,
}

impl Images {
    #[cfg(test)]
    pub fn inert() -> Self {
        let empty = || Pool {
            sender: mpsc::channel().0,
            capacity: 0,
            busy: HashSet::new(),
        };
        Self {
            dir: PathBuf::new(),
            drafts: HashMap::new(),
            photos: empty(),
            assets: empty(),
            bundled: empty(),
            cached: HashSet::new(),
            ready: mpsc::channel().1,
            textures: HashMap::new(),
            failed: HashMap::new(),
            bytes: 0,
            frame: 0,
        }
    }

    pub fn new(photos: Arc<Photos>, assets: Arc<Assets>, dir: &Path) -> Self {
        let (tx, ready) = mpsc::channel();
        let cached = super::arr(&photos.snapshot(true)["cached"])
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        Self {
            dir: dir.to_owned(),
            drafts: HashMap::new(),
            photos: Pool::new(4, tx.clone(), &photos, &assets),
            cached,
            assets: Pool::new(2, tx.clone(), &photos, &assets),
            bundled: Pool::new(1, tx, &photos, &assets),
            ready,
            textures: HashMap::new(),
            failed: HashMap::new(),
            bytes: 0,
            frame: 0,
        }
    }

    pub fn stage_photo(&mut self, id: &str, data: &Arc<Vec<u8>>) {
        self.failed.remove(&format!("/journal/{id}"));
        self.drafts.retain(|_, data| data.strong_count() > 0);
        self.drafts.insert(id.into(), Arc::downgrade(data));
    }

    fn pool(&mut self, key: &str) -> &mut Pool {
        if is_photo(key) {
            &mut self.photos
        } else if key.starts_with("/assets/") {
            &mut self.assets
        } else {
            &mut self.bundled
        }
    }

    pub fn begin(&mut self, ctx: &Context) {
        self.frame += 1;
        // Повтор возможен только при новом просмотре после паузы. Не опрашиваем
        // источник по таймеру, пока одна и та же карточка остаётся на экране.
        self.failed
            .retain(|_, (until, last)| *until > Instant::now() || *last + 1 >= self.frame);
        while let Ok(Ready { key, decoded }) = self.ready.try_recv() {
            self.pool(&key).busy.remove(&key);
            let Some(frame) = decoded else {
                self.failed
                    .insert(key, (Instant::now() + Duration::from_secs(60), self.frame));
                continue;
            };
            if is_photo(&key) {
                self.cached.insert(digest(&key).to_owned());
            }
            let edge = if frame.complete {
                u32::MAX
            } else {
                frame.pixels.width().max(frame.pixels.height()) as u32
            };
            // Учитываем уровни детализации GPU, включая основной уровень.
            let bytes = frame.pixels.pixels.len() * 4 * 4 / 3;
            if let Some(old) = self.textures.remove(&key) {
                self.bytes -= old.bytes;
            }
            while self.bytes + bytes > TEXTURE_BUDGET {
                let Some(old) = self
                    .textures
                    .iter()
                    .min_by_key(|(_, t)| t.used)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                self.bytes -= self.textures.remove(&old).unwrap().bytes;
            }
            self.bytes += bytes;
            let opts = TextureOptions {
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..TextureOptions::LINEAR
            };
            let handle = ctx.load_texture(&key, frame.pixels, opts);
            self.textures.insert(
                key,
                Texture {
                    handle,
                    natural: frame.natural,
                    used: self.frame,
                    bytes,
                    edge,
                },
            );
        }
    }

    pub fn texture(
        &mut self,
        ctx: &Context,
        key: &str,
        max_edge: u32,
    ) -> Option<(TextureId, Vec2)> {
        if key.is_empty() {
            return None;
        }
        let edge = match max_edge {
            0 => 0,
            1..=128 => 128,
            129..=256 => 256,
            257..=512 => 512,
            513..=768 => 768,
            769..=1024 => 1024,
            1025..=1536 => 1536,
            1537..=2048 => 2048,
            _ => 0,
        };
        if let Some(t) = self.textures.get_mut(key)
            && (t.edge == u32::MAX || edge > 0 && t.edge >= edge)
        {
            t.used = self.frame;
            return Some((t.handle.id(), t.natural));
        }
        if let Some((_, last)) = self.failed.get_mut(key) {
            *last = self.frame;
        } else if is_photo(key) && self.photos.busy.len() >= 3 && !self.cached.contains(digest(key))
        {
            // Четвёртый поток нужен для попаданий в кэш, пока заняты три сетевых.
            return None;
        } else {
            let journal = key.strip_prefix("/journal/").map(|id| {
                self.drafts
                    .get(id)
                    .and_then(Weak::upgrade)
                    .map(JournalSource::Draft)
                    .unwrap_or_else(|| JournalSource::Saved(self.dir.clone()))
            });
            self.pool(key).request(ctx, key, edge, journal);
        }
        None
    }

    pub fn loaded(&self, key: &str) -> bool {
        self.textures.contains_key(key)
    }

    pub fn failed(&self, key: &str) -> bool {
        self.failed.contains_key(key)
    }

    pub fn original_size_available(&self, key: &str) -> bool {
        self.textures
            .get(key)
            .is_some_and(|t| t.handle.size_vec2() == t.natural)
    }

    pub fn draw(&mut self, ui: &Ui, key: &str, rect: Rect, cover: bool) -> bool {
        if !rect.is_positive() || !ui.is_rect_visible(rect) {
            return false;
        }
        let ppp = ui.ctx().pixels_per_point();
        let size = rect.size();
        let edge = (size.x.max(size.y) * ppp * if cover { 1.5 } else { 1.0 }).ceil() as u32;
        let Some((id, natural)) = self.texture(ui.ctx(), key, edge) else {
            return false;
        };
        let (dest, uv) = fit(rect, natural, cover, ppp, key.starts_with("/assets/"));
        ui.painter_at(rect).image(id, dest, uv, Color32::WHITE);
        true
    }
}

fn fit(rect: Rect, natural: Vec2, cover: bool, ppp: f32, icon: bool) -> (Rect, Rect) {
    let ratio = rect.size() / natural;
    if cover {
        let uv_size = ratio / ratio.x.max(ratio.y);
        (rect, Rect::from_center_size(pos2(0.5, 0.5), uv_size))
    } else {
        // Значки занимают свою ячейку при любом DPI. Фото остаются в пределах исходных пикселей.
        let scale = ratio.x.min(ratio.y).min(if icon { 1.0 } else { 1.0 / ppp });
        let size = natural * scale;
        let corner = rect.center() - size * 0.5;
        let corner = pos2(
            (corner.x * ppp).round() / ppp,
            (corner.y * ppp).round() / ppp,
        );
        (Rect::from_min_size(corner, size), UV)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invisible_images_are_skipped_and_opening_requests_all_pixels() {
        let tmp = tempfile::tempdir().unwrap();
        let photos = Arc::new(Photos::new(tmp.path()).unwrap());
        let assets = Arc::new(Assets::new(tmp.path()).unwrap());
        let mut images = Images::new(photos.clone(), assets, tmp.path());
        let ctx = Context::default();
        let name = "waterbodies/amber.webp";
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let outside =
                    Rect::from_min_size(ui.clip_rect().max + Vec2::splat(1.), Vec2::splat(70.));
                assert!(!images.draw(ui, name, outside, true));
                assert!(images.bundled.busy.is_empty());
            });
        });
        for edge in [128, 0] {
            let start = Instant::now();
            loop {
                let mut selected = None;
                let result = ctx.run(egui::RawInput::default(), |ctx| {
                    images.begin(ctx);
                    selected = images.texture(ctx, name, edge);
                });
                if let Some((id, size)) = selected {
                    let (_, delta) = result
                        .textures_delta
                        .set
                        .iter()
                        .find(|(t, _)| *t == id)
                        .unwrap();
                    assert_eq!(delta.options.mipmap_mode, Some(egui::TextureFilter::Linear));
                    if edge == 0 {
                        assert_eq!(delta.image.size(), [size.x as usize, size.y as usize]);
                        let source = image::load_from_memory(crate::web(name).unwrap())
                            .unwrap()
                            .into_rgba8();
                        let egui::ImageData::Color(ref uploaded) = delta.image;
                        assert_eq!(
                            uploaded.as_ref(),
                            &ColorImage::from_rgba_unmultiplied(delta.image.size(), &source)
                        );
                        assert!(images.original_size_available(name));
                    } else {
                        assert!(!images.original_size_available(name));
                    }
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(8));
                thread::sleep(Duration::from_millis(10));
            }
        }
        photos.close();
    }

    #[test]
    fn original_dimensions_and_native_pixels_survive_thumbnail() {
        let bytes = crate::web("waterbodies/amber.webp").unwrap();
        let small = decode(bytes, 128, 4096).unwrap();
        let full = decode(bytes, 0, 4096).unwrap();
        assert_eq!(small.natural, full.natural);
        assert!(small.pixels.width().max(small.pixels.height()) <= 128);
        assert_eq!(full.pixels.width() as f32, full.natural.x);
        assert_eq!(full.pixels.height() as f32, full.natural.y);
        assert!(full.complete);
        assert_eq!(dimensions(65535, 65535, 0, 4096), None);
        assert_eq!(dimensions(3840, 2160, 0, 2048), Some((2048, true)));
    }
    #[test]
    fn icons_keep_logical_size_but_photos_stop_at_native_pixels() {
        let r = Rect::from_min_size(egui::Pos2::ZERO, vec2(76., 76.));
        let size = vec2(96., 48.);
        assert_eq!(fit(r, size, false, 2., true).0.size(), vec2(76., 38.));
        assert_eq!(fit(r, size, false, 2., false).0.size(), vec2(48., 24.));
    }
    #[test]
    fn cover_crops_without_squeezing() {
        let frame = Rect::from_min_size(pos2(3.0, 17.0), vec2(300.0, 300.0));
        let size = vec2(800.0, 400.0);
        let (dest, uv) = fit(frame, size, true, 1.5, false);
        assert_eq!(dest, frame);
        assert_eq!(uv.size(), vec2(0.5, 1.0));
        let (dest, uv) = fit(frame, size, false, 1.5, false);
        assert_eq!(dest.size(), vec2(300.0, 150.0));
        assert_eq!(uv, UV);
    }
}
