//! Совместимый с 1.9.2 кэш. В одной базе на источник лежат оригиналы
//! и паузы. Места для скачивания делят все источники и все окна.

use crate::assets::transport::{self, Error, Image};
use rusqlite::{Connection, OptionalExtension, Result, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) const MAX_BYTES: u64 = 8 << 20;
const BUDGET: i64 = 128 << 20;
const MAX_DOWNLOADS: i64 = 3;

#[cfg(test)]
mod tests;

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn valid(kind: &str, data: &[u8]) -> bool {
    if data.len() as u64 > MAX_BYTES {
        return false;
    }
    match kind {
        "image/jpeg" => data.starts_with(b"\xff\xd8\xff") && data.ends_with(b"\xff\xd9"),
        "image/png" => {
            data.starts_with(b"\x89PNG\r\n\x1a\n") && data.ends_with(b"IEND\xaeB\x60\x82")
        }
        "image/webp" => transport::webp(data),
        _ => false,
    }
}

pub(super) struct Queue {
    path: PathBuf,
    owner: String,
    stopped: AtomicBool,
    available: bool,
}

struct Slot<'a> {
    db: Connection,
    owner: &'a str,
    key: &'a str,
    expires: f64,
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let _ = self.db.execute(
            "DELETE FROM active WHERE digest=? AND owner=? AND expires=?",
            params![self.key, self.owner, self.expires],
        );
    }
}

impl Queue {
    pub fn new(dir: &Path) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = dir.join("transfers.sqlite");
        let available = fs::create_dir_all(dir).is_ok()
            && Connection::open(&path).and_then(|db| db.execute(
                "CREATE TABLE IF NOT EXISTS active (digest TEXT PRIMARY KEY, owner TEXT, expires REAL)",[]
            )).is_ok();
        let owner = format!(
            "{}-{}-{}",
            std::process::id(),
            now(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        Self {
            path,
            owner,
            available,
            stopped: AtomicBool::new(false),
        }
    }

    fn reserve<'a>(&'a self, key: &'a str) -> Result<Option<Slot<'a>>> {
        let mut db = Connection::open(&self.path)?;
        db.busy_timeout(Duration::from_secs(3))?;
        let deadline = Instant::now() + Duration::from_secs(30);
        while !self.stopped.load(Ordering::Acquire) && Instant::now() < deadline {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let stamp = now();
            let free: bool = tx.query_row(
                "SELECT COUNT(*) < ? AND COUNT(CASE WHEN digest=? THEN 1 END)=0
                   FROM active WHERE expires>?",
                params![MAX_DOWNLOADS, key, stamp],
                |r| r.get(0),
            )?;
            if free && !self.stopped.load(Ordering::Acquire) {
                let expires = stamp + 90.0;
                tx.execute("DELETE FROM active WHERE expires<=?", [stamp])?;
                tx.execute(
                    "INSERT INTO active VALUES (?,?,?)",
                    params![key, self.owner, expires],
                )?;
                tx.commit()?;
                return Ok(Some(Slot {
                    db,
                    owner: &self.owner,
                    key,
                    expires,
                }));
            }
            tx.rollback()?;
            thread::sleep(Duration::from_millis(25));
        }
        Ok(None)
    }

    pub fn close(&self) {
        if self.stopped.swap(true, Ordering::AcqRel) || !self.available {
            return;
        }
        if let Ok(db) = Connection::open(&self.path) {
            let _ = db.busy_timeout(Duration::from_secs(1));
            let _ = db.execute("DELETE FROM active WHERE owner=?", [&self.owner]);
        }
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Default)]
struct Touches {
    times: HashMap<String, f64>,
    scheduled: bool,
}

#[derive(Default)]
struct Pauses {
    source: f64,
    misses: HashMap<String, f64>,
}

pub(super) struct Cache {
    path: Option<PathBuf>,
    touches: Mutex<Touches>,
    pauses: Mutex<Pauses>,
    fallback: Mutex<()>,
}

impl Cache {
    pub fn new(dir: &Path, host: &str) -> Arc<Self> {
        let path = dir.join(format!("{host}.sqlite"));
        let initialized = Connection::open(&path).and_then(|db|db.execute_batch(
            "CREATE TABLE IF NOT EXISTS photos (digest TEXT PRIMARY KEY, used REAL, kind TEXT, checksum BLOB, body BLOB);
             CREATE TABLE IF NOT EXISTS cooldown (id INTEGER PRIMARY KEY, until REAL);
             CREATE TABLE IF NOT EXISTS misses (digest TEXT PRIMARY KEY, until REAL);"
        )).is_ok();
        Arc::new(Self {
            path: initialized.then_some(path),
            touches: Mutex::default(),
            pauses: Mutex::default(),
            fallback: Mutex::default(),
        })
    }

