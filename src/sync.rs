//! Обновление клиентской копии данных из публичного релиза db.

mod cafe;

use anyhow::{Context, Result, ensure};
use flate2::read::MultiGzDecoder;
use reqwest::{
    StatusCode,
    blocking::{Client, Response},
    header::{CACHE_CONTROL, DATE},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, UNIX_EPOCH},
};

const CLOCK: &str = "https://rr4farmtrof.com/assets/js/original-clock.js";
const DOWNLOAD_MAX: u64 = 64 * 1024 * 1024;
const DATABASE_MAX: u64 = 256 * 1024 * 1024;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    running: bool,
    ok: Option<bool>,
    log: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<&'static str>,
    checked_at: Option<i64>,
    updated_at: Option<i64>,
    new_posts: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    generated_at: String,
    file: Option<String>,
    sha256: String,
    size: Option<u64>,
    spots: Option<usize>,
}

// Пропускаем описания, координаты, фото и снасти. Для сравнения важны только
// метка версии, число точек и множество идентификаторов видимых постов.
#[derive(Default, Deserialize)]
struct Database {
    #[serde(rename = "generatedAt")]
    version: String,
    spots: Vec<Spot>,
}

#[derive(Deserialize)]
struct Spot {
    waterbody: String,
    posts: Vec<Post>,
}

#[derive(Deserialize)]
struct Post {
    id: Option<Value>,
}

impl Database {
    fn ids(&self) -> HashSet<String> {
        self.spots
            .iter()
            .filter(|s| s.waterbody != "strafnoi_prud")
            .flat_map(|s| &s.posts)
            .filter_map(|p| p.id.as_ref())
            .map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned))
            .collect()
    }
}

pub struct SyncData {
    data: PathBuf,
    base: Option<String>,
    offline: bool,
    client: Client,
    status: Mutex<Status>,
    schedule: Mutex<cafe::Schedule>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn server_ms(response: &Response) -> Option<i64> {
    let date = response.headers().get(DATE)?.to_str().ok()?;
    let stamp = httpdate::parse_http_date(date).ok()?;
    Some(stamp.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64)
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn limited(reader: impl Read, max: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(max + 1)
        .read_to_end(&mut bytes)
        .context("Не удалось прочитать данные")?;
    ensure!(bytes.len() as u64 <= max, "Слишком большой файл данных");
    Ok(bytes)
}

impl SyncData {
    pub fn new(data: &Path) -> Result<Self> {
        let config: Value = serde_json::from_str(include_str!("../config.json"))?;
        let base = config["repo"]
            .as_str()
            .filter(|repo| repo.contains('/') && !repo.starts_with("OWNER/"))
            .map(|repo| {
                let tag = config["tag"].as_str().unwrap_or("db");
                format!("https://github.com/{repo}/releases/download/{tag}/")
            });
        Ok(Self {
            data: data.to_owned(),
            base,
            offline: crate::offline(),
            client: Client::builder()
                .https_only(true)
                .user_agent("FishPoint-updater")
                .build()?,
            status: Mutex::default(),
            schedule: Mutex::default(),
        })
    }

    pub fn remote(&self) -> bool {
        self.base.is_some()
    }

    pub fn start(self: &Arc<Self>) {
        if self.remote() && !self.offline {
            self.start_cafe();
            // Дальше интерфейс вызывает /api/refresh/shared раз в 15 минут.
            self.refresh();
        }
    }

    pub fn clock(&self) -> Value {
        // Берём только HTTP Date. Код с сайта не загружаем.
        let utc = if self.offline {
            None
        } else {
            self.client
                .head(CLOCK)
                .header(CACHE_CONTROL, "no-cache")
                .timeout(Duration::from_secs(5))
                .send()
                .ok()
                .filter(|r| r.status().is_success())
                .and_then(|r| server_ms(&r))
        };
        json!({"utcMs": utc})
    }

    pub fn status(&self) -> Value {
        json!(*self.status.lock().unwrap())
    }

    pub fn refresh(self: &Arc<Self>) -> bool {
        let mut status = self.status.lock().unwrap();
        if status.running || !self.remote() || self.offline {
            return false;
        }
        status.running = true;
        status.ok = None;
        status.result = None;
        status.log = "Проверяю обновления базы…\n".into();
        let sync = self.clone();
        thread::spawn(move || {
            let result = sync.update();
            let mut status = sync.status.lock().unwrap();
            status.running = false;
            status.ok = Some(result.is_ok());
            match result {
                Ok(state) => status.result = Some(state),
                Err(error) => status.log.push_str(&format!("Ошибка: {error}\n")),
            }
        });
        true
    }

    fn request(&self, file: &str, seconds: u64) -> Result<reqwest::blocking::RequestBuilder> {
        ensure!(!self.offline, "Проверка обновлений отключена");
        let base = self.base.as_ref().context("Источник данных отключён")?;
        Ok(self
            .client
            .get(format!("{base}{file}"))
            .header(CACHE_CONTROL, "no-cache")
            .timeout(Duration::from_secs(seconds)))
    }

    fn get(&self, file: &str, seconds: u64, max: u64) -> Result<Vec<u8>> {
        let response = self.request(file, seconds)?.send().context(
            "Не удалось подключиться к серверу обновлений. Проверьте сеть и время Windows.",
        )?;
        ensure!(
            response.status() == StatusCode::OK,
            "Сервер обновлений вернул HTTP {}",
            response.status().as_u16()
        );
        limited(response, max)
    }

    // У нескольких окон разные серверы, но один каталог. Не держим mutex
    // состояния во время загрузки или ожидания другого процесса.
    fn file_lock(&self, name: &str) -> Result<File> {
        fs::create_dir_all(&self.data)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.data.join(name))?;
        file.lock()?;
        Ok(file)
    }

    fn update(&self) -> Result<&'static str> {
        let bytes = self.get("manifest.json", 30, 128 * 1024)?;
        let manifest: Manifest =
            serde_json::from_slice(&bytes).context("Не удалось прочитать описание базы")?;
        ensure!(
            !manifest.generated_at.is_empty(),
            "В описании базы нет даты"
        );
        self.status.lock().unwrap().checked_at = Some(now_ms());
        let _lock = self.file_lock("spots.lock")?;
        let path = self.data.join("spots.json");
        let last = self.data.join("last-update.json");
        let old: Database = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Database::default(),
            Err(error) => return Err(error.into()),
        };
        let count = old.spots.len();
        let expected = manifest.spots.unwrap_or_default();
        let repair = !old.version.is_empty() && count as u128 * 10 < expected as u128 * 9;
        if old.version >= manifest.generated_at && !repair {
            let previous = read_json(&last).unwrap_or_default();
            let mut status = self.status.lock().unwrap();
            if previous["version"] == old.version && previous["updatedAt"].is_i64() {
                status.updated_at = previous["updatedAt"].as_i64();
                status.new_posts = previous["newPosts"].as_u64().map(|n| n as usize);
            }
            status.log.push_str("База актуальна\n");
            return Ok("current");
        }

