//! Единственная очередь OCR принимает только оригиналы уже показанных снимков.

use crate::ocr::Ocr;
use rusqlite::{Connection, Result, params};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

type Job = (String, Vec<u8>);

#[derive(Default)]
struct State {
    kits: HashMap<String, Value>,
    pending: HashSet<String>,
    disabled: bool,
    closed: bool,
}

struct Worker {
    sender: SyncSender<Job>,
    handle: JoinHandle<()>,
}

pub(super) struct Recognition {
    state: Arc<Mutex<State>>,
    worker: Mutex<Option<Worker>>,
}

fn load(path: &Path) -> Result<HashMap<String, Value>> {
    if !path.is_file() {
        return Ok(HashMap::new());
    }
    let db = Connection::open(path)?;
    let mut kits = HashMap::new();
    let mut stmt = db.prepare("SELECT digest,kit FROM rigs")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if let Ok(kit) = serde_json::from_str::<Value>(&row.get::<_, String>(1)?) {
            kits.insert(row.get(0)?, kit);
        }
    }
    Ok(kits)
}

fn save(path: &Path, key: &str, kit: &Value) -> Result<()> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(2))?;
    db.execute(
        "CREATE TABLE IF NOT EXISTS rigs (digest TEXT PRIMARY KEY, kit TEXT)",
        [],
    )?;
    db.execute(
        "INSERT OR REPLACE INTO rigs VALUES (?,?)",
        params![key, kit.to_string()],
    )?;
    Ok(())
}

fn work(path: &Path, shared: &Mutex<State>, jobs: Receiver<Job>) {
    let mut engine = None;
    loop {
        let (key, raw) = match jobs.recv_timeout(Duration::from_secs(4)) {
            Ok(job) => job,
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                engine = None;
                continue;
            }
        };
        if shared.lock().unwrap().closed {
            break;
        }
        if engine.is_none() {
            let Ok(new) = Ocr::new() else {
                let mut state = shared.lock().unwrap();
                state.disabled = true;
                state.pending.clear();
                break;
            };
            engine = Some(new);
        }
        let result = engine.as_mut().unwrap().scan(&raw);
        drop(raw);
        // Ошибку декодера не сохраняем. Успешное распознавание без
        // снастей сохраняется как null, чтобы не повторять его при перезапуске.
        if let Ok(kit) = result {
            let kit = kit.unwrap_or(Value::Null);
            let _ = save(path, &key, &kit);
            shared.lock().unwrap().kits.insert(key.clone(), kit);
        }
        shared.lock().unwrap().pending.remove(&key);
    }
}

impl Recognition {
    pub fn new(dir: &Path) -> Self {
        let path = dir.join("photo-rigs.sqlite");
        let state = Arc::new(Mutex::new(State {
            kits: load(&path).unwrap_or_default(),
            ..State::default()
        }));
        let shared = state.clone();
        let (sender, jobs) = mpsc::sync_channel(12);
        let handle = thread::spawn(move || work(&path, &shared, jobs));
        Self {
            state,
            worker: Mutex::new(Some(Worker { sender, handle })),
        }
    }

    pub fn submit(&self, key: &str, bytes: &[u8]) {
        let mut state = self.state.lock().unwrap();
        if state.closed
            || state.disabled
            || state.kits.contains_key(key)
            || state.pending.contains(key)
            || state.pending.len() >= 13
        {
            return;
        }
        if let Some(worker) = self.worker.lock().unwrap().as_ref()
            && worker
                .sender
                .try_send((key.to_owned(), bytes.to_vec()))
                .is_ok()
        {
            state.pending.insert(key.to_owned());
        }
    }

    pub fn snapshot(&self) -> Value {
        let state = self.state.lock().unwrap();
        let rigs = state
            .kits
            .iter()
            .filter(|(_, kit)| kit.is_object())
            .collect::<HashMap<_, _>>();
        json!({"rigs":rigs,"pending":state.pending,"unavailable":state.disabled})
    }

    pub fn close(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.closed = true;
            state.pending.clear();
        }
        if let Some(worker) = self.worker.lock().unwrap().take() {
            drop(worker.sender);
            let _ = worker.handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_photo_one_result_and_no_raw_bytes_in_db() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo-rigs.sqlite");
        let kit = json!({"name":"Wingate","reel":"Beluga"});
        save(&path, "positive", &kit).unwrap();
        save(&path, "negative", &Value::Null).unwrap();
        let reader = Recognition::new(dir.path());
        reader.submit("positive", b"already processed");
        reader.submit("negative", b"already processed");
        assert_eq!(
            reader.snapshot(),
            json!({"rigs":{"positive":kit},"pending":[],"unavailable":false})
        );
        reader.close();
        assert_eq!(load(&path).unwrap().len(), 2);
    }
}
