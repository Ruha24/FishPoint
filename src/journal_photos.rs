//! Оригиналы из журнала хранятся отдельно от профиля и сетевого кэша.
//! Из JSON берём только SHA-256. Имена каталогов и файлов задаёт приложение.
use anyhow::{Context, Result, ensure};
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{Cursor, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

pub const MAX_BYTES: usize = 32 << 20;
const FOLDER: &str = "journal-photos";
const SUFFIX: &str = ".fp-image";

pub fn valid_id(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub fn id(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn format(bytes: &[u8]) -> Result<(ImageFormat, &'static str)> {
    match image::guess_format(bytes) {
        Ok(ImageFormat::Jpeg) => Ok((ImageFormat::Jpeg, "jpg")),
        Ok(ImageFormat::Png) => Ok((ImageFormat::Png, "png")),
        Ok(ImageFormat::WebP) => Ok((ImageFormat::WebP, "webp")),
        _ => anyhow::bail!("Выберите фото в формате JPG, PNG или WebP"),
    }
}

pub fn validate(bytes: &[u8]) -> Result<()> {
    decode(bytes).map(drop)
}

pub fn decode(bytes: &[u8]) -> Result<image::DynamicImage> {
    ensure!(bytes.len() <= MAX_BYTES, "Фото больше 32 МиБ");
    let (format, _) = format(bytes)?;
    let reader = || {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(16_384);
        limits.max_image_height = Some(16_384);
        limits.max_alloc = Some(160 << 20);
        reader.limits(limits);
        reader
    };
    let (w, h) = reader()
        .into_dimensions()
        .context("Не удалось прочитать размеры фото")?;
    ensure!(
        (1..=32_000_000).contains(&(u64::from(w) * u64::from(h))),
        "Допустимы фото до 32 Мп"
    );
    let mut decoder = reader().into_decoder().context("Не удалось открыть фото")?;
    let orientation = decoder.orientation().ok();
    let mut image =
        image::DynamicImage::from_decoder(decoder).context("Не удалось открыть фото")?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image)
}

fn metadata(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        !meta.is_symlink(),
        "Ссылки на файлы или каталоги недопустимы"
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Запрещены также точки соединения каталогов Windows.
        ensure!(
            meta.file_attributes() & 0x400 == 0,
            "Недопустимая точка повторной обработки"
        );
    }
    Ok(meta)
}

fn directory(path: &Path, create: bool) -> Result<()> {
    if create
        && let Err(e) = fs::create_dir(path)
        && e.kind() != ErrorKind::AlreadyExists
    {
        return Err(e.into());
    }
    ensure!(metadata(path)?.is_dir(), "Не найдена папка фотографий");
    Ok(())
}

fn bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() <= limit as u64,
        "Недопустимый размер файла"
    );
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Файл слишком большой");
    Ok(bytes)
}

fn checked(path: &Path, key: &str) -> Result<Vec<u8>> {
    let bytes = bounded(path, MAX_BYTES)?;
    ensure!(id(&bytes) == key, "Контрольная сумма фото не совпадает");
    Ok(bytes)
}

pub fn read(dir: &Path, key: &str) -> Result<Vec<u8>> {
    ensure!(valid_id(key), "Некорректный код фото");
    let folder = dir.join(FOLDER);
    directory(&folder, false)?;
    checked(&folder.join(format!("{key}{SUFFIX}")), key)
}

// Одинаковые снимки можно использовать в нескольких записях. При совпадении
// имени оставляем прежний файл только после побайтовой проверки.
fn put(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Нет папки фото")?)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if let Err(e) = tmp.persist_noclobber(path) {
        ensure!(
            e.error.kind() == ErrorKind::AlreadyExists && bounded(path, MAX_BYTES)? == bytes,
            "Не удалось сохранить фото без замены другого файла"
        );
    }
    Ok(())
}

pub fn store(dir: &Path, bytes: &[u8]) -> Result<String> {
    validate(bytes)?;
    store_validated(dir, bytes)
}

