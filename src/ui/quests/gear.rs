//! Условия подбора отчётов. Автозачёт реальных поимок проверяется отдельно в live.
use super::{Quest, builds, capture, live, norm, s};
use crate::ui::data::value;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

// Множества удилищ, совместимых с каждым признаком поста.
// Например, патерностер подтверждает донную ловлю, но не конкретно пикер.
const POLE: u16 = 1;
const BOLO: u16 = 2;
const MATCH: u16 = 4;
const PICKER: u16 = 8;
const FEEDER: u16 = 16;
const CARP: u16 = 32;
const SPIN: u16 = 64;
const CAST: u16 = 128;
const JERK: u16 = 256;
const SEA: u16 = 512;
const FLOAT: u16 = POLE | BOLO | MATCH;
const BOTTOM: u16 = PICKER | FEEDER | CARP;
const LURE: u16 = SPIN | CAST | JERK;
const ALL: u16 = FLOAT | BOTTOM | LURE | SEA;

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(super) enum Choice {
    #[default]
    All,
    Bottom,
    Pole,
    Bolo,
    Match,
    Picker,
    Feeder,
    Carp,
    Spin,
    Cast,
    Jerk,
    Sea,
}

impl Choice {
    pub fn options(q: &Quest) -> &'static [Self] {
        use Choice::*;
        match q.method.as_str() {
            "pole_bolo" => &[All, Pole, Bolo],
            "float" => &[All, Pole, Bolo, Match],
            "bottom" => &[All, Picker, Feeder, Carp],
            "picker_feeder" => &[All, Picker, Feeder],
            "spin" => &[All, Spin, Cast],
            "" if q.allows("norway") => &[
                All, Bottom, Pole, Bolo, Match, Picker, Feeder, Carp, Spin, Cast, Jerk, Sea,
            ],
            "" | "shore" => &[
                All, Bottom, Pole, Bolo, Match, Picker, Feeder, Carp, Spin, Cast, Jerk,
            ],
            _ => &[],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все подходящие",
            Self::Bottom => "Донка",
            Self::Pole => "Мах",
            Self::Bolo => "Болонка",
            Self::Match => "Матч",
            Self::Picker => "Пикер",
            Self::Feeder => "Фидер",
            Self::Carp => "Карповое",
            Self::Spin => "Спиннинг",
            Self::Cast => "Кастинг",
            Self::Jerk => "Джерковое",
            Self::Sea => "Морская ловля",
        }
    }

    fn accepts(self, rods: u16, possible_pole: bool) -> bool {
        match self {
            Self::All => true,
            Self::Bottom => fits_method("bottom", rods, possible_pole),
            Self::Pole => fits_method("pole", rods, possible_pole),
            Self::Bolo => rods == BOLO,
            Self::Match => rods == MATCH,
            Self::Picker => rods == PICKER,
            Self::Feeder => rods == FEEDER,
            Self::Carp => rods == CARP,
            Self::Spin => matches!(rods, SPIN | LURE),
            Self::Cast => rods == CAST,
            Self::Jerk => rods == JERK,
            Self::Sea => rods == SEA,
        }
    }
}

fn rod_kind(t: &str) -> u16 {
    match t {
        "мах" | "маховое" | "маховая ловля" | "маховое удилище" => {
            POLE
        }
        "болонка" | "болонское" | "болонская ловля" | "болонское удилище" => {
            BOLO
        }
        "матч" | "матчевое" | "матчевая ловля" | "матчевое удилище" => {
            MATCH
        }
        "пикер" | "пикерное" | "пикерная ловля" => PICKER,
        "фидер" | "фидерное" | "фидерная ловля" => FEEDER,
        "карповое" | "карповая ловля" | "карповое удилище" => {
            CARP
        }
        "спиннинг" | "спиннинговое" => SPIN,
        "кастинг" | "кастинговое" | "кастинговая ловля" => CAST,
        "джерковое" | "джерковая ловля" | "джерковое удилище" => {
            JERK
        }
        "поплавочная ловля" | "поплавок" => FLOAT,
        "донная ловля" | "доночная ловля" | "донка" => BOTTOM,
        "спиннинговая ловля" | "троллинг" => LURE,
        "морская ловля в отвес" | "морское" | "морское донное" | "пилкерное" => {
            SEA
        }
        "сподовое" | "маркерное" => 0,
        _ => ALL,
    }
}

