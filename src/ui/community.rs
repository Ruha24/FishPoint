//! Shared water observations. Consent is local to this installation, outside
//! the exported profile. Only manually labelled, validated signatures leave it.
use super::*;
use anyhow::{Result, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path, time::SystemTime};

const ENDPOINT: &str = "https://fishpoint-waters.gauzybracelet64.chatgpt.site/v1/waters";
const ACCOUNT: &str = "water-participation.json";
const SNAPSHOT: &str = "waters-community.tsv";
const LOCAL: &str = "waters-v1.tsv";
const ALLOWED: &str = "strafnoi_prud vyunok komarinoe losinoe belaya old_burg kuori bear volkhov donets sura ladoga amber archipelago ahtuba copper tunguska yama norway";

#[derive(Serialize, Deserialize)]
struct Consent {
    enabled: bool,
    key: String,
}
impl Consent {
    fn read(dir: &Path) -> Result<Option<Self>> {
        let file = dir.join(ACCOUNT);
        if !file.try_exists()? {
            return Ok(None);
        }
        let c: Self = serde_json::from_slice(&fs::read(file)?)?;
        ensure!(c.key.len() == 64 && c.key.bytes().all(|b| b.is_ascii_hexdigit()));
        Ok(Some(c))
    }
    fn set(dir: &Path, enabled: bool) -> Result<()> {
        let mut c = match Self::read(dir)? {
            Some(c) => c,
            None if !enabled => return Ok(()),
            None => {
                let mut bytes = [0u8; 32];
                getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("random"))?;
                Self {
                    enabled,
                    key: bytes.iter().map(|b| format!("{b:02x}")).collect(),
                }
            }
        };
        c.enabled = enabled;
        crate::atomic_write(&dir.join(ACCOUNT), &serde_json::to_vec(&c)?)
    }
}

pub(super) fn known_water(slug: &str) -> bool {
    ALLOWED.split_ascii_whitespace().any(|w| w == slug)
}

fn valid(slug: &str, shape: &str, n: u32) -> bool {
    static SHAPE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^[1-9][0-9]{0,4}:[01]:[0-9]{1,3}:[0-9]{1,3}:[01]$").unwrap()
    });
    known_water(slug) && SHAPE.is_match(shape) && (10000..=10000000).contains(&n)
}
fn samples(dir: &Path) -> Result<Vec<(String, String, u32)>> {
    let path = dir.join("Catch").join(LOCAL);
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    ensure!(fs::metadata(&path)?.len() <= 131072);
    let raw = fs::read_to_string(path)?;
    let mut out = vec![];
    for line in raw.lines().rev().take(192) {
        let fields: Vec<_> = line.split('\t').collect();
        ensure!(fields.len() == 3);
        let n = fields[2].parse()?;
        ensure!(valid(fields[0], fields[1], n));
        out.push((fields[0].to_owned(), fields[1].to_owned(), n));
    }
    Ok(out)
}
#[derive(Deserialize)]
struct Summary {
    schema: u32,
    entries: Vec<(String, String, u32, u32)>,
}
fn save(dir: &Path, bytes: &[u8]) -> Result<usize> {
    let data: Summary = serde_json::from_slice(bytes)?;
    ensure!(data.schema == 1 && data.entries.len() <= 4096);
    let mut tsv = String::new();
    for (slug, shape, n, votes) in &data.entries {
        ensure!(valid(slug, shape, *n) && (1..=2000).contains(votes));
        tsv.push_str(&format!("{slug}\t{shape}\t{n}\t{votes}\n"));
    }
    crate::atomic_write(&dir.join("Catch").join(SNAPSHOT), tsv.as_bytes())?;
    Ok(data.entries.len())
}
fn read_json(response: reqwest::blocking::Response) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    response
        .error_for_status()?
        .take(300001)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 300000);
    Ok(bytes)
}
fn exchange(dir: &Path, url: &str, upload: bool) -> Result<usize> {
    let client = Client::builder()
        .https_only(!cfg!(test))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("FishPoint-waters/1")
        .timeout(Duration::from_secs(15))
        .build()?;
    if let Some(c) = Consent::read(dir)?
        && (!c.enabled || upload)
    {
        let records = if c.enabled { samples(dir)? } else { vec![] };
        let reply = client
            .post(url)
            .json(&json!({"key":c.key,"samples":records}))
            .send()?;
        ensure!(serde_json::from_slice::<Value>(&read_json(reply)?)?["ok"] == true);
        if !c.enabled && Consent::read(dir)?.is_some_and(|x| !x.enabled && x.key == c.key) {
            fs::remove_file(dir.join(ACCOUNT))?;
        }
    }
    save(dir, &read_json(client.get(url).send()?)?)
}

