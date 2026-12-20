//! Формат user.json совместим с экспортом, журналом и заметками версии 1.9.
use anyhow::{Context, Result, ensure};
use chrono::Local;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub const LIMIT: usize = 5 * 1024 * 1024;

pub struct Profile {
    file: PathBuf,
    writes: Mutex<VecDeque<(String, u64)>>,
}

pub fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

impl Profile {
    pub fn new(dir: &Path) -> Self {
        Self {
            file: dir.join("user.json"),
            writes: Mutex::default(),
        }
    }

    pub fn read(&self) -> Result<Option<Value>> {
        let bytes = match fs::read(&self.file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            other => other?,
        };
        let v: Value = serde_json::from_slice(&bytes)?;
        ensure!(v.is_object(), "повреждён профиль");
        Ok(Some(v))
    }

    fn backup(&self) -> Result<()> {
        let dir = self.file.parent().unwrap().join("backup");
        fs::create_dir_all(&dir)?;
        let dest = dir.join(format!("user-{}.json", today()));
        if !dest.exists() {
            crate::atomic_write(&dest, &fs::read(&self.file)?)?;
            let mut days: Vec<_> = fs::read_dir(dir)?
                .flatten()
                .map(|f| f.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .and_then(|s| s.strip_prefix("user-"))
                        .and_then(|s| s.strip_suffix(".json"))
                        .is_some_and(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok())
                })
                .collect();
            days.sort_unstable();
            for p in days.iter().rev().skip(14) {
                fs::remove_file(p)?;
            }
        }
        Ok(())
    }

    pub fn save(&self, mut v: Value, client: &str, seq: u64, note_only: bool) -> Result<()> {
        ensure!(v.is_object(), "ожидался объект");
        let mut writes = self.writes.lock().unwrap();
        if writes.iter().any(|(id, n)| id == client && seq <= *n) {
            return Ok(());
        }
        let saved = self.read()?;
        let journal_changed =
            !note_only && saved.as_ref().map(|old| &old["journal"]) != Some(&v["journal"]);
        if saved.is_some() {
            self.backup()?;
        }
        if note_only {
            let id = v.get("id").and_then(Value::as_str).context("нет точки")?;
            let note = v.get("note").context("нет заметки")?;
            let mut obj = saved.unwrap_or_else(|| json!({"v":1}));
            let notes = obj
                .as_object_mut()
                .unwrap()
                .entry("notes")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .context("не удалось прочесть заметки")?;
            if note.is_null() {
                notes.remove(id);
            } else {
                notes.insert(id.to_owned(), note.clone());
            }
            v = obj;
        }
        let bytes = serde_json::to_vec(&v)?;
        ensure!(bytes.len() <= LIMIT, "слишком большой файл");
        crate::atomic_write(&self.file, &bytes)?;
        if journal_changed && let Some(dir) = self.file.parent() {
            crate::journal_photos::cleanup(dir, &v);
        }
        if !client.is_empty() {
            writes.retain(|(id, _)| id != client);
            if writes.len() >= 128 {
                writes.pop_front();
            }
            writes.push_back((client.to_owned(), seq));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn note_changes_preserve_journal_and_order() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = Profile::new(dir.path());
        let original = json!({"journal":[{"note":"🐟 Улов"}],"theme":{"cards":"classic"}});
        assert!(p.read()?.is_none());
        p.save(original.clone(), "w", 1, false)?;
        p.save(json!({"id":"рыба","note":{"t":"клипса"}}), "w", 3, true)?;
        p.save(json!({}), "w", 2, false)?;
        let saved = p.read()?.unwrap();
        assert_eq!(saved["notes"]["рыба"]["t"], "клипса");
        assert_eq!(saved["journal"], original["journal"]);
        p.save(json!({"id":"рыба","note":null}), "w", 4, true)?;
        assert_eq!(p.read()?.unwrap()["notes"], json!({}));
        let copy = fs::read(dir.path().join(format!("backup/user-{}.json", today())))?;
        assert_eq!(serde_json::from_slice::<Value>(&copy)?, original);
        Ok(())
    }
    #[test]
    fn corrupted_or_oversized() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = Profile::new(dir.path());
        assert!(
            p.save(json!({"notes":"x".repeat(LIMIT)}), "w", 1, false)
                .is_err()
        );
        assert!(!p.file.exists());
        fs::write(&p.file, b"{")?;
        assert!(p.save(json!({}), "w", 2, false).is_err());
        assert_eq!(fs::read(&p.file)?, b"{");
        Ok(())
    }
}