    pub fn keys(&self) -> Result<Vec<String>> {
        let Some(path) = &self.path else {
            return Ok(Vec::new());
        };
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_millis(100))?;
        db.prepare("SELECT digest FROM photos")?
            .query_map([], |r| r.get(0))?
            .collect()
    }

    // Не блокируем чтение кэша записью при каждом просмотре.
    fn touch(self: &Arc<Self>, key: &str) {
        let mut batch = self.touches.lock().unwrap();
        if batch.times.len() >= 512 && !batch.times.contains_key(key) {
            let old = batch.times.keys().next().unwrap().clone();
            batch.times.remove(&old);
        }
        batch.times.insert(key.to_owned(), now());
        if !batch.scheduled {
            batch.scheduled = true;
            let weak = Arc::downgrade(self);
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(500));
                if let Some(cache) = weak.upgrade() {
                    cache.touches.lock().unwrap().scheduled = false;
                    let _ = cache.flush();
                }
            });
        }
    }

    fn write_touches(&self, db: &Connection) -> Result<()> {
        let mut batch = self.touches.lock().unwrap();
        if batch.times.is_empty() {
            return Ok(());
        }
        let mut update = db.prepare("UPDATE photos SET used=max(used,?) WHERE digest=?")?;
        for (key, t) in &batch.times {
            update.execute(params![t, key])?;
        }
        batch.times.clear();
        Ok(())
    }

    pub fn flush(&self) -> Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if self.touches.lock().unwrap().times.is_empty() {
            return Ok(());
        }
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_millis(100))?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.write_touches(&tx)?;
        tx.commit()
    }

    fn read(self: &Arc<Self>, db: &Connection, key: &str) -> Result<Option<Image>> {
        let row: Option<(String, Vec<u8>, Vec<u8>, f64)> = db
            .query_row(
                "SELECT kind,checksum,body,used FROM photos WHERE digest=? AND length(body)<=?",
                params![key, MAX_BYTES as i64],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((kind, checksum, body, used)) = row else {
            return Ok(None);
        };
        if !valid(&kind, &body) || Sha256::digest(&body)[..] != checksum {
            return Ok(None);
        }
        if now() - used > 60.0 {
            self.touch(key);
        }
        Ok(transport::mime(&kind).map(|mime| (mime, body)))
    }

    fn store(&self, db: &Connection, key: &str, image: &Image, budget: i64) -> Result<()> {
        self.write_touches(db)?;
        db.execute(
            "INSERT OR REPLACE INTO photos VALUES (?,?,?,?,?)",
            params![key, now(), image.0, &Sha256::digest(&image.1)[..], image.1],
        )?;
        let mut total: i64 =
            db.query_row("SELECT SUM(length(body)) FROM photos", [], |row| row.get(0))?;
        if total > budget {
            let rows = db
                .prepare("SELECT digest,length(body) FROM photos ORDER BY used,rowid")?
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })?
                .collect::<Result<Vec<_>>>()?;
            for (old, size) in rows {
                db.execute("DELETE FROM photos WHERE digest=?", [old])?;
                total -= size;
                if total <= budget * 9 / 10 {
                    break;
                }
            }
        }
        Ok(())
    }

    fn blocked(&self, db: Option<&Connection>, key: &str, wait: bool) -> Result<bool> {
        let until = if let Some(db) = db {
            let missing: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM misses WHERE digest=? AND until>?)",
                params![key, now()],
                |r| r.get(0),
            )?;
            if missing {
                return Ok(true);
            }
            db.query_row("SELECT until FROM cooldown WHERE id=1", [], |r| r.get(0))
                .optional()?
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let delay = {
            let mut pauses = self.pauses.lock().unwrap();
            pauses.source = pauses.source.max(until);
            if pauses.misses.get(key).is_some_and(|t| *t > now()) {
                return Ok(true);
            }
            pauses.source - now()
        };
        if delay > 0.0 {
            if !wait || delay > 2.1 {
                return Ok(true);
            }
            thread::sleep(Duration::from_secs_f64(delay));
        }
        Ok(false)
    }

    fn remember_error(&self, db: Option<&mut Connection>, key: &str, error: Error) -> Result<()> {
        let stamp = now();
        let pause = match error {
            Error::Http(401 | 403 | 429) => 3600.0,
            Error::Network => 2.0,
            _ => 0.0,
        };
        {
            // Отказ действует и в режиме без записи на диск.
            let mut blocked = self.pauses.lock().unwrap();
            blocked.source = blocked.source.max(stamp + pause);
            blocked.misses.retain(|_, t| *t > stamp);
            blocked.misses.insert(key.to_owned(), stamp + 60.0);
        }
        if let Some(db) = db {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if pause > 0.0 {
                tx.execute(
                    "INSERT INTO cooldown VALUES (1,?) ON CONFLICT(id) DO UPDATE
                    SET until=max(until,excluded.until)",
                    [stamp + pause],
                )?;
            }
            tx.execute("DELETE FROM misses WHERE until<=?", [stamp])?;
            tx.execute(
                "INSERT OR REPLACE INTO misses VALUES (?,?)",
                params![key, stamp + 60.0],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn get(
        self: &Arc<Self>,
        queue: &Queue,
        key: &str,
        offline: bool,
        fetch: impl FnOnce() -> Result<Image, Error>,
    ) -> Result<Option<Image>> {
        let mut db = self.path.as_ref().map(Connection::open).transpose()?;
        if let Some(conn) = db.as_ref()
            && let Some(image) = self.read(conn, key)?
        {
            return Ok(Some(image));
        }
        if offline || self.blocked(db.as_ref(), key, true)? {
            return Ok(None);
        }
        let _slot;
        let _guard;
        if queue.available {
            let Some(slot) = queue.reserve(key)? else {
                return Ok(None);
            };
            _slot = slot;
        } else {
            // Каталог недоступен. Не допускаем параллельных повторов в этом окне.
            _guard = self.fallback.lock().unwrap();
        }
        // Пока ждали места, соседнее окно могло уже скачать снимок или получить отказ.
        if let Some(conn) = db.as_ref()
            && let Some(image) = self.read(conn, key)?
        {
            return Ok(Some(image));
        }
        if queue.stopped.load(Ordering::Acquire) || self.blocked(db.as_ref(), key, false)? {
            return Ok(None);
        }
        let image = match fetch() {
            Ok(image) if valid(image.0, &image.1) => image,
            other => {
                self.remember_error(db.as_mut(), key, other.err().unwrap_or(Error::Invalid))?;
                return Ok(None);
            }
        };
        // Отдаём целый кадр даже при переполненном диске.
        if let Some(conn) = db.as_mut()
            && let Ok(tx) = conn.transaction_with_behavior(TransactionBehavior::Immediate)
            && self.store(&tx, key, &image, BUDGET).is_ok()
        {
            let _ = tx.commit();
        }
        Ok(Some(image))
    }
}
