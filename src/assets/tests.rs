use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
const MAP: &str = "maps/map-vyunok.webp";
const FISH: &str = "fish/recovered_c.carp_m.png";

fn example() -> &'static [u8] {
    crate::web("waterbodies/vyunok.webp").unwrap()
}

#[test]
fn catalog_is_closed_and_permits_dotted_filenames() {
    let dir = tempfile::tempdir().unwrap();
    let assets = Assets::new(dir.path()).unwrap();
    assert!(assets.contains(FISH));
    assert!(assets.contains("fish/recovered_c.roach_m.png"));
    for key in [
        "../user.json",
        "maps/unknown.webp",
        "https://example.com",
        "fish/a.png?query",
    ] {
        assert!(!assets.contains(key));
        assert_eq!(assets.get(key), None);
    }
    assert_eq!(
        assets
            .urls
            .keys()
            .filter(|k| k.starts_with("maps/"))
            .count(),
        18
    );
    assert!(assets.urls.keys().any(|k| k.starts_with("gear/")));
}

#[test]
fn validate_original_bytes_and_limit() {
    let raw = example();
    assert!(valid(MAP, raw));
    assert!(!valid(FISH, raw));
    assert!(!valid(MAP, &raw[..raw.len() - 1]));
    assert!(valid(&format!("gear/{:x}.webp", Sha256::digest(raw)), raw));
    assert!(!valid("gear/wrong.webp", raw));
    let response = || {
        http::Response::builder()
            .header("Content-Type", "image/webp")
            .body(raw)
            .unwrap()
            .into()
    };
    assert_eq!(
        transport::read(response(), raw.len() as u64 - 1),
        Err(Error::Invalid)
    );
    assert_eq!(
        transport::read(response(), raw.len() as u64).unwrap().1,
        raw
    );
}

#[test]
fn duplicate_download_shared_and_failed_refresh_preserves_copy() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Assets::new(dir.path()).unwrap();
    let other = Assets::new(dir.path()).unwrap();
    let calls = AtomicUsize::new(0);
    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let data = cache.transfer(MAP, false, || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(100));
                    Ok(example().to_owned())
                });
                assert_eq!(data.unwrap(), example());
            });
        }
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(other.info()["maps"], 1);
    assert_eq!(other.info()["bytes"], example().len());
    assert_eq!(cache.transfer(MAP, true, || Err(Error::Network)), None);
    assert_eq!(cache.get(MAP).unwrap().1, example());
    assert_eq!(other.get(MAP).unwrap().1, example());
}

#[test]
fn independent_sources_and_icon_budget() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Assets::new(dir.path()).unwrap();
    assert_eq!(cache.transfer(FISH, false, || Err(Error::Http(429))), None);
    assert_eq!(
        cache.transfer("fish/recovered_c.roach_m.png", false, || panic!("paused")),
        None
    );
    assert_eq!(
        cache
            .transfer(MAP, false, || Ok(example().to_vec()))
            .unwrap(),
        example()
    );
    for key in cache
        .urls
        .keys()
        .filter(|key| key.starts_with("gear/"))
        .take(2)
    {
        cache.save(key, example()).unwrap();
    }
    cache.trim(
        &mut cache.files.lock().unwrap(),
        example().len() as u64 * 3 / 2,
    );
    assert_eq!(cache.info()["gear"], 1);
    assert_eq!(cache.get(MAP).unwrap().1, example());
}
