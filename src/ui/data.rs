use super::{DAY, arr, norm, s};
use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

// Разбираем по одной точке. В публикации каждое значение — объект
// {text, number}. Для показа и поиска достаточно строки. На диске остаётся
// исходная база, а в памяти не держим десятки тысяч мелких словарей.
struct CompactSpot(Value);
impl<'de> Deserialize<'de> for CompactSpot {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> std::result::Result<Self, D::Error> {
        let mut spot = Value::deserialize(reader)?;
        for p in spot["posts"].as_array_mut().into_iter().flatten() {
            if let Some(fields) = p["values"].as_object_mut() {
                for item in fields.values_mut() {
                    if let Some(text) = item.get_mut("text") {
                        *item = text.take();
                    }
                }
            }
        }
        Ok(Self(spot))
    }
}
#[derive(Deserialize)]
struct Snapshot {
    #[serde(rename = "generatedAt")]
    stamp: Value,
    waterbodies: Value,
    spots: Vec<CompactSpot>,
}
pub fn parse(bytes: &[u8]) -> Result<Value> {
    let raw: Snapshot = serde_json::from_slice(bytes)?;
    let mut result = json!({});
    result["generatedAt"] = raw.stamp;
    result["waterbodies"] = raw.waterbodies;
    result["spots"] = Value::Array(raw.spots.into_iter().map(|spot| spot.0).collect());
    Ok(result)
}

const ALIASES: &[(&str, &str)] = &[
    ("Щука", "Щука обыкновенная"),
    ("Рак", "Рак речной"),
    ("Дрейссена", "Дрейссена речная"),
    ("Пескарь", "Пескарь обыкновенный"),
    ("Плотва", "Плотва обыкновенная"),
    ("Рыба-меч", "Меч-рыба"),
    ("Квольсдорфский линь", "Линь Квольсдорфский"),
    ("Валёк обыкновенный", "Валёк"),
    ("Краснопёр Угай", "Краснопёр-угай крупночешуйчатый"),
    ("Сима проходная", "Сима"),
    ("Сиг ладожский чёрный", "Сиг чёрный"),
    ("Бельдюга живородящая", "Бельдюга европейская"),
    ("Шемая азовская", "Шемая черноморская"),
];

fn spelling(raw: &str) -> String {
    norm(raw)
        .replace('э', "е")
        .replace(['-', '–', '—'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn fish_key(name: &str) -> String {
    static KEYS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
        ALIASES
            .iter()
            .map(|(a, b)| (spelling(a), spelling(b)))
            .collect()
    });
    let key = spelling(name);
    KEYS.get(&key).cloned().unwrap_or(key)
}
pub fn fish_img(name: &str) -> String {
    static IMAGES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
        let mut out = HashMap::new();
        let data: Value = serde_json::from_slice(crate::web("cafe-fish.json").unwrap()).unwrap();
        for (name, file) in data.as_object().unwrap() {
            let key = fish_key(name);
            if !out.contains_key(&key) || spelling(name) == key {
                out.insert(key, format!("/assets/fish/{}", s(file)));
            }
        }
        out
    });
    IMAGES.get(&fish_key(name)).cloned().unwrap_or_default()
}
pub fn valid_marker(spot: &Value) -> bool {
    ["fx", "fy"].iter().all(|k| {
        spot["map"][*k]
            .as_f64()
            .is_some_and(|x| (0.0..=1.0).contains(&x))
    })
}
pub fn field(item: &Value) -> &str {
    item.as_str().unwrap_or_else(|| s(&item["text"])).trim()
}
pub fn value<'a>(p: &'a Value, k: &str) -> &'a str {
    field(&p["values"][k])
}
#[derive(Default, Debug)]
pub struct Activity {
    pub score: u32,
    pub latest: i64,
    pub recent: usize,
    pub authors: usize,
    pub days: usize,
}
pub fn activity(spot: &Value, indices: &[usize], now: i64) -> Activity {
    let (mut days, mut authors, mut ids) = (HashSet::new(), HashSet::new(), HashSet::new());
    let mut latest = 0;
    for &i in indices {
        let p = &spot["posts"][i];
        let stamp = p["_ts"].as_i64().unwrap_or(0);
        if stamp <= 0 || stamp > now + 300000 {
            continue;
        }
        latest = latest.max(stamp);
        if now - stamp > 7 * DAY {
            continue;
        }
        let a = norm(value(p, "author").trim_start_matches('@'));
        if !matches!(
            a.as_str(),
            "" | "аноним" | "не указан" | "неизвестно" | "unknown" | "-" | "—"
        ) {
            authors.insert(a);
        }
        ids.insert(&p["id"]);
        days.insert((stamp + 10800000) / DAY);
    }
    let factor = |n: usize, d: f64| (n.saturating_sub(1) as f64 / d).min(1.0);
    let age = (now - latest).max(0) as f64 / DAY as f64;
    let score = if latest == 0 {
        0
    } else {
        (60. * 2f64.powf(-age / 3.)
            + 20. * factor(authors.len(), 3.)
            + 10. * factor(days.len(), 2.)
            + 10. * factor(ids.len(), 5.))
        .round() as u32
    };
    Activity {
        score,
        latest,
        recent: ids.len(),
        authors: authors.len(),
        days: days.len(),
    }
}

