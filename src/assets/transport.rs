//! Одинаковые сетевые ограничения для карт, иконок и фотографий.

use reqwest::{
    blocking::{Client, Response},
    header::CONTENT_TYPE,
    redirect, retry,
};
use std::{io::Read, time::Duration};

pub(crate) type Image = (&'static str, Vec<u8>);

#[derive(Debug, PartialEq)]
pub(crate) enum Error {
    Http(u16),
    Invalid,
    Network,
}

pub(crate) fn client(timeout: u64) -> reqwest::Result<Client> {
    Client::builder()
        .user_agent("FishPoint")
        .https_only(true)
        .no_proxy()
        .http1_only()
        .redirect(redirect::Policy::none())
        .retry(retry::never())
        .pool_idle_timeout(Duration::from_secs(3))
        .pool_max_idle_per_host(3)
        .timeout(Duration::from_secs(timeout))
        .build()
}

pub(crate) fn mime(value: &str) -> Option<&'static str> {
    ["image/jpeg", "image/png", "image/webp"]
        .into_iter()
        .find(|kind| value.eq_ignore_ascii_case(kind))
}

// Сохраняем те же байты, которые прислал источник, даже для миниатюр.
pub(crate) fn read(response: Response, limit: u64) -> Result<Image, Error> {
    if response.status() != 200 {
        return Err(Error::Http(response.status().as_u16()));
    }
    let kind = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .and_then(|v| mime(v.trim()))
        .ok_or(Error::Invalid)?;
    let size = response.content_length();
    if size.is_some_and(|n| n > limit) {
        return Err(Error::Invalid);
    }
    let mut body = Vec::with_capacity(size.unwrap_or(0) as usize);
    response
        .take(limit + 1)
        .read_to_end(&mut body)
        .map_err(|_| Error::Network)?;
    let length = body.len() as u64;
    if length == 0 || length > limit || size.is_some_and(|n| n != length) {
        return Err(Error::Invalid);
    }
    Ok((kind, body))
}

pub(crate) fn webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && bytes.starts_with(b"RIFF")
        && &bytes[8..12] == b"WEBP"
        && u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize == bytes.len() - 8
}
