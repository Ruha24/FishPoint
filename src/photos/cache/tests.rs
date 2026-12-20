use super::*;
use std::sync::{Condvar, atomic::AtomicUsize};

fn jpeg() -> Image {
    ("image/jpeg", b"\xff\xd8\xfftest\xff\xd9".to_vec())
}

#[test]
fn two_windows_three_shared_slots_no_repeats() {
    let dir = tempfile::tempdir().unwrap();
    let queues = [Queue::new(dir.path()), Queue::new(dir.path())];
    let caches = [
        Cache::new(dir.path(), "farm"),
        Cache::new(dir.path(), "farm"),
    ];
    let calls = AtomicUsize::new(0);
    let gate = (Mutex::new(false), Condvar::new());
    thread::scope(|s| {
        let run = |i: usize, key| {
            let got = caches[i]
                .get(&queues[i], key, false, || {
                    let state = gate.0.lock().unwrap();
                    let call = calls.fetch_add(1, Ordering::SeqCst) + 1;
                    if call == 3 {
                        gate.1.notify_all();
                    }
                    let _guard = gate
                        .1
                        .wait_timeout_while(state, Duration::from_secs(8), |opened| !*opened)
                        .unwrap();
                    Ok(jpeg())
                })
                .unwrap();
            assert_eq!(got, Some(jpeg()));
        };
        let mut jobs = vec![];
        for key in ["a", "b", "c", "d", "e", "f"] {
            for i in [0, 1] {
                jobs.push(s.spawn(move || run(i, key)));
            }
        }
        let (mut opened, _) = gate
            .1
            .wait_timeout_while(gate.0.lock().unwrap(), Duration::from_secs(4), |_| {
                calls.load(Ordering::SeqCst) < 3
            })
            .unwrap();
        let db = Connection::open(&queues[0].path).unwrap();
        let active: i64 = db
            .query_row("SELECT COUNT(DISTINCT digest) FROM active", [], |row| {
                row.get(0)
            })
            .unwrap();
        *opened = true;
        gate.1.notify_all();
        drop(opened);
        assert_eq!(active, 3);
        for job in jobs {
            job.join().unwrap();
        }
    });
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    let after = Cache::new(dir.path(), "farm");
    assert_eq!(after.keys().unwrap().len(), 6);
    assert_eq!(
        after
            .get(&queues[0], "f", true, || panic!("offline"))
            .unwrap(),
        Some(jpeg())
    );
}

#[test]
fn cache_hits_and_other_host_remain_available_after_429() {
    let dir = tempfile::tempdir().unwrap();
    let q = Queue::new(dir.path());
    let first = Cache::new(dir.path(), "farm");
    let other = Cache::new(dir.path(), "rf");
    assert_eq!(
        first.get(&q, "a", false, || Ok(jpeg())).unwrap(),
        Some(jpeg())
    );
    assert_eq!(
        first.get(&q, "b", false, || Err(Error::Http(429))).unwrap(),
        None
    );
    let mut db = Connection::open(first.path.as_ref().unwrap()).unwrap();
    first
        .remember_error(Some(&mut db), "c", Error::Network)
        .unwrap();
    let after = Cache::new(dir.path(), "farm");
    assert_eq!(
        after.get(&q, "a", false, || panic!("cached")).unwrap(),
        Some(jpeg())
    );
    assert_eq!(
        after.get(&q, "new", false, || panic!("paused")).unwrap(),
        None
    );
    assert!(after.pauses.lock().unwrap().source - now() > 3590.0);
    assert_eq!(
        other.get(&q, "other", false, || Ok(jpeg())).unwrap(),
        Some(jpeg())
    );
}

#[test]
fn offline_does_not_create_miss_but_corruption_is_never_served() {
    let dir = tempfile::tempdir().unwrap();
    let q = Queue::new(dir.path());
    let cache = Cache::new(dir.path(), "rf");
    assert_eq!(
        cache.get(&q, "a", true, || panic!("offline")).unwrap(),
        None
    );
    assert_eq!(
        cache.get(&q, "a", false, || Ok(jpeg())).unwrap(),
        Some(jpeg())
    );
    Connection::open(cache.path.as_ref().unwrap())
        .unwrap()
        .execute("UPDATE photos SET checksum=x'0011'", [])
        .unwrap();
    assert_eq!(
        cache.get(&q, "a", true, || panic!("offline")).unwrap(),
        None
    );
    assert_eq!(
        cache.get(&q, "a", false, || Ok(jpeg())).unwrap(),
        Some(jpeg())
    );
    let mut broken = jpeg();
    broken.1.pop();
    assert_eq!(cache.get(&q, "b", false, || Ok(broken)).unwrap(), None);
    let next = Cache::new(dir.path(), "rf");
    assert_eq!(
        next.get(&q, "b", false, || panic!("repeated request"))
            .unwrap(),
        None
    );
    assert_eq!(next.keys().unwrap(), vec!["a"]);
}

#[test]
fn touches_before_eviction_and_no_regression_on_flush() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path(), "rf");
    let db = Connection::open(cache.path.as_ref().unwrap()).unwrap();
    let budget = jpeg().1.len() as i64 * 5 / 2;
    for key in ["a", "b"] {
        cache.store(&db, key, &jpeg(), budget).unwrap();
    }
    db.execute("UPDATE photos SET used=rowid", []).unwrap();
    assert_eq!(cache.read(&db, "a").unwrap(), Some(jpeg()));
    cache.store(&db, "c", &jpeg(), budget).unwrap();
    assert_eq!(cache.keys().unwrap(), vec!["a", "c"]);
    cache.touch("c");
    let future = now() + 5.0;
    db.execute("UPDATE photos SET used=? WHERE digest='c'", [future])
        .unwrap();
    cache.flush().unwrap();
    let used: f64 = db
        .query_row("SELECT used FROM photos WHERE digest='c'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(used, future);
}

#[test]
fn close_only_releases_own_reservations_and_reclaims_expired() {
    let dir = tempfile::tempdir().unwrap();
    let a = Queue::new(dir.path());
    let b = Queue::new(dir.path());
    let db = Connection::open(&a.path).unwrap();
    db.execute("INSERT INTO active VALUES ('a','crashed',?)", [now() - 1.0])
        .unwrap();
    let _slot_a = a.reserve("a").unwrap().unwrap();
    let _slot_b = b.reserve("b").unwrap().unwrap();
    a.close();
    let keys = db
        .prepare("SELECT digest FROM active")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>>>()
        .unwrap();
    assert_eq!(keys, vec!["b"]);
}

#[test]
fn denied_without_writable_cache() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("unavailable");
    fs::write(&file, b"x").unwrap();
    let q = Queue::new(&file);
    let cache = Cache::new(&file, "rf");
    assert!(cache.path.is_none());
    assert_eq!(
        cache.get(&q, "a", false, || Err(Error::Http(403))).unwrap(),
        None
    );
    assert_eq!(
        cache.get(&q, "b", false, || panic!("blocked")).unwrap(),
        None
    );
}