pub type Rows = Vec<(usize, Vec<usize>)>;
#[derive(Default)]
pub struct Db {
    pub waters: Vec<Value>,
    pub spots: Vec<Value>,
    pub stamp: String,
    pub fish: Vec<String>,
    pub countries: BTreeMap<String, String>,
    pub grounds: HashMap<String, Rows>,
    pub names: HashMap<String, String>,
}

impl Db {
    pub fn from_json(mut db: Value) -> Result<Self> {
        let mut waters = db["waterbodies"]
            .as_array_mut()
            .map(std::mem::take)
            .context("Нет водоёмов")?;
        let mut spots = db["spots"]
            .as_array_mut()
            .map(std::mem::take)
            .context("Нет точек")?;
        waters.retain(|w| w["slug"] != "strafnoi_prud");
        waters.sort_by_key(|w| w["level"].as_u64().unwrap_or_default());
        spots.retain(|w| w["waterbody"] != "strafnoi_prud");
        let mut variants: HashMap<String, BTreeMap<String, usize>> = HashMap::new();
        let mut countries = BTreeMap::new();
        for spot in &spots {
            for p in arr(&spot["posts"]) {
                for name in arr(&p["species"]).iter().map(s) {
                    let k = fish_key(name);
                    if !k.is_empty() {
                        *variants
                            .entry(k)
                            .or_default()
                            .entry(name.trim().to_owned())
                            .or_default() += 1;
                    }
                }
                let c = s(&p["country"]);
                if c.is_empty() {
                    countries.insert("none".to_owned(), "Без страны".to_owned());
                } else {
                    countries
                        .entry(c.to_owned())
                        .or_insert_with(|| s(&p["countryName"]).to_owned());
                }
            }
        }
        let mut names: HashMap<String, String> = variants
            .into_iter()
            .map(|(k, list)| {
                let name = list
                    .into_iter()
                    .min_by_key(|(name, n)| {
                        (
                            std::cmp::Reverse(*n),
                            name.chars().filter(|c| c.is_uppercase()).count(),
                        )
                    })
                    .unwrap()
                    .0;
                (k, name)
            })
            .collect();
        for (_, name) in ALIASES {
            if let Some(v) = names.get_mut(&fish_key(name)) {
                *v = (*name).to_owned()
            }
        }
        let mut fish = names.values().cloned().collect::<Vec<_>>();
        fish.sort_by_cached_key(|x| norm(x));
        let mut grounds: HashMap<String, Rows> = HashMap::new();
        for (si, spot) in spots.iter_mut().enumerate() {
            let eligible =
                !s(&spot["coord"]).is_empty() && (spot["map"].is_null() || valid_marker(spot));
            let posts = spot["posts"].as_array_mut().context("Нет списка постов")?;
            for p in posts.iter_mut() {
                let ts = chrono::DateTime::parse_from_rfc3339(s(&p["date"]))
                    .map(|d| d.timestamp_millis())
                    .unwrap_or_default();
                p["_ts"] = ts.into();
                let mut unique = Vec::new();
                for name in arr(&p["species"]) {
                    if let Some(canon) = names.get(&fish_key(s(name)))
                        && !unique.contains(canon)
                    {
                        unique.push(canon.clone())
                    }
                }
                p["species"] = json!(unique);
                if p["values"]["gadd"].is_null()
                    && p["values"]["gflavor"].is_null()
                    && let Some((base, rest)) = value(p, "gbase").split_once("Добавки:")
                    && let Some((add, flavor)) = rest.split_once("Ароматизатор:")
                {
                    let parts = [base, add, flavor].map(|x| json!({"text":x.trim()}));
                    for (k, v) in ["gbase", "gadd", "gflavor"].into_iter().zip(parts) {
                        p["values"][k] = v;
                    }
                }
            }
            posts.sort_by_key(|p| std::cmp::Reverse(p["_ts"].as_i64().unwrap_or_default()));
            if eligible {
                for (pi, p) in posts.iter().enumerate() {
                    for f in arr(&p["species"]) {
                        let rows = grounds.entry(fish_key(s(f))).or_default();
                        if rows.last().is_none_or(|(idx, _)| *idx != si) {
                            rows.push((si, Vec::new()))
                        }
                        rows.last_mut().unwrap().1.push(pi);
                    }
                }
            }
        }
        Ok(Self {
            waters,
            spots,
            fish,
            names,
            countries,
            grounds,
            stamp: s(&db["generatedAt"]).to_owned(),
        })
    }
    pub fn fresh(&self, water: &str, fish: &str, now: i64) -> usize {
        self.grounds
            .get(&fish_key(fish))
            .into_iter()
            .flatten()
            .filter(|(si, ps)| {
                let spot = &self.spots[*si];
                spot["waterbody"] == water
                    && spot["posts"][ps[0]]["_ts"].as_i64().unwrap_or(0) >= now - 7 * DAY
            })
            .count()
    }
    pub fn name(&self, slug: &str) -> &str {
        self.waters
            .iter()
            .find(|w| w["slug"] == slug)
            .map(|w| s(&w["name"]))
            .unwrap_or_default()
    }
}