fn rig_kind(rig: &str) -> u16 {
    match rig {
        "мах" | "мах, скользящий поплавок" => POLE,
        "болонская" => BOLO,
        "матчевая" => MATCH,
        "глухая"
        | "глухая оснастка"
        | "скользящий поплавок"
        | "карповая волосяная"
        | "живцовая поплавочная" => FLOAT,
        "простая донная"
        | "простая донная оснастка"
        | "патерностер"
        | "петлевая"
        | "инлайн"
        | "классическая волосяная"
        | "классическая волосиная"
        | "классический pop-up"
        | "метод классический"
        | "метод"
        | "zig-rig"
        | "снеговик"
        | "hinged stiff"
        | "maggot" => BOTTOM,
        "живцовая" => FLOAT | BOTTOM,
        "пилкерная" | "обезьянка" | "джиг с приманкой" | "джиг с филе" => {
            SEA
        }
        name if name.starts_with("гигантский джиг")
            || name.starts_with("донная с ")
            || name.starts_with("донная морская") =>
        {
            SEA
        }
        "искусственная приманка"
        | "исскуственная приманка"
        | "джиговая"
        | "джиг с опушкой"
        | "каролинская"
        | "техасская"
        | "отводной поводок"
        | "дропшот"
        | "вэки"
        | "оснастка с джеркбейтом" => LURE,
        name if name.starts_with("сбирулино") => LURE | FLOAT,
        _ => ALL,
    }
}

fn comment_kind(comment: &str) -> u16 {
    let mut rods = ALL;
    for word in comment.split(|c: char| !c.is_alphabetic()) {
        rods &= match word {
            "мах" | "маха" | "махом" | "махе" | "махи" | "махах" | "маховую" | "маховая"
            | "маховое" | "маховой" => POLE,
            "спин" | "спинн" | "спиннинг" | "спиннингом" | "спиннинге" | "спиннинга" => {
                SPIN
            }
            "джерковое" | "джерковую" | "джерковым" | "джерковая" => {
                JERK
            }
            "поплавок" | "поплавочная" | "поплавочную" => FLOAT,
            w if w.starts_with("болон") => BOLO,
            w if w.starts_with("матч") => MATCH,
            w if w.starts_with("фидер") => FEEDER,
            w if w.starts_with("пикер") => PICKER,
            w if w.starts_with("кастинг") => CAST,
            w if w.starts_with("донк")
                || w.starts_with("донн")
                || w.starts_with("доноч")
                || w.starts_with("патерностер") =>
            {
                BOTTOM
            }
            _ => ALL,
        };
    }
    rods
}

fn bait_matches(rule: &str, text: &str) -> bool {
    let mut parts = text
        .split('+')
        .map(|s| s.split('(').next().unwrap_or("").trim());
    match rule {
        "" => true,
        "natural" => parts.all(|p| {
            live::natural(p)
                || p.starts_with("личинка ")
                || matches!(p, "зерно кукурузы" | "зерно пшеницы")
        }),
        "мотыл" => parts.any(|p| p == "мотыль"),
        "ручейник" => parts.any(|p| matches!(p, "ручейник" | "ручейник обыкновенный")),
        _ => rule.split('|').any(|word| {
            if word == "мыш" {
                text.split(|c: char| !c.is_alphabetic())
                    .any(|term| term.starts_with("мыш"))
            } else {
                text.contains(word)
            }
        }),
    }
}

