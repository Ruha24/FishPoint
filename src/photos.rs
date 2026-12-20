//! Фото загружаются по запросу галереи или видимых карточек.
//! Клиент передаёт только хеш, разрешённый адрес берём из текущей базы.

mod cache;
mod recognition;

use crate::assets::transport::{self, Error, Image};
use anyhow::Result;
use cache::{Cache, MAX_BYTES, Queue};
use recognition::Recognition;
use regex::Regex;
use reqwest::{
    blocking::{Client, Response},
    header::LOCATION,
};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::Read,
    path::Path,
    sync::{Arc, LazyLock, RwLock},
};

const FARM: &str = "rr4farmtrof.com";
const RF: &str = "rf4-map.ru";
const STORAGE: &str = "https://s3.ru1.storage.beget.cloud/3a1ef72e9665-farmtrof-photos";

type Index = HashMap<String, (&'static str, String)>;

fn photo_index(db: &Value) -> Index {
    static FT_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^https://rr4farmtrof\.com/media/recovery/([0-9a-f]{64})\.(?:jpg|webp)$")
            .unwrap()
    });
    static RF_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^/media/(?:spots/submissions/final|telegram)/[0-9a-f]{2}/([0-9a-f]{64})\.(?:jpg|jpeg|webp|png)$").unwrap()
    });
    let mut index = Index::new();
    for spot in db["spots"].as_array().into_iter().flatten() {
        for post in spot["posts"].as_array().into_iter().flatten() {
            let (host, pattern) = match post["source"].as_str() {
                Some("farmtrof") => (FARM, &FT_IMAGE),
                Some("rf4map") => (RF, &RF_IMAGE),
                _ => continue,
            };
            for path in post["media"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if let Some(matches) = pattern.captures(path) {
                    let path = path.trim_start_matches("https://rr4farmtrof.com");
                    index.insert(matches[1].to_owned(), (host, path.to_owned()));
                }
            }
        }
    }
    index
}

fn download(
    host: &str,
    path: &str,
    mut get: impl FnMut(&str) -> Result<Response, Error>,
) -> Result<Image, Error> {
    let first = get(&format!("https://{host}{path}"))?;
    if host != FARM || first.status() != 302 {
        return transport::read(first, MAX_BYTES);
    }
    // Допустим единственный переход, строго к тому же публичному снимку.
    let target = format!("{STORAGE}{path}");
    if first.headers().get(LOCATION).map(|v| v.as_bytes()) != Some(target.as_bytes()) {
        return Err(Error::Invalid);
    }
    if first.content_length().is_none_or(|n| n <= 4096) {
        std::io::copy(&mut first.take(4097), &mut std::io::sink()).map_err(|_| Error::Network)?;
    }
    transport::read(get(&target)?, MAX_BYTES)
}

pub struct Photos {
    client: Client,
    index: RwLock<Index>,
    sources: HashMap<&'static str, Arc<Cache>>,
    queue: Queue,
    recognition: Recognition,
}

impl Photos {
    pub fn new(data: &Path) -> Result<Self> {
        let dir = data.join("photo-cache");
        let queue = Queue::new(&dir);
        Ok(Self {
            client: transport::client(10)?,
            index: RwLock::default(),
            sources: [FARM, RF]
                .into_iter()
                .map(|host| (host, Cache::new(&dir, host)))
                .collect(),
            queue,
            recognition: Recognition::new(data),
        })
    }

    pub fn index(&self, db: &Value) {
        let index = photo_index(db);
        *self.index.write().unwrap() = index;
    }

    pub fn get(&self, key: &str) -> Option<Image> {
        let (host, path) = self.index.read().unwrap().get(key)?.clone();
        let image = self.sources[host]
            .get(&self.queue, key, crate::offline(), || {
                download(host, &path, |url| {
                    self.client.get(url).send().map_err(|_| Error::Network)
                })
            })
            .ok()??;
        self.recognition.submit(key, &image.1);
        Some(image)
    }

    pub fn snapshot(&self, cached: bool) -> Value {
        let mut info = self.recognition.snapshot();
        if cached {
            let keys = self
                .sources
                .values()
                .flat_map(|source| source.keys().unwrap_or_default())
                .collect::<Vec<_>>();
            info["cached"] = Value::from(keys);
        }
        info
    }

    pub fn close(&self) {
        self.queue.close();
        for source in self.sources.values() {
            let _ = source.flush();
        }
        self.recognition.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_known_source_and_file() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let farm = format!("https://rr4farmtrof.com/media/recovery/{a}.jpg");
        let rf = format!("/media/spots/submissions/final/bb/{b}.jpg");
        let db = json!({"spots":[{"posts":[
            {"source":"farmtrof","media":[farm,rf,format!("{farm}?x=1"),farm.replace(".com",".com.evil")]},
            {"source":"rf4map","media":[rf,farm,format!("https://rf4-map.ru{rf}"), format!("{rf}/..")]},
            {"source":"other","media":[farm]}
        ]}]});
        let index = photo_index(&db);
        assert_eq!(index.len(), 2);
        assert_eq!(index[&a], (FARM, format!("/media/recovery/{a}.jpg")));
        assert_eq!(index[&b], (RF, rf));
        let dir = tempfile::tempdir().unwrap();
        let reader = Photos::new(dir.path()).unwrap();
        reader.index(&db);
        assert!(reader.get("../user.json").is_none());
        reader.index(&json!({"spots":[]}));
        assert!(reader.get(&a).is_none());
        assert_eq!(reader.snapshot(true)["cached"], json!([]));
        assert!(reader.snapshot(false).get("cached").is_none());
        reader.close();
    }

    #[test]
    fn only_exact_redirect_no_retry_on_storage_denial() {
        let path = "/media/recovery/a.jpg";
        let target = format!("{STORAGE}{path}");
        for (host, location, n, status) in [
            (FARM, target.clone(), 2, Error::Http(429)),
            (FARM, format!("{target}?other"), 1, Error::Invalid),
            (RF, target.clone(), 1, Error::Http(302)),
        ] {
            let mut count = 0;
            let result = download(host, path, |url| {
                count += 1;
                let response = http::Response::builder();
                let response = if count == 1 {
                    assert_eq!(url, format!("https://{host}{path}"));
                    response.status(302).header(LOCATION, &location)
                } else {
                    assert_eq!(url, target);
                    response.status(429)
                };
                Ok(response.body("").unwrap().into())
            });
            assert_eq!(result, Err(status));
            assert_eq!(count, n);
        }
    }
}