        let size = manifest.size.unwrap_or_default() / 1024;
        self.status
            .lock()
            .unwrap()
            .log
            .push_str(&format!("Скачиваю базу ({size} КБ)…\n"));
        let file = manifest.file.as_deref().unwrap_or("spots.json.gz");
        ensure!(file == "spots.json.gz", "Неизвестный файл базы");
        let gzip = self.get(file, 120, DOWNLOAD_MAX)?;
        ensure!(
            manifest.size.is_none_or(|s| s == gzip.len() as u64)
                && format!("{:x}", Sha256::digest(&gzip)) == manifest.sha256,
            "Файл базы повреждён при загрузке, попробуйте ещё раз"
        );
        let raw = limited(MultiGzDecoder::new(gzip.as_slice()), DATABASE_MAX)?;
        let new: Database = serde_json::from_slice(&raw).context("В релизе не база точек")?;
        let total = new.spots.len();
        ensure!(total > 0, "В релизе не база точек");
        ensure!(
            new.version == manifest.generated_at && (expected == 0 || total == expected),
            "База не совпадает с описанием релиза. Повторите обновление позже."
        );
        ensure!(
            total * 10 >= count * 9,
            "В новой базе слишком мало точек. Сохранена текущая база."
        );
        if repair && old.version >= new.version {
            let mtime = path
                .metadata()?
                .modified()?
                .duration_since(UNIX_EPOCH)?
                .as_nanos();
            let backup = format!("spots-backup-{mtime}.json");
            fs::copy(&path, self.data.join(&backup))?;
            self.status.lock().unwrap().log.push_str(&format!(
                "Восстанавливаю базу: {count} → {total} точек. Копия: {backup}\n"
            ));
        }
        let added =
            (!old.version.is_empty() && !repair).then(|| new.ids().difference(&old.ids()).count());
        crate::atomic_write(&path, &raw).context("Не удалось сохранить базу")?;
        let history = {
            let mut status = self.status.lock().unwrap();
            status.updated_at = Some(now_ms());
            status.new_posts = added;
            status
                .log
                .push_str(&format!("База обновлена: {total} точек\n"));
            json!({
                "version": new.version,
                "checkedAt": status.checked_at,
                "updatedAt": status.updated_at,
                "newPosts": status.new_posts
            })
        };
        let _ = crate::atomic_write(&last, &serde_json::to_vec(&history)?);
        Ok("updated")
    }
}

#[cfg(test)]
mod tests;
