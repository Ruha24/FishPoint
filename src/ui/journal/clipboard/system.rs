//! Читаем только картинки по запросу. Не меняем активный элемент и историю Windows.
use super::{Batch, Origin, attachment};
use crate::winrt::{Apartment, wait};
use anyhow::{Result, ensure};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use std::{
    path::{Component, Path, Prefix},
    time::{Duration, Instant},
};
use windows::{
    ApplicationModel::DataTransfer::{
        Clipboard, ClipboardHistoryItemsResultStatus as Status, DataPackageView,
        StandardDataFormats,
    },
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    },
};

const TIMEOUT: Duration = Duration::from_secs(8);

fn png(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        width > 0
            && height > 0
            && width <= 16384
            && height <= 16384
            && width * height <= 32_000_000,
        "Фото больше 32 Мп"
    );
    ensure!(rgba.len() == width * height * 4, "Неверный размер снимка");
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes).write_image(
        rgba,
        width as u32,
        height as u32,
        ExtendedColorType::Rgba8,
    )?;
    Ok(bytes)
}

fn bitmap(view: &DataPackageView) -> Result<Option<Vec<u8>>> {
    if !view.Contains(&StandardDataFormats::Bitmap()?)? {
        return Ok(None);
    }
    let end = Instant::now() + TIMEOUT;
    let reference = wait(view.GetBitmapAsync()?, end)?;
    let stream = wait(reference.OpenReadAsync()?, end)?;
    let decoder = wait(BitmapDecoder::CreateAsync(&stream)?, end)?;
    let (w, h) = (
        decoder.PixelWidth()? as usize,
        decoder.PixelHeight()? as usize,
    );
    ensure!(
        w > 0 && h > 0 && w <= 16384 && h <= 16384 && w * h <= 32_000_000,
        "Фото больше 32 Мп"
    );
    let provider = wait(
        decoder.GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &BitmapTransform::new()?,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?,
        end,
    )?;
    Ok(Some(png(w, h, &provider.DetachPixelData()?)?))
}

fn history(batch: &mut Batch) -> Result<()> {
    let _apartment = Apartment::clipboard()?;
    let result = wait(Clipboard::GetHistoryItemsAsync()?, Instant::now() + TIMEOUT)?;
    match result.Status()? {
        Status::Success => {
            let items = result.Items()?;
            for i in 0..items.Size()? {
                if batch.closed() {
                    break;
                }
                let image = items
                    .GetAt(i)
                    .and_then(|item| item.Content())
                    .map_err(Into::into)
                    .and_then(|view| bitmap(&view));
                match image {
                    Ok(Some(bytes)) => batch.push(Ok(bytes), Origin::History),
                    Ok(None) => {}
                    Err(_) => batch.report.failed += 1,
                }
            }
        }
        Status::ClipboardHistoryDisabled => {
            batch.report.history = Some(
                "История отключена. Чтобы сохранять следующие снимки, нажмите Win + V и включите журнал.",
            )
        }
        _ => batch.report.history = Some("Windows не разрешила прочитать историю буфера."),
    }
    Ok(())
}

fn picture_file(path: &Path) -> bool {
    // Не открываем сетевые пути и устройства из списка CF_HDROP.
    matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
        && path.is_absolute()
        && path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["jpg", "jpeg", "png", "webp"]
                .iter()
                .any(|ext| e.eq_ignore_ascii_case(ext))
        })
}

fn load_files(batch: &mut Batch, files: &[std::path::PathBuf]) -> bool {
    let mut matched = false;
    for path in files.iter().filter(|p| picture_file(p)) {
        if batch.closed() {
            break;
        }
        matched = true;
        batch.push(attachment::file_bytes(path), Origin::File);
    }
    matched
}

// Для текущего содержимого используем обычный буфер Windows. Запрос
// Clipboard::GetContent на STA может ждать обработки сообщений этого же потока
// и задерживать показ всей истории до истечения тайм-аута.
fn current(batch: &mut Batch) {
    let Ok(mut clipboard) = arboard::Clipboard::new() else {
        batch.report.failed += 1;
        return;
    };
    let files = clipboard.get().file_list().unwrap_or_default();
    if load_files(batch, &files) {
        return;
    }
    match clipboard.get_image() {
        Ok(image) => batch.push(
            png(image.width, image.height, &image.bytes),
            Origin::Current,
        ),
        Err(arboard::Error::ContentNotAvailable) => {}
        Err(_) => batch.report.failed += 1,
    }
}