/// Для тех же байтов, которые уже проверены при выборе снимка в редакторе.
pub fn store_validated(dir: &Path, bytes: &[u8]) -> Result<String> {
    let key = id(bytes);
    let folder = dir.join(FOLDER);
    directory(&folder, true)?;
    put(&folder.join(format!("{key}{SUFFIX}")), bytes)?;
    Ok(key)
}

/// Старые версии сохраняли только обложку в photo.
pub fn ids(row: &Value) -> Result<Vec<String>> {
    let extra = match &row["photos"] {
        Value::Null => &[][..],
        Value::Array(values) => values.as_slice(),
        _ => anyhow::bail!("Некорректный список фото"),
    };
    let mut seen = BTreeSet::new();
    let mut ids = Vec::new();
    for photo in row
        .get("photo")
        .filter(|p| !p.is_null())
        .into_iter()
        .chain(extra)
    {
        let key = photo
            .as_str()
            .filter(|s| valid_id(s))
            .context("Некорректный код фото")?;
        if seen.insert(key) {
            ids.push(key.to_owned());
        }
    }
    Ok(ids)
}

fn keys(user: &Value) -> Result<BTreeSet<String>> {
    let mut photos = BTreeSet::new();
    for row in user["journal"].as_array().into_iter().flatten() {
        photos.extend(ids(row)?);
    }
    Ok(photos)
}

fn companion(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".photos");
    PathBuf::from(name)
}

pub fn export(dir: &Path, path: &Path, user: &Value) -> Result<()> {
    let json = serde_json::to_vec(user)?;
    ensure!(
        json.len() <= crate::profile::LIMIT,
        "Файл журнала больше 5 МиБ"
    );
    let photos = keys(user)?;
    if !photos.is_empty() {
        let folder = companion(path);
        directory(&folder, true)?;
        for key in photos {
            let bytes = read(dir, &key).context("Не удалось экспортировать фото из журнала")?;
            let (_, ext) = format(&bytes)?;
            put(&folder.join(format!("{key}.{ext}")), &bytes)?;
        }
    }
    crate::atomic_write(path, &json)
}

pub fn import(dir: &Path, path: &Path) -> Result<Value> {
    let user: Value = serde_json::from_slice(&bounded(path, crate::profile::LIMIT)?)?;
    let folder = companion(path);
    for key in keys(&user)? {
        if read(dir, &key).is_ok() {
            continue;
        }
        directory(&folder, false).context("Перенесите рядом с JSON папку фотографий .photos")?;
        let file = ["jpg", "png", "webp"]
            .map(|ext| folder.join(format!("{key}.{ext}")))
            .into_iter()
            .find(|f| fs::symlink_metadata(f).is_ok())
            .context("В папке .photos не хватает снимка")?;
        let bytes = checked(&file, &key)?;
        store(dir, &bytes)?;
    }
    Ok(user)
}

fn retained(dir: &Path, user: &Value) -> Result<BTreeSet<String>> {
    let mut keep = keys(user)?;
    let backup = dir.join("backup");
    if matches!(fs::symlink_metadata(&backup), Err(e) if e.kind() == ErrorKind::NotFound) {
        return Ok(keep);
    }
    directory(&backup, false)?;
    for entry in fs::read_dir(backup)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| s.starts_with("user-") && s.ends_with(".json"))
        {
            let prev: Value = serde_json::from_slice(&bounded(&path, crate::profile::LIMIT)?)?;
            keep.extend(keys(&prev)?);
        }
    }
    Ok(keep)
}

