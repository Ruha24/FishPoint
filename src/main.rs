#![windows_subsystem = "windows"]
mod assets;
mod journal_photos;
mod ocr;
mod photos;
mod profile;
mod sync;
mod ui;
mod update;
mod winrt;

use anyhow::{Context, Result};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

include!(concat!(env!("OUT_DIR"), "/web.rs"));

fn offline() -> bool {
    env::var_os("FISHPOINT_OFFLINE").is_some()
}

// Повторное чтение сохранённой карточки без открытия игры.
fn pass_card_file() -> Option<String> {
    let mut args = env::args_os().skip(1);
    if args.next()? != "--pass-card" {
        return None;
    }
    let path = args.next()?.into_string().ok()?;
    if args.next().is_some()
        || path.contains(['\r', '\n', '\t'])
        || path.starts_with(['/', '\\'])
        || !path.to_ascii_lowercase().ends_with(".png")
    {
        return None;
    }
    let file = fs::metadata(&path).ok()?;
    (file.is_file() && file.len() <= 32 * 1024 * 1024).then_some(path)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().context("Нет родительской папки")?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn run() -> Result<()> {
    let launch = Instant::now();
    let update = Arc::new(update::Update::new(env::current_exe()?));
    if update.apply(true).unwrap_or(false) {
        return Ok(());
    }
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").context("Не найдена папка LOCALAPPDATA")?)
        .join("FishPoint");
    fs::create_dir_all(&dir)?;
    let icon = eframe::icon_data::from_png_bytes(web("icon.ico").unwrap())?;
    let title = format!("FishPoint   ·   {}", env!("CARGO_PKG_VERSION"));
    let pass_card = pass_card_file();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_active(pass_card.is_none() && env::var_os("FISHPOINT_BACKGROUND").is_none())
            .with_icon(icon)
            .with_inner_size([1440., 920.])
            .with_min_inner_size([500., 480.])
            .with_title(&title)
            .with_app_id("FishPoint"),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let restart = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let photos = Arc::new(photos::Photos::new(&dir)?);
    let mut native = ui::App::new(dir, photos.clone(), update.clone(), restart.clone(), launch)?;
    if let Some(path) = pass_card {
        native.read_pass_card(&path);
    }
    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            ui::configure(&cc.egui_ctx);
            Ok(Box::new(native))
        }),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    photos.close();
    if update.ready() {
        anyhow::ensure!(
            update.apply(restart.load(Ordering::Acquire))?,
            "Не удалось проверить скачанное обновление."
        )
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        use windows::{
            Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
            core::{HSTRING, w},
        };
        let text = HSTRING::from(format!(
            "Не удалось запустить или обновить FishPoint.\n{e:#}"
        ));
        // Обе строки действительны до возврата синхронного MessageBoxW.
        unsafe {
            let _ = MessageBoxW(None, &text, w!("FishPoint"), MB_ICONERROR);
        }
    }
}