#[derive(Default)]
pub(super) struct Community {
    enabled: bool,
    message: String,
    next: Option<Instant>,
    checked: Option<Instant>,
    observed: Option<SystemTime>,
    sent: Option<Instant>,
    changed: bool,
    pending: Option<mpsc::Receiver<Result<usize>>>,
}
impl Community {
    pub fn new(dir: &Path) -> Self {
        let enabled = Consent::read(dir).ok().flatten().is_some_and(|c| c.enabled);
        Self {
            enabled,
            ..Default::default()
        }
    }
    pub fn poll(&mut self, dir: &Path, ctx: &Context) -> bool {
        if cfg!(test) || crate::offline() {
            return false;
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(_) => Err(anyhow::anyhow!("worker stopped")),
            };
            self.pending = None;
            if self.next.is_some() {
                return result.is_ok();
            }
            if let Ok(n) = result {
                self.message = format!("Синхронизировано · примеров в сводке — {n}");
                self.next = Some(Instant::now() + Duration::from_secs(300));
                return true;
            }
            self.message = "Синхронизация не удалась. Повтор через минуту.".into();
            self.changed = true;
            self.next = Some(Instant::now() + Duration::from_secs(60));
            return false;
        }
        if self.enabled && self.checked.is_none_or(|t| t.elapsed().as_secs() >= 3) {
            self.checked = Some(Instant::now());
            let m = fs::metadata(dir.join("Catch").join(LOCAL))
                .and_then(|v| v.modified())
                .ok();
            if self.observed != m {
                self.observed = m;
                self.changed = true;
                self.next = Some(Instant::now() + Duration::from_secs(6));
            }
        }
        if self.next.is_some_and(|t| t > Instant::now()) {
            return false;
        }
        let upload = self.enabled
            && (self.changed || self.sent.is_none_or(|t| t.elapsed().as_secs() > 86400));
        if upload {
            self.sent = Some(Instant::now());
        }
        self.changed = false;
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.next = None;
        let dir = dir.to_owned();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(exchange(&dir, ENDPOINT, upload));
            ctx.request_repaint();
        });
        false
    }
    pub fn show(&mut self, ui: &mut Ui, dir: &Path) {
        ui.collapsing("Общая база водоёмов",|ui|{
            ui.label("Сводка загружается автоматически. Одна или две установки дают подсказку. От трёх совпавших установок водоём выбирается автоматически. Ваши отметки важнее.");
            ui.label("Отправка добровольная. Передаются последние 192 ваших примера, включая прежние отметки, и случайный ключ установки. В примерах только код водоёма и числовые признаки загрузки.");
            let mut share=self.enabled;
            if ui.checkbox(&mut share,"Делиться моими примерами").changed(){
                if Consent::set(dir,share).is_ok(){
                    self.enabled=share;
                    self.changed=true;
                    self.next=Some(Instant::now());
                    self.message=if share {"Ожидается отправка"} else {"Ожидается удаление с сервера"}.into();
                }else{self.message="Не удалось сохранить настройку отправки.".into();}
            }
            ui.label("При отключении сервер удалит ваши примеры во время следующей синхронизации. Личные отметки сохранятся.");
            ui.horizontal_wrapped(|ui|{
                if crate::offline(){ui.label("Автономный режим");}
                else if self.pending.is_some(){ui.label("Синхронизация…");}
                else{
                    if ui.button("Обновить сводку").clicked(){self.next=Some(Instant::now());}
                    ui.label(&self.message);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consent_is_separate_and_only_manual_signatures_leave_the_installation() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        assert!(Consent::read(p).unwrap().is_none());
        assert!(!Community::new(p).enabled);
        Consent::set(p, true).unwrap();
        let key = Consent::read(p).unwrap().unwrap().key;
        assert!(Community::new(p).enabled);
        assert_eq!(key.len(), 64);
        let d = p.join("Catch");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("Player.log"), "private").unwrap();
        fs::write(d.join(SNAPSHOT), "sura\t21:0:0:8:0\t26500\t3\n").unwrap();
        assert!(samples(p).unwrap().is_empty());
        fs::write(d.join(LOCAL), "kuori\t21:0:0:8:0\t26500\n").unwrap();
        assert_eq!(
            samples(p).unwrap(),
            vec![("kuori".into(), "21:0:0:8:0".into(), 26500)]
        );
        fs::write(d.join(LOCAL), "private\t21:0:0:8:0\t26500\n").unwrap();
        assert!(samples(p).is_err());
        Consent::set(p, false).unwrap();
        assert!(!Community::new(p).enabled);
        assert_eq!(Consent::read(p).unwrap().unwrap().key, key);
    }

    #[test]
    fn invalid_response_preserves_valid_cache() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        assert_eq!(
            save(
                p,
                br#"{"schema":1,"entries":[["sura","21:0:0:8:0",26500,3]]}"#
            )
            .unwrap(),
            1
        );
        assert!(
            save(
                p,
                br#"{"schema":1,"entries":[["bad","21:0:0:8:0",26500,3]]}"#
            )
            .is_err()
        );
        assert!(save(p, br#"{"schema":2,"entries":[]}"#).is_err());
        assert_eq!(
            fs::read_to_string(p.join("Catch").join(SNAPSHOT)).unwrap(),
            "sura\t21:0:0:8:0\t26500\t3\n"
        );
    }
}