fn fits_method(method: &str, rods: u16, possible_pole: bool) -> bool {
    if rods == 0 || rods == ALL {
        return false;
    }
    match method {
        "pole" => rods == POLE || (possible_pole && rods == FLOAT),
        "bolo" => rods == BOLO,
        "pole_bolo" => matches!(rods, POLE | BOLO) || (possible_pole && rods == FLOAT),
        "float" => rods & !FLOAT == 0,
        "picker" => rods == PICKER,
        "feeder" => rods == FEEDER,
        "picker_feeder" => matches!(rods, PICKER | FEEDER),
        "bottom" => rods & !BOTTOM == 0,
        "spinning" => rods == SPIN,
        "cast" => rods == CAST,
        "jerk" => rods == JERK,
        "spin" => matches!(rods, SPIN | CAST | LURE),
        _ => false,
    }
}

static CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[\s\d-])(ul|ml|mh|xh+|h+|l|m)\b").unwrap());
static COMMENT_CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(ul|ml|mh|xh+|h+|l|m)\b").unwrap());
static COMMENT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:леск[аиуе]|шнур|плетенка)\s*[:–-]?\s*(\d+(?:[,.]\d+)?\s*(?:кг|kg|г|g))\b")
        .unwrap()
});
static COMMENT_REEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:катушк[аиуе]|безынерционк[аиуе])\s*[:–-]?\s*(\d{4,5})\b").unwrap()
});
static SIZE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[^\d])(\d{4,5})(?:[^\d]|$)").unwrap());

fn class(text: &str) -> Option<&str> {
    CLASS.captures(text)?.get(1).map(|m| m.as_str())
}

fn described_class(text: &str) -> Option<&str> {
    if text.contains("ультралайт") || text.contains("ультра-лайт") || text.contains("ультра лайт")
    {
        return Some("UL");
    }
    if text.contains("медиум-лайт") || text.contains("медиум лайт") {
        return Some("ML");
    }
    if text
        .split(|c: char| !c.is_alphabetic())
        .any(|w| matches!(w, "лайт" | "лайтом" | "лайтовый" | "лайтовое"))
    {
        return Some("L");
    }
    COMMENT_CLASS.captures(text)?.get(1).map(|m| m.as_str())
}

fn reel_ok(q: &Quest, text: &str) -> Option<bool> {
    let low =
        text.contains("низкопрофил") || text.contains("low profile") || text.contains("мыльниц");
    if low {
        return Some(q.low_profile);
    }
    if text.contains("мультипликатор") || text.contains("байткаст") || text.contains("троллинг")
    {
        return Some(false);
    }
    let size = SIZE.captures(text)?[1].parse::<u32>().ok()?;
    Some(size >= 1000 && size <= q.reel_max && size.is_multiple_of(1000))
}

pub(super) fn field<'a>(p: &'a Value, kit: &'a Value, key: &str, part: &str) -> &'a str {
    let v = value(p, key);
    if matches!(v, "" | "На скрине" | "на скрине" | "?" | "—") {
        s(&kit[part]).trim()
    } else {
        v
    }
}