pub(super) fn scan(batch: &mut Batch) {
    current(batch);
    if !batch.closed() && history(batch).is_err() {
        batch.report.history = Some(
            "Не удалось загрузить историю Windows. Нажмите «Обновить» или скопируйте файлы вместе в Проводнике.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::ApplicationModel::DataTransfer::DataPackage;
    use windows::Storage::Streams::{
        DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
    };

    // Проверяем активацию самого класса Clipboard в рабочем потоке.
    // Доступность API не зависит от того, включил ли пользователь историю.
    #[test]
    fn clipboard_api_activates_on_worker_without_reading_items() -> Result<()> {
        std::thread::spawn(|| -> Result<()> {
            let _apartment = Apartment::clipboard()?;
            let _enabled = Clipboard::IsHistoryEnabled()?;
            Ok(())
        })
        .join()
        .unwrap()
    }

    #[test]
    fn clipboard_preserves_colors_and_alpha() -> Result<()> {
        let rgba = [51, 107, 39, 255, 195, 91, 56, 128];
        let data = png(2, 1, &rgba)?;
        crate::journal_photos::validate(&data)?;
        assert_eq!(image::load_from_memory(&data)?.to_rgba8().as_raw(), &rgba);
        Ok(())
    }

    #[test]
    fn clipboard_windows_bitmap_and_non_image_packages() -> Result<()> {
        let _apartment = Apartment::clipboard()?;
        let plain = DataPackage::new()?;
        plain.SetText(&"Тест".into())?;
        assert!(bitmap(&plain.GetView()?)?.is_none());
        let rgba = [51, 107, 39, 255, 195, 91, 56, 255];
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(&png(2, 1, &rgba)?)?;
        wait(writer.StoreAsync()?, Instant::now() + TIMEOUT)?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let pkg = DataPackage::new()?;
        pkg.SetBitmap(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
        let result = bitmap(&pkg.GetView()?)?.unwrap();
        assert_eq!(image::load_from_memory(&result)?.to_rgba8().as_raw(), &rgba);
        Ok(())
    }

    #[test]
    fn clipboard_files_only_local_photos() {
        for file in [r"C:\Фото 1.JPEG", r"D:\Лес.png", r"E:\2.WeBp"] {
            assert!(picture_file(Path::new(file)));
        }
        for file in [
            r"\\host\share\pic.jpg",
            r"C:\не фото.txt",
            r"image.jpg.lnk",
            r"1.png",
        ] {
            assert!(!picture_file(Path::new(file)));
        }
    }
    #[test]
    fn clipboard_copied_files_are_filtered_and_keep_the_original_bytes() -> Result<()> {
        use super::super::Picker;
        let dir = tempfile::tempdir()?;
        let photos = ["amber", "ladoga"]
            .map(|name| crate::web(&format!("waterbodies/{name}.webp")).unwrap());
        let paths = ["1.WEBP", "2.webp", "3.txt", "broken.PNG"].map(|name| dir.path().join(name));
        std::fs::write(&paths[0], photos[0])?;
        std::fs::write(&paths[1], photos[1])?;
        std::fs::write(&paths[3], b"bad data")?;
        let mut picker = Picker::start(&egui::Context::default(), &[], move |batch| {
            let [a, b, c, d] = paths;
            assert!(load_files(batch, &[a.clone(), b, c, d, a]));
        });
        picker.select_all(true);
        let deadline = Instant::now() + TIMEOUT;
        while picker.report.is_none() {
            picker.poll();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(picker.report.as_ref().unwrap().failed, 1);
        let selected = picker.selected();
        assert_eq!(selected.len(), 2);
        for ((key, bytes), expected) in selected.into_iter().zip(photos) {
            assert_eq!(bytes, expected);
            assert_eq!(key, crate::journal_photos::id(expected));
        }
        Ok(())
    }
}
