//! Карты и значки. Сеть доступна только для адресов из встроенных справочников.

pub(crate) mod transport;

#[cfg(test)]
mod tests;

use anyhow::{Context, Result};
use regex::Regex;
use reqwest::blocking::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant, SystemTime},
};
use tempfile::NamedTempFile;
use transport::{Error, Image};

const MAPS: &[&str] = &[
    "vyunok",
    "komarinoe",
    "losinoe",
    "belaya",
    "ostrog",
    "kuori",
    "medvezhye",
    "volhov",
    "donets",
    "sura",
    "ladoga",
    "yantarnoe",
    "archipelag",
    "akhtuba",
    "mednoe",
    "tunguska",
    "yama",
    "norwegian-sea",
];
const MAP_TTL: Duration = Duration::from_secs(30 * 86400);
const ICON_BUDGET: u64 = 96 * 1024 * 1024;
type Files = HashMap<String, (SystemTime, u64)>;

fn requirements(key: &str) -> (&'static str, u64) {
    let mime = if key.starts_with("fish/") {
        "image/png"
    } else {
        "image/webp"
    };
    let limit = if key.starts_with("maps/") {
        8 << 20
    } else {
        1 << 20
    };
    (mime, limit)
}

fn valid(key: &str, data: &[u8]) -> bool {
    if key.starts_with("fish/") {
        return data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
            && data.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82");
    }
    transport::webp(data)
        && matches!(data.get(12..16), Some(b"VP8X" | b"VP8 " | b"VP8L"))
        && (!key.starts_with("gear/") || key == format!("gear/{:x}.webp", Sha256::digest(data)))
}

fn map_key(name: &str) -> String {
    format!("maps/map-{name}.webp")
}

fn catalog() -> Result<HashMap<String, String>> {
    let mut urls = HashMap::new();
    for name in MAPS {
        let key = map_key(name);
        urls.insert(key.clone(), format!("https://rf4-map.ru/{key}"));
    }

    fn bundled(name: &str) -> Result<Value> {
        Ok(serde_json::from_slice(
            crate::web(name).context("Справочник не найден")?,
        )?)
    }

    let filename = Regex::new(r"^[a-z0-9_-]+(?:\.[a-z0-9_-]+)*\.png$")?;
    let fish = bundled("cafe-fish.json")?;
    for entry in fish.as_object().context("Нет списка рыб")?.values() {
        if let Some(name) = entry.as_str().filter(|v| filename.is_match(v)) {
            urls.insert(
                format!("fish/{name}"),
                format!("https://rr4farmtrof.com/cafe_img/static/fish_render/{name}"),
            );
        }
    }
    let digest = Regex::new(r"^[a-f0-9]{64}$")?;
    let mut gear = |entry: &Value| {
        if let Some(hash) = entry.as_str().filter(|v| digest.is_match(v)) {
            urls.insert(
                format!("gear/{hash}.webp"),
                format!(
                    "https://rf4-map.ru/media/gear/images/{}/{hash}.webp",
                    &hash[..2]
                ),
            );
        }
    };
    for series in bundled("shop.json")?["series"]
        .as_array()
        .context("Нет каталога снастей")?
    {
        for item in series[3].as_array().into_iter().flatten() {
            gear(&item[2]);
        }
    }
    for group in bundled("ingredients.json")?
        .as_object()
        .context("Нет каталога компонентов")?
        .values()
    {
        if let Some(items) = group.as_object() {
            for item in items.values() {
                gear(&item[1]);
            }
        }
    }
    Ok(urls)
}

#[derive(Default)]
struct Transfers {
    pending: HashSet<String>,
    paused: HashMap<String, Instant>,
    next_fish: Option<Instant>,
    rf_active: usize,
}

pub struct Assets {
    root: PathBuf,
    urls: HashMap<String, String>,
    client: Client,
    files: Mutex<Files>,
    transfers: Mutex<Transfers>,
    changed: Condvar,
}

impl Assets {
    pub fn new(data: &Path) -> Result<Self> {
        let cache = Self {
            root: data.join("image-cache"),
            urls: catalog()?,
            client: transport::client(7)?,
            files: Mutex::default(),
            transfers: Mutex::default(),
            changed: Condvar::new(),
        };
        *cache.files.lock().unwrap() = cache.scan();
        Ok(cache)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.urls.contains_key(key)
    }

    fn scan(&self) -> Files {
        let mut files = Files::new();
        for kind in ["maps", "gear", "fish"] {
            let Ok(entries) = self.root.join(kind).read_dir() else {
                continue;
            };
            for entry in entries.flatten() {
                let key = format!("{}/{}", kind, entry.file_name().to_string_lossy());
                if !self.contains(&key) {
                    continue;
                }
                if let Ok(meta) = entry.metadata()
                    && meta.is_file()
                {
                    files.insert(
                        key,
                        (
                            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                            meta.len(),
                        ),
                    );
                }
            }
        }
        files
    }

    pub fn info(&self) -> Value {
        let mut files = self.files.lock().unwrap();
        // В соседнем окне могли появиться новые карты.
        *files = self.scan();
        let count = |prefix: &str| files.keys().filter(|key| key.starts_with(prefix)).count();
        let bytes: u64 = files.values().map(|(_, size)| size).sum();
        json!({"totalMaps":MAPS.len(), "maps":count("maps/"), "fish":count("fish/"),
            "gear":count("gear/"), "bytes": bytes})
    }