impl Choice {
    // None — недостаточно оснований для подбора или есть прямое противоречие.
    // Для совместимых точек отдельно показываем неуказанные параметры.
    pub fn check(self, q: &Quest, p: &Value, rigs: &Value) -> Option<Vec<&'static str>> {
        let mut missing = Vec::new();
        if self == Self::All && !q.gear_filter() {
            return Some(missing);
        }
        if self != Self::All && !Self::options(q).contains(&self) {
            return None;
        }
        let kit = builds::best_rig(p, rigs).unwrap_or(Value::Null);
        let field = |key: &str, part: &str| field(p, &kit, key, part);
        let method = norm(value(p, "method"));
        let comment = norm(s(&p["comment"]));
        if q.method == "shore" {
            let bank = comment.contains("с берега")
                || comment.contains("на берегу")
                || matches!(rod_kind(&method), BOTTOM | FLOAT);
            if !bank
                || matches!(method.as_str(), "троллинг" | "морская ловля в отвес")
                || ["с лодки", "на лодке", "с катера", "на катере", "троллинг"]
                    .iter()
                    .any(|w| comment.contains(w))
            {
                return None;
            }
        }
        let rig = norm(field("rig", "rig"));
        let photo_rig = norm(s(&kit["rig"]));
        if !q.rig.is_empty() && !q.rig.split('|').any(|allowed| allowed == rig) {
            return None;
        }
        if !q.bait.is_empty() {
            let bait = norm(field("bait", "bait"));
            let lure = norm(field("lureset", "lure"));
            if !bait_matches(&q.bait, &bait) && !bait_matches(&q.bait, &lure) {
                return None;
            }
        }
        let model = field("rod", "name");
        let restricted = !matches!(q.method.as_str(), "" | "shore");
        if restricted || self != Self::All {
            let kind = norm(field("rod_type", "type"));
            let mut rods = rod_kind(&method)
                & rig_kind(&rig)
                & rig_kind(&photo_rig)
                & rod_kind(&kind)
                & rod_kind(&norm(builds::rod_type(model)))
                & rod_kind(&norm(model));
            let words = comment_kind(&comment);
            if rods == ALL
                && !value(p, "clip").is_empty()
                && matches!(words, POLE | BOLO | MATCH | FLOAT)
            {
                return None;
            }
            rods &= words;
            // Фарм Троф иногда помечает глухой мах как карповую волосяную.
            // При клипсе или катушке такой отчёт нельзя считать подсказкой для маха.
            let possible_pole = [rig.as_str(), photo_rig.as_str()]
                .into_iter()
                .any(|r| match r {
                    "глухая" | "глухая оснастка" => true,
                    "карповая волосяная" => {
                        field("clip", "clip").is_empty()
                            && matches!(
                                norm(field("reel", "reel")).as_str(),
                                "" | "нет" | "без катушки" | "не ставится"
                            )
                    }
                    _ => false,
                });
            // Категория искусственной приманки может быть единственным признаком в посте.
            if q.method == "spin" && (!q.bait.is_empty() || !q.rig.is_empty()) {
                rods &= LURE;
            }
            if (restricted && !fits_method(&q.method, rods, possible_pole))
                || !self.accepts(rods, possible_pole)
            {
                return None;
            }
            if (rods == FLOAT
                && (self == Self::Pole || matches!(q.method.as_str(), "pole" | "pole_bolo")))
                || (rods == LURE && self == Self::Spin)
            {
                missing.push("тип удилища");
            }
        }
        if !q.power.is_empty() {
            let power = norm(field("class", "class"));
            let known = described_class(&power)
                .or_else(|| class(model))
                .or_else(|| described_class(&comment));
            if let Some(power) = known {
                if !q
                    .power
                    .split('|')
                    .any(|allowed| allowed.eq_ignore_ascii_case(power))
                {
                    return None;
                }
            } else if q.method.is_empty() {
                // №18 ограничивает только класс и леску. Случайный вид рыбы не подтверждает класс.
                return None;
            } else {
                missing.push("класс удилища");
            }
        }
        if q.line_limit > 0 {
            let grams = capture::line_grams(field("line", "line"))
                .or_else(|| capture::line_grams(&COMMENT_LINE.captures(&comment)?[1]));
            match grams {
                Some(g) if g > q.line_limit => return None,
                None => missing.push("прочность лески"),
                _ => {}
            }
        }
        if q.reel_max > 0 {
            let reel = norm(field("reel", "reel"));
            match reel_ok(q, &reel).or_else(|| reel_ok(q, &COMMENT_REEL.captures(&comment)?[1])) {
                Some(false) => return None,
                None => missing.push("катушку"),
                _ => {}
            }
        }
        Some(missing)
    }
}