/// Вызывается после сохранения журнала. При нечитаемом бэкапе всё оставляем.
/// Свежие снимки могут ещё использоваться в черновике другого окна.
pub fn cleanup(dir: &Path, user: &Value) {
    let folder = dir.join(FOLDER);
    if directory(&folder, false).is_err() {
        return;
    }
    let Ok(files) = fs::read_dir(&folder) else {
        return;
    };
    let Ok(keep) = retained(dir, user) else {
        return;
    };
    for entry in files.flatten() {
        let name = entry.file_name();
        let Some(key) = name
            .to_str()
            .and_then(|s| s.strip_suffix(SUFFIX))
            .filter(|s| valid_id(s))
        else {
            continue;
        };
        if keep.contains(key) {
            continue;
        }
        let path = entry.path();
        let age = metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok());
        if age.is_some_and(|d| d >= Duration::from_secs(86_400)) && checked(&path, key).is_ok() {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn example(fmt: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(7, 5)
            .write_to(&mut out, fmt)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn original_bytes_and_multiple_trips_roundtrip() -> Result<()> {
        let a = tempfile::tempdir()?;
        let b = tempfile::tempdir()?;
        let path = a.path().join("Рыбалки.json");
        let mut profile = json!({"journal":[{"id":"old"}]});
        export(a.path(), &path, &profile)?;
        assert!(!companion(&path).exists());
        assert_eq!(import(b.path(), &path)?, profile);
        for fmt in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            let bytes = example(fmt);
            let key = store(a.path(), &bytes)?;
            assert_eq!(store(a.path(), &bytes)?, key);
            for _ in 0..2 {
                profile["journal"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"photo":key}));
            }
            export(a.path(), &path, &profile)?;
            assert_eq!(import(b.path(), &path)?, profile);
            assert_eq!(read(b.path(), &key)?, bytes);
        }
        assert_eq!(fs::read_dir(companion(&path))?.count(), 3);
        Ok(())
    }

    #[test]
    fn invalid_photos_and_conflicts_do_not_overwrite_files() -> Result<()> {
        let a = tempfile::tempdir()?;
        let b = tempfile::tempdir()?;
        let path = a.path().join("trips.json");
        for bad in [
            "../user.json",
            &"F".repeat(64),
            &"z".repeat(64),
            &"a".repeat(63),
        ] {
            assert!(read(a.path(), bad).is_err());
            fs::write(&path, json!({"journal":[{"photo":bad}]}).to_string())?;
            assert!(import(b.path(), &path).is_err());
        }
        assert!(ids(&json!({"photo":"a".repeat(64),"photos":["../bad"]})).is_err());
        assert!(ids(&json!({"photos":"bad"})).is_err());
        fs::write(&path, vec![b' '; crate::profile::LIMIT + 1])?;
        assert!(import(b.path(), &path).is_err());
        assert!(store(a.path(), b"GIF89a").is_err());
        let png = example(ImageFormat::Png);
        assert!(store(a.path(), &png[..png.len() / 2]).is_err());
        let key = store(a.path(), &png)?;
        let profile = json!({"journal":[{"photo":key}]});
        export(a.path(), &path, &profile)?;
        let photo = companion(&path).join(format!("{key}.png"));
        fs::write(&photo, b"other")?;
        assert!(export(a.path(), &path, &profile).is_err());
        assert_eq!(fs::read(&photo)?, b"other");
        assert!(import(b.path(), &path).is_err());
        assert!(read(b.path(), &key).is_err());
        Ok(())
    }

    #[test]
    fn cleanup_preserves_shared_photos_and_backups() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let key = store(dir, &example(ImageFormat::Png))?;
        let photo = dir.join(FOLDER).join(format!("{key}{SUFFIX}"));
        let user = json!({"journal":[{"photo":key}]});
        let empty = json!({"journal":[]});
        cleanup(dir, &empty);
        assert!(photo.exists());
        fs::File::options()
            .write(true)
            .open(&photo)?
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(90_000))?;
        cleanup(dir, &user);
        assert!(photo.exists());
        cleanup(
            dir,
            &json!({"journal":[{"photo":"a".repeat(64),"photos":["a".repeat(64),key]}]}),
        );
        assert!(photo.exists());
        let backup = dir.join("backup/user-2026-01-19.json");
        crate::atomic_write(&backup, &serde_json::to_vec(&user)?)?;
        cleanup(dir, &empty);
        assert!(photo.exists());
        fs::write(&backup, b"{")?;
        cleanup(dir, &empty);
        assert!(photo.exists());
        fs::remove_file(backup)?;
        cleanup(dir, &empty);
        assert!(!photo.exists());
        Ok(())
    }
}