    pub fn prefetch(self: &Arc<Self>) {
        if crate::offline() {
            return;
        }
        let weak = Arc::downgrade(self);
        thread::spawn(move || {
            loop {
                let mut failed = false;
                for name in MAPS {
                    thread::sleep(Duration::from_millis(350));
                    let Some(cache) = weak.upgrade() else { return };
                    let key = map_key(name);
                    let stale = cache
                        .files
                        .lock()
                        .unwrap()
                        .get(&key)
                        .is_none_or(|(stamp, _)| stamp.elapsed().unwrap_or_default() >= MAP_TTL);
                    if (stale || cache.read(&key).is_none()) && cache.request(&key, true).is_none()
                    {
                        failed = true;
                    }
                }
                if !failed {
                    return;
                }
                thread::sleep(Duration::from_secs(300));
            }
        });
    }

    fn read(&self, key: &str) -> Option<Vec<u8>> {
        let (_, limit) = requirements(key);
        let mut data = Vec::new();
        let file = File::open(self.root.join(key)).ok()?;
        file.take(limit + 1).read_to_end(&mut data).ok()?;
        (data.len() as u64 <= limit && valid(key, &data)).then_some(data)
    }

    fn save(&self, key: &str, data: &[u8]) -> Result<()> {
        let path = self.root.join(key);
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut temp = NamedTempFile::new_in(dir)?;
        temp.write_all(data)?;
        let mut files = self.files.lock().unwrap();
        temp.persist(&path)?;
        files.insert(key.to_owned(), (SystemTime::now(), data.len() as u64));
        if !key.starts_with("maps/") {
            self.trim(&mut files, ICON_BUDGET);
        }
        Ok(())
    }

    fn trim(&self, files: &mut Files, budget: u64) {
        let mut total: u64 = files
            .iter()
            .filter(|(k, _)| !k.starts_with("maps/"))
            .map(|(_, (_, n))| n)
            .sum();
        if total <= budget {
            return;
        }
        let mut icons = files
            .iter()
            .filter(|(k, _)| !k.starts_with("maps/"))
            .map(|(key, &stat)| (key.clone(), stat))
            .collect::<Vec<_>>();
        icons.sort_unstable_by_key(|(_, stat)| *stat);
        for (key, (_, size)) in icons {
            match fs::remove_file(self.root.join(&key)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => continue,
                _ => {
                    files.remove(&key);
                }
            }
            total -= size;
            if total <= budget * 9 / 10 {
                break;
            }
        }
    }

    fn download(&self, key: &str) -> Result<Vec<u8>, Error> {
        let (mime, limit) = requirements(key);
        let response = self
            .client
            .get(&self.urls[key])
            .header("Accept", mime)
            .send()
            .map_err(|_| Error::Network)?;
        let (kind, body) = transport::read(response, limit)?;
        if kind != mime || !valid(key, &body) {
            return Err(Error::Invalid);
        }
        Ok(body)
    }

    pub fn get(&self, key: &str) -> Option<Image> {
        let data = self.request(key, false)?;
        Some((requirements(key).0, data))
    }

    fn request(&self, key: &str, refresh: bool) -> Option<Vec<u8>> {
        if !self.contains(key) {
            return None;
        }
        if !refresh && let Some(data) = self.read(key) {
            return Some(data);
        }
        if crate::offline() {
            return None;
        }
        self.transfer(key, refresh, || self.download(key))
    }

    // Не держим блокировку при чтении файлов и в течение сетевого запроса.
    fn transfer(
        &self,
        key: &str,
        refresh: bool,
        download: impl FnOnce() -> Result<Vec<u8>, Error>,
    ) -> Option<Vec<u8>> {
        let fish = key.starts_with("fish/");
        let host = if fish { "fish" } else { "rf4" };
        let mut state = self.transfers.lock().unwrap();
        loop {
            if [key, host]
                .iter()
                .any(|k| state.paused.get(*k).is_some_and(|t| *t > Instant::now()))
            {
                return None;
            }
            if state.pending.contains(key) {
                let (guard, timeout) = self
                    .changed
                    .wait_timeout_while(state, Duration::from_secs(10), |s| s.pending.contains(key))
                    .unwrap();
                drop(guard);
                return if timeout.timed_out() {
                    None
                } else {
                    self.read(key)
                };
            }
            if fish {
                if state.pending.len() == state.rf_active {
                    if let Some(wait) = state
                        .next_fish
                        .and_then(|t| t.checked_duration_since(Instant::now()))
                    {
                        state = self.changed.wait_timeout(state, wait).unwrap().0;
                        continue;
                    }
                    state.next_fish = Some(Instant::now() + Duration::from_millis(500));
                    break;
                }
            } else if state.rf_active < 2 {
                state.rf_active += 1;
                break;
            }
            state = self.changed.wait(state).unwrap();
        }
        state.pending.insert(key.to_owned());
        drop(state);

        let existing = if !refresh { self.read(key) } else { None };
        let result = if let Some(data) = existing {
            Ok((data, true))
        } else {
            download().map(|data| {
                let saved = self.save(key, &data).is_ok();
                (data, saved)
            })
        };
        let mut state = self.transfers.lock().unwrap();
        let pause = match result {
            Err(Error::Http(401 | 403 | 429)) => Some((host, 3600)),
            Err(Error::Http(code)) if code < 500 => Some((key, 600)),
            Err(_) => Some((host, 60)),
            Ok((_, false)) => Some((key, 60)),
            _ => None,
        };
        if let Some((target, seconds)) = pause {
            let until = Instant::now() + Duration::from_secs(seconds);
            state
                .paused
                .entry(target.to_owned())
                .and_modify(|t| *t = (*t).max(until))
                .or_insert(until);
        }
        state.pending.remove(key);
        if !fish {
            state.rf_active -= 1;
        }
        self.changed.notify_all();
        result.ok().map(|(data, _)| data)
    }
}
