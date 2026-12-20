use super::*;
use flate2::{Compression, write::GzEncoder};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    time::Instant,
};
use tempfile::tempdir;

struct Reply(&'static str, &'static str, Vec<u8>);

// Реальный HTTP только по loopback, без обращения к GitHub и ФармТрофу.
fn fixture(path: &Path, replies: Vec<Reply>) -> SyncData {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    let mut sync = SyncData::new(path).unwrap();
    sync.client = Client::builder().no_proxy().build().unwrap();
    sync.base = Some(format!("http://{address}/"));
    sync.offline = false;
    thread::spawn(move || {
        for Reply(route, status, body) in replies {
            let (mut conn, _) = server.accept().unwrap();
            let lines = BufReader::new(&conn)
                .lines()
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            assert!(lines[0].starts_with(&format!("GET /{route}")));
            let headers = lines.join("\n").to_ascii_lowercase();
            assert!(headers.contains("cache-control: no-cache"));
            if status.starts_with("304") {
                assert!(headers.contains("if-none-match: \"test\""));
            }
            write!(conn, "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\nETag: \"test\"\r\n\r\n", body.len()).unwrap();
            conn.write_all(&body).unwrap();
        }
    });
    sync
}

fn release(db: &Value) -> Vec<Reply> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    serde_json::to_writer(&mut gz, db).unwrap();
    let bytes = gz.finish().unwrap();
    let manifest = json!({
        "generatedAt": db["generatedAt"],
        "sha256": format!("{:x}", Sha256::digest(&bytes)),
        "file": "spots.json.gz",
        "spots": db["spots"].as_array().unwrap().len(),
        "size": bytes.len(),
    });
    vec![
        Reply("manifest.json", "200 OK", manifest.to_string().into_bytes()),
        Reply("spots.json.gz", "200 OK", bytes),
    ]
}

fn sample(version: &str, count: usize) -> Value {
    let spots = vec![json!({"waterbody":"amber", "posts":[{"id":1}]}); count];
    json!({"generatedAt":version, "spots":spots})
}

#[test]
fn download_comparison_and_history_survive_restart() {
    let root = tempdir().unwrap();
    let path = root.path();
    let first = fixture(path, release(&sample("A", 2)));
    assert_eq!(first.update().unwrap(), "updated");
    assert!(first.status()["newPosts"].is_null());

    let mut db = sample("B", 2);
    db["spots"][0]["posts"] = json!([{"id":"1"},{"id":"a"},{"id":"a"},{"id":"b"},{"id":null}]);
    db["spots"][1] = json!({"waterbody":"strafnoi_prud","posts":[{"id":"other"}]});
    let second = Arc::new(fixture(path, release(&db)));
    let lock = second.file_lock("spots.lock").unwrap();
    assert!(second.refresh());
    assert_eq!(second.status()["running"], true);
    assert!(!second.refresh());
    drop(lock);
    let start = Instant::now();
    while second.status()["running"] == true {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(second.status()["ok"], true);
    assert_eq!(second.status()["result"], "updated");
    assert_eq!(second.status()["newPosts"], 2);
    assert_eq!(read_json(&path.join("spots.json")).unwrap(), db);
    let mut current = release(&db);
    current.truncate(1);
    let restarted = fixture(path, current);
    assert_eq!(restarted.update().unwrap(), "current");
    assert_eq!(
        restarted.status()["updatedAt"],
        second.status()["updatedAt"]
    );
    assert_eq!(restarted.status()["newPosts"], 2);
}

#[test]
fn reject_bad_checksum_and_short_database_then_repair_from_release() {
    let root = tempdir().unwrap();
    let path = root.path();
    let db = sample("B", 10);
    fs::write(path.join("spots.json"), db.to_string()).unwrap();
    let mut corrupt = release(&sample("C", 10));
    corrupt[1].2[0] ^= 1;
    assert!(fixture(path, corrupt).update().is_err());
    assert!(fixture(path, release(&sample("C", 8))).update().is_err());
    assert_eq!(read_json(&path.join("spots.json")).unwrap(), db);
    let full = sample("A", 12);
    let fixed = fixture(path, release(&full));
    assert_eq!(fixed.update().unwrap(), "updated");
    assert!(fixed.status()["newPosts"].is_null());
    assert_eq!(read_json(&path.join("spots.json")).unwrap(), full);
    let backup = path
        .read_dir()
        .unwrap()
        .flatten()
        .find(|f| f.file_name().to_string_lossy().starts_with("spots-backup-"))
        .unwrap();
    assert_eq!(read_json(&backup.path()).unwrap(), db);
}

#[test]
fn cafe_etag_stale_snapshot_and_invalid_orders() {
    let root = tempdir().unwrap();
    let reply = |at: i64, orders: Value| {
        let cafe = json!({"at":at, "groups":[{"at":at,"name":"Озеро","orders":orders}]});
        Reply("cafe.json?check=", "200 OK", cafe.to_string().into_bytes())
    };
    let sync = fixture(
        root.path(),
        vec![
            reply(100, json!([])),
            Reply("cafe.json?check=", "304 Not Modified", Vec::new()),
            reply(
                101,
                json!([{"expires":200,"price":"42","fish":"Линь","details":"3 шт."}]),
            ),
            reply(102, json!([{"expires":200}])),
            reply(100, json!([])),
        ],
    );
    let (_, tag) = sync.poll_cafe(None).unwrap();
    assert!(tag.is_some());
    assert_eq!(sync.cafe()["sharedAt"], 100);
    assert_eq!(sync.poll_cafe(tag.as_ref()).unwrap().1, tag);
    assert!(sync.poll_cafe(tag.as_ref()).is_ok());
    assert!(sync.poll_cafe(tag.as_ref()).is_err());
    assert!(sync.poll_cafe(tag.as_ref()).unwrap().1.is_none());
    assert_eq!(sync.cafe()["sharedAt"], 101);
    assert_eq!(sync.cafe()["groups"][0]["orders"][0]["fish"], "Линь");
}

#[test]
fn offline_uses_disk_without_starting_requests() {
    let root = tempdir().unwrap();
    let path = root.path();
    let cafe = json!({"at": 100, "groups":[{"at":100,"name":"Озеро","orders":[]}]});
    fs::write(path.join("cafe-shared.json"), cafe.to_string()).unwrap();
    let mut sync = SyncData::new(path).unwrap();
    sync.offline = true;
    let sync = Arc::new(sync);
    sync.start();
    assert!(!sync.refresh());
    assert!(sync.clock()["utcMs"].is_null());
    assert_eq!(sync.cafe()["groups"], cafe["groups"]);
    assert!(!path.join("spots.lock").exists());
    assert!(!path.join("cafe-shared.lock").exists());
}
