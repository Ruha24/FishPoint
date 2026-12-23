//! Самообновление из latest. До замены проверяем файл повторно, в том числе
//! когда загрузка завершилась в предыдущем запуске FishPoint.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_EXE: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Status {
    #[default]
    Idle,
    Off,
    Checking(Option<String>),
    Current,
    Downloading(String),
    Ready(String),
    Error(Option<String>),
}

impl Status {
    pub fn available(&self) -> Option<&str> {
        match self {
            Self::Ready(v) | Self::Downloading(v) => Some(v),
            Self::Checking(v) | Self::Error(v) => v.as_deref(),
            _ => None,
        }
    }

    fn begin(&mut self) -> bool {
        if matches!(self, Self::Idle | Self::Current | Self::Error(_)) {
            *self = Self::Checking(self.available().map(str::to_owned));
            true
        } else {
            false
        }
    }
}

#[derive(Deserialize)]
struct Release {
    version: String,
    sha256: String,
    size: u64,
    file: String,
}

fn version(raw: &str) -> Result<Vec<u32>> {
    let v: Vec<_> = raw.split('.').map(str::parse).collect::<Result<_, _>>()?;
    ensure!((2..=3).contains(&v.len()), "Неверный номер версии");
    Ok(v)
}

impl Release {
    fn newer(&self) -> Result<bool> {
        ensure!(
            self.file == "FishPoint.exe" && self.size > 0 && self.size <= MAX_EXE,
            "Неверное описание обновления"
        );
        Ok(version(&self.version)? > version(VERSION)?)
    }

    fn verify(&self, bytes: &[u8]) -> Result<()> {
        ensure!(
            bytes.len() as u64 == self.size && bytes.starts_with(b"MZ"),
            "Файл обновления скачался не полностью"
        );
        ensure!(
            format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(&self.sha256),
            "Контрольная сумма обновления не совпала"
        );
        Ok(())
    }
}

pub struct Update {
    exe: PathBuf,
    new: PathBuf,
    old: PathBuf,
    meta: PathBuf,
    status: Mutex<Status>,
}

impl Update {
    pub fn new(exe: PathBuf) -> Self {
        Self {
            new: exe.with_extension("new.exe"),
            old: exe.with_extension("old.exe"),
            meta: exe.with_extension("new.json"),
            exe,
            status: Mutex::default(),
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
    #[cfg(test)]
    pub fn set_status(&self, status: Status) {
        *self.status.lock().unwrap() = status;
    }
    pub fn ready(&self) -> bool {
        matches!(*self.status.lock().unwrap(), Status::Ready(_))
    }

    pub fn start(self: &Arc<Self>) {
        let initial = {
            let mut status = self.status.lock().unwrap();
            let initial = *status == Status::Idle;
            if !status.begin() {
                return;
            }
            if crate::offline() {
                *status = Status::Off;
                return;
            }
            initial
        };
        let app = self.clone();
        thread::spawn(move || {
            if initial {
                thread::sleep(Duration::from_secs(3));
                let _ = fs::remove_file(&app.old);
            }
            let result = app.download();
            let mut status = app.status.lock().unwrap();
            *status =
                result.unwrap_or_else(|_| Status::Error(status.available().map(str::to_owned)));
        });
    }

    fn download(&self) -> Result<Status> {
        let cfg: serde_json::Value = serde_json::from_str(include_str!("../config.json"))?;
        let Some(repo) = cfg["repo"].as_str().filter(|s| s.contains('/')) else {
            return Ok(Status::Off);
        };
        let client = reqwest::blocking::Client::builder()
            .user_agent("FishPoint")
            .https_only(true)
            .build()?;
        let get = |name: &str, max: u64, seconds: u64| -> Result<Vec<u8>> {
            let url = format!("https://github.com/{repo}/releases/latest/download/{name}");
            let mut data = Vec::new();
            client
                .get(url)
                .timeout(Duration::from_secs(seconds))
                .send()?
                .error_for_status()?
                .take(max + 1)
                .read_to_end(&mut data)?;
            ensure!(data.len() as u64 <= max, "Слишком большой файл обновления");
            Ok(data)
        };
        let meta = get("version.json", 65536, 30)?;
        let info: Release = serde_json::from_slice(&meta)?;
        if !info.newer()? {
            return Ok(Status::Current);
        }
        *self.status.lock().unwrap() = Status::Downloading(info.version.clone());
        let bytes = get("FishPoint.exe", info.size, 600)?;
        info.verify(&bytes)?;
        crate::atomic_write(&self.new, &bytes)?;
        crate::atomic_write(&self.meta, &meta)?;
        Ok(Status::Ready(info.version))
    }

    fn valid_pending(&self) -> Result<()> {
        let info: Release = serde_json::from_slice(&fs::read(&self.meta)?)?;
        ensure!(
            info.newer()? && fs::metadata(&self.new)?.len() == info.size,
            "Обновление устарело или повреждено"
        );
        info.verify(&fs::read(&self.new)?)
    }

    pub fn apply(&self, relaunch: bool) -> Result<bool> {
        if !self.new.exists() {
            return Ok(false);
        }
        if self.valid_pending().is_err() {
            if self.meta.exists() {
                let _ = fs::remove_file(&self.meta);
                let _ = fs::remove_file(&self.new);
            }
            return Ok(false);
        }
        if self.old.exists() {
            fs::remove_file(&self.old)?;
        }
        fs::rename(&self.exe, &self.old)?;
        if let Err(e) = fs::rename(&self.new, &self.exe) {
            fs::rename(&self.old, &self.exe).context("Не удалось вернуть предыдущую версию")?;
            return Err(e.into());
        }
        let _ = fs::remove_file(&self.meta);
        if relaunch
            && let Err(e) = Command::new(&self.exe)
                .current_dir(self.exe.parent().unwrap())
                .spawn()
        {
            fs::rename(&self.exe, &self.new)?;
            fs::rename(&self.old, &self.exe)?;
            return Err(e.into());
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn checks_never_overlap_or_replace_a_ready_update() {
        let mut state = Status::Idle;
        assert!(state.begin());
        assert!(!state.begin());
        assert_eq!(state.available(), None);
        assert!(Status::Current.begin());
        assert!(!Status::Off.begin());
        for mut status in [
            Status::Downloading("2.0".into()),
            Status::Ready("2.0".into()),
        ] {
            assert!(!status.begin());
            assert_eq!(status.available(), Some("2.0"));
        }
        let mut failed = Status::Error(Some("2.0".into()));
        assert!(failed.begin());
        assert_eq!(failed.available(), Some("2.0"));
    }
    #[test]
    fn pending_verified_again_before_swap() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let app = Update::new(dir.path().join("FishPoint.exe"));
        let payload = b"MZnew";
        let info = json!({"file":"FishPoint.exe","version":"99.0.0","size":payload.len(),
            "sha256":format!("{:x}",Sha256::digest(payload))});
        fs::write(&app.exe, b"original")?;
        for body in [b"MZbad", payload] {
            fs::write(&app.new, body)?;
            fs::write(&app.meta, info.to_string())?;
            assert_eq!(app.apply(false)?, body == payload);
        }
        assert_eq!(fs::read(&app.old)?, b"original");
        assert_eq!(fs::read(&app.exe)?, payload);
        assert!(version("1.10")? > version("1.9.9")?);
        assert!(version("2.0.0")? > version("1.9.16")?);
        Ok(())
    }
}