pub fn default_filters() -> Value {
    json!({"q":"","wbs":[],"fish":[],"countries":[],"flags":[],"days":0,"level":"","view":"fish","sort":"name","budget":"","buildSource":"","cafeSort":"price","tab":"spots"})
}
pub fn prepare_user(mut user: Value) -> Value {
    let defaults = json!({"v":1,"favs":[],"notes":{},"me":{},"heat":false,"journal":[],
      "theme":{"panels":"classic","cards":"inventory","scene":"game"},"filters":default_filters()});
    if !user.is_object() {
        return defaults;
    }
    for (k, v) in defaults.as_object().unwrap() {
        if std::mem::discriminant(&user[k]) != std::mem::discriminant(v) {
            user[k] = v.clone();
        }
        if let Some(map) = v.as_object() {
            for (field, default) in map {
                if std::mem::discriminant(&user[k][field]) != std::mem::discriminant(default) {
                    user[k][field] = default.clone()
                }
            }
        }
    }
    for (field, allowed) in [
        ("cards", &["inventory", "showcase", "classic"][..]),
        ("panels", &["classic", "graphite", "khaki"][..]),
        ("scene", &["game", "dawn", "north", "classic"][..]),
    ] {
        if !allowed.contains(&s(&user["theme"][field])) {
            user["theme"][field] = defaults["theme"][field].clone();
        }
    }
    user["filters"]["flags"] = json!([]);
    if user["filters"]["tab"] == "spots" {
        user["filters"]["wbs"] = json!([]);
    }
    user
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fish_aliases_and_activity() {
        assert_eq!(
            fish_key("Квольсдорфский линь"),
            fish_key("Линь Квольсдорфский")
        );
        assert_ne!(fish_key("Линь"), fish_key("Линь Квольсдорфский"));
        let posts=(0..6).map(|i|json!({"id":i,"_ts":(10-i)*DAY,"values":{"author":{"text":format!("Рыбак {i}")}}})).collect::<Vec<_>>();
        let spot = json!({"posts":posts});
        assert_eq!(activity(&spot, &[0, 1, 2, 3, 4, 5], 10 * DAY).score, 100);
        assert_eq!(activity(&spot, &[3], 10 * DAY).score, 30);
        assert_eq!(activity(&spot, &[0], 9 * DAY).score, 0);
    }
}
