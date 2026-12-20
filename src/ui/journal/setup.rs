use super::{ComboBox, RichText, Ui, Value, catalog, colors, search};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Один элемент массива соответствует одной позиции, даже если тип повторяется.
// Сочетания для донных карповых оснасток — https://rf4-map.ru/learn/carp
type Mount = (&'static str, &'static [&'static str]);
const HAIR: &[Mount] = &[
    ("Тонущий бойл", &["boilie"]),
    ("Пеллетс", &["pellet"]),
    ("Тонущий бойл + Тонущий бойл", &["boilie", "boilie"]),
    ("Пеллетс + Пеллетс", &["pellet", "pellet"]),
    ("Пеллетс + Тонущий бойл", &["pellet", "boilie"]),
];
const SNOW: &[Mount] = &[
    ("Тонущий бойл + Pop-up", &["boilie", "popup"]),
    ("Пеллетс + Pop-up", &["pellet", "popup"]),
    ("Тонущий бойл + иск. кукуруза", &["boilie", "corn"]),
    ("Пеллетс + иск. кукуруза", &["pellet", "corn"]),
];
const POP: &[Mount] = &[
    ("Pop-up", &["popup"]),
    ("Pop-up + Pop-up", &["popup", "popup"]),
    ("Pop-up + иск. кукуруза", &["popup", "corn"]),
    ("Pop-up + 2 иск. кукурузы", &["popup", "corn", "corn"]),
    ("2 иск. кукурузы", &["corn", "corn"]),
    (
        "2 иск. кукурузы + 2 иск. кукурузы",
        &["corn", "corn", "corn", "corn"],
    ),
];
const fn bunch<const N: usize>() -> [&'static str; N] {
    let mut kinds = ["maggot"; N];
    kinds[0] = "corn";
    kinds
}

const MAGGOT: &[Mount] = &[
    ("Иск. кукуруза + 5 личинок", &bunch::<6>()),
    ("Иск. кукуруза + 10 личинок", &bunch::<11>()),
    ("Иск. кукуруза + 15 личинок", &bunch::<16>()),
];
const HOOK: &[Mount] = &[
    ("Одна наживка", &["bait"]),
    ("Две наживки", &["bait", "bait"]),
];
const LIVE: &[Mount] = &[("Живец", &["live"])];
const LURE: &[Mount] = &[("Искусственная приманка", &["lure"])];
const FILLET: &[Mount] = &[("Филе", &["fillet"])];
const ZIG: &[Mount] = &[
    ("Пенка Zig-Rig", &["zig"]),
    ("Пенка Zig-Rig + Пенка Zig-Rig", &["zig", "zig"]),
    ("Пенка Zig-Rig + иск. кукуруза", &["zig", "corn"]),
];
const PILKER: &[Mount] = &[
    ("Пилкер", &["lure"]),
    ("Пилкер + филе", &["lure", "fillet"]),
];
const FLYING: &[Mount] = &[
    ("Силиконовый червь", &["lure"]),
    ("Полоска филе", &["fillet"]),
];
const MARINE: &[Mount] = &[
    ("Один поводок", &["marine"]),
    ("Два поводка", &["marine", "marine"]),
];
const PATERNOSTER: &[Mount] = &[
    ("Один поводок", &["side"]),
    ("Два поводка", &["side", "side"]),
    ("Три поводка", &["side", "side", "side"]),
];

const TYPES: &[(&str, &str)] = &[
    ("bait", "Наживка"),
    ("pellet", "Пеллетс"),
    ("popup", "Pop-up"),
    ("boilie", "Тонущий бойл"),
    ("zig", "Пенка Zig-Rig"),
    ("corn", "Иск. кукуруза"),
    ("soluble", "Растворимый бойл"),
    ("live", "Живец"),
    ("lure", "Приманка"),
    ("fillet", "Филе"),
    ("maggot", "Личинка"),
    ("dead", "Мёртвая рыбка"),
    ("marine", "Морская наживка"),
    ("side", "Насадка"),
];
fn title(kind: &str) -> &'static str {
    TYPES
        .iter()
        .find(|t| t.0 == kind)
        .map_or("Наживка", |t| t.1)
}

struct Rig {
    group: &'static str,
    name: &'static str,
    mounts: &'static [Mount],
    extra: &'static str,
    dip: bool,
}

const fn rig(
    group: &'static str,
    name: &'static str,
    mounts: &'static [Mount],
    extra: &'static str,
    dip: bool,
) -> Rig {
    Rig {
        group,
        name,
        mounts,
        extra,
        dip,
    }
}

const RIGS: &[Rig] = &[
    rig(
        "Свободный выбор",
        "",
        &[],
        "leadcore shockleader sinker feeder float bell quivertip clip depth mix pva extras extras2 extras3 speed size",
        true,
    ),
    rig("Донная", "Классическая волосяная", HAIR, CARP, true),
    rig("Донная", "Снеговик", SNOW, CARP, true),
    rig("Донная", "Классический Pop-up", POP, CARP, true),
    rig("Донная", "Метод классический", HAIR, METHOD, true),
    rig("Донная", "Метод Pop-up", POP, METHOD, true),
    rig("Донная", "Chod", POP, CARP, true),
    rig("Донная", "Hinged Stiff", POP, CARP, true),
    rig("Донная", "Maggot", MAGGOT, CARP, true),
    rig(
        "Донная",
        "Zig-Rig",
        ZIG,
        "leadcore shockleader sinker bell quivertip clip depth size",
        true,
    ),
    rig("Донная", "Простая донная", HOOK, BOTTOM, false),
    rig("Донная", "Патерностер", HOOK, BOTTOM, false),
    rig("Донная", "Инлайн", HOOK, BOTTOM, false),
    rig("Донная", "Петлевая", HOOK, BOTTOM, false),
    rig(
        "Донная",
        "Живцовая",
        LIVE,
        "sinker bell quivertip clip",
        false,
    ),
    rig("Поплавочная", "Глухая", HOOK, FLOAT, false),
    rig("Поплавочная", "Скользящий поплавок", HOOK, FLOAT, false),
    rig("Поплавочная", "Болонская", HOOK, FLOAT, false),
    rig("Поплавочная", "Матчевая", HOOK, FLOAT, false),
    rig("Поплавочная", "Карповая волосяная", HAIR, FLOAT, true),
    rig("Поплавочная", "Живцовая поплавочная", LIVE, FLOAT, false),
    rig(
        "Поплавочная",
        "Сбирулино с приманкой",
        LURE,
        "float speed",
        false,
    ),
    rig(
        "Поплавочная",
        "Сбирулино с наживкой",
        HOOK,
        "float speed",
        false,
    ),
    rig(
        "Поплавочная",
        "Сбирулино с мягкой приманкой",
        LURE,
        "float speed",
        false,
    ),
    rig(
        "Спиннинговая",
        "Искусственная приманка",
        LURE,
        "speed",
        false,
    ),
    rig("Спиннинговая", "Джиговая", LURE, SPIN, false),
    rig("Спиннинговая", "Джиг с опушкой", LURE, SPIN, false),
    rig("Спиннинговая", "Дропшот", LURE, SPIN, false),
    rig("Спиннинговая", "Отводной поводок", LURE, SPIN, false),
    rig("Спиннинговая", "Техасская", LURE, SPIN, false),
    rig("Спиннинговая", "Каролинская", LURE, SPIN, false),
    rig("Спиннинговая", "Вэки", LURE, SPIN, false),
    rig(
        "Спиннинговая",
        "Оснастка с джеркбейтом",
        LURE,
        "speed",
        false,
    ),
    rig(
        "Морская",
        "Пилкерная",
        PILKER,
        "sinker shockleader extras extras2 extras3 depth speed assist stake1 stake2 stake3",
        false,
    ),
    rig("Морская", "Донная морская", MARINE, SEA, false),
    rig("Морская", "Морской патерностер", PATERNOSTER, SEA, false),
    rig("Морская", "Джиг с приманкой", LURE, SEA_JIG, false),
    rig("Морская", "Джиг с филе", FILLET, SEA_JIG, false),
    rig(
        "Морская",
        "Донная с мёртвой рыбкой",
        &[("Мёртвая рыбка", &["dead"])],
        SEA,
        false,
    ),
    rig(
        "Морская",
        "Гигантский джиг с силиконом",
        LURE,
        SEA_JIG,
        false,
    ),
    rig(
        "Морская",
        "Гигантский джиг с рыбой",
        &[("Рыбка", &["dead"])],
        SEA_JIG,
        false,
    ),
    rig(
        "Морская",
        "Донная морская с гремящим грузом",
        MARINE,
        SEA,
        false,
    ),
    rig("Морская", "Обезьянка", FLYING, SEA, false),
];
const CARP: &str = "leadcore shockleader sinker bell quivertip clip mix pva";
const METHOD: &str = "leadcore shockleader feeder bell quivertip clip mix";
const BOTTOM: &str = "shockleader sinker feeder bell quivertip clip mix pva";
const FLOAT: &str = "float sinker depth mix";
const SPIN: &str = "sinker speed";
const SEA_JIG: &str = "sinker shockleader extras extras2 extras3 depth speed stake1 stake2 stake3";
const SEA: &str = "sinker shockleader extras extras2 extras3 depth speed";

const PARTS: &[(&str, &str)] = &[
    ("rod", "Удилище"),
    ("reel", "Катушка"),
    ("line", "Леска"),
    ("leader", "Поводок"),
    ("hook", "Крючок"),
    ("leadcore", "Лидкор"),
    ("shockleader", "Шок-лидер"),
    ("sinker", "Грузило"),
    ("feeder", "Кормушка"),
    ("float", "Поплавок"),
    ("bell", "Сигнализатор"),
    ("quivertip", "Квивертип"),
    ("clip", "Клипса, м"),
    ("depth", "Глубина, м"),
    ("size", "Размер пенки, мм"),
    ("speed", "Проводка"),
    ("mix", "Прикормка"),
    ("pva", "ПВА-стик или стрингер"),
    ("extras", "Аксессуары"),
    ("extras2", "Аксессуар 2"),
    ("extras3", "Аксессуар 3"),
    ("size2", "Размер второй пенки, мм"),
    ("assist", "Вспомогательный крючок"),
    ("stake1", "Ставка 1"),
    ("stake2", "Ставка 2"),
    ("stake3", "Ставка 3"),
    ("leader2", "Поводок 2"),
    ("hook2", "Крючок 2"),
    ("leader3", "Поводок 3"),
    ("hook3", "Крючок 3"),
];

impl Rig {
    fn parts(&self, mount: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
        let slots = self
            .mounts
            .iter()
            .find(|m| m.0 == mount)
            .map_or(&[][..], |m| m.1);
        let leaders = if matches!(slots.first(), Some(&"marine" | &"side")) {
            slots.len()
        } else {
            1
        };
        PARTS.iter().copied().filter(move |(k, _)| {
            if matches!(*k, "leader2" | "hook2") {
                return leaders >= 2;
            }
            if matches!(*k, "leader3" | "hook3") {
                return leaders >= 3;
            }
            if *k == "size2" {
                return slots == ["zig", "zig"];
            }
            matches!(*k, "rod" | "reel" | "line" | "leader" | "hook")
                || self.extra.split_whitespace().any(|a| a == *k)
        })
    }
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Setup {
    rig: String,
    mount: String,
    first: String,
    second: String,
    bait2: String,
    // Первые две позиции остаются в прежних полях catch.bait и setup.bait2.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    more: Vec<String>,
    dip: String,
    parts: BTreeMap<String, String>,
}

impl Setup {
    fn spec(&self) -> &'static Rig {
        RIGS.iter().find(|r| r.name == self.rig).unwrap_or(&RIGS[0])
    }

    fn kinds(&self) -> Vec<&'static str> {
        if let Some((_, slots)) = self.spec().mounts.iter().find(|m| m.0 == self.mount) {
            return slots.to_vec();
        }
        [&self.first, &self.second]
            .map(|key| TYPES.iter().find(|t| t.0 == key).map_or("bait", |t| t.0))
            .to_vec()
    }

    fn values<'a>(&'a self, bait: &'a str) -> impl Iterator<Item = &'a str> {
        [bait, self.bait2.as_str()]
            .into_iter()
            .chain(self.more.iter().map(String::as_str))
    }

    fn best_mount(&self, r: &Rig, bait: &str) -> &'static str {
        if let Some(m) = r.mounts.iter().find(|m| m.0 == self.mount) {
            return m.0;
        }
        let filled = self
            .kinds()
            .into_iter()
            .zip(self.values(bait))
            .filter_map(|(k, v)| (!v.is_empty()).then_some(k))
            .collect::<Vec<_>>();
        let mut best = r.mounts.first().map_or("", |m| m.0);
        let mut score = (0, 0);
        for &(name, slots) in r.mounts {
            let mut available = filled.clone();
            for kind in slots {
                if let Some(i) = available.iter().position(|k| k == kind) {
                    available.remove(i);
                }
            }
            let matches = filled.len() - available.len();
            let fit = (matches, usize::MAX - slots.len());
            if matches > 0 && fit > score {
                score = fit;
                best = name;
            }
        }
        best
    }

    fn select(&mut self, r: &Rig, mount: &str, bait: &mut String) {
        if self.rig == r.name && self.mount == mount {
            return;
        }
        let old = self.kinds();
        self.rig = r.name.into();
        self.mount = mount.into();
        self.first.clear();
        self.second.clear();
        if r.mounts.is_empty() {
            for (key, kind) in [&mut self.first, &mut self.second].into_iter().zip(&old) {
                if *kind != "bait" {
                    *key = (*kind).into();
                }
            }
        }
        let kinds = self.kinds();
        // При сдвиге позиций переносим каждую наживку только один раз,
        // в порядке насаживания, даже если у них совпадают тип или вкус.
        if old != kinds {
            let mut used = old
                .into_iter()
                .zip(self.values(bait))
                .filter_map(|(k, v)| (!v.is_empty()).then_some((k, v.to_owned())))
                .collect::<Vec<_>>();
            let mut values = kinds.into_iter().map(|kind| {
                used.iter()
                    .position(|(k, _)| *k == kind)
                    .map(|i| used.remove(i).1)
                    .unwrap_or_default()
            });
            *bait = values.next().unwrap_or_default();
            self.bait2 = values.next().unwrap_or_default();
            self.more = values.collect();
        }
        if !r.dip {
            self.dip.clear();
        }
        self.parts
            .retain(|k, _| r.parts(&self.mount).any(|(key, _)| key == k));
    }

    pub(super) fn from_row(item: &Value) -> Self {
        let mut setup: Self = serde_json::from_value(item["setup"].clone()).unwrap_or_default();
        let r = setup.spec();
        setup.rig = r.name.into();
        if r.mounts.is_empty() {
            setup.mount.clear();
            for key in [&mut setup.first, &mut setup.second] {
                if !TYPES.iter().any(|t| t.0 == key) || key == "bait" {
                    key.clear();
                }
            }
        } else {
            setup.first.clear();
            setup.second.clear();
            if !r.mounts.iter().any(|m| m.0 == setup.mount) {
                setup.mount = r.mounts[0].0.into();
            }
            if setup.kinds().len() < 2 {
                setup.bait2.clear();
            }
        }
        if !r.dip {
            setup.dip.clear();
        }
        let clean = |s: &str| s.trim().chars().take(120).collect::<String>();
        setup.bait2 = clean(&setup.bait2);
        let extra = setup.kinds().len().saturating_sub(2);
        // Раньше единственный выбор означал тип всего пучка.
        if setup.rig == "Maggot" && setup.more.is_empty() {
            setup.more.resize(extra, setup.bait2.clone());
        } else {
            setup.more.resize_with(extra, String::new);
        }
        for value in &mut setup.more {
            *value = clean(value);
        }
        setup.dip = clean(&setup.dip);
        setup.parts.retain(|k, v| {
            *v = clean(v);
            !v.is_empty() && r.parts(&setup.mount).any(|(key, _)| key == k)
        });
        setup
    }

    pub(super) fn write(&self, item: &mut Value) {
        if self != &Self::default() {
            item["setup"] = serde_json::to_value(self).unwrap();
        }
    }

    pub(super) fn summary(&self, bait: &str) -> String {
        let kinds = self.kinds();
        let mut labels = Vec::new();
        if !self.rig.is_empty() {
            labels.push(if self.mount != self.rig {
                format!("{} · {}", self.rig, self.mount)
            } else {
                self.rig.clone()
            });
        }
        let mut baits = Vec::new();
        for (kind, name) in kinds.into_iter().zip(self.values(bait)) {
            if !name.is_empty() {
                baits.push(if self.rig.is_empty() && kind != "bait" {
                    format!("{} · {name}", title(kind))
                } else {
                    name.to_owned()
                });
            }
        }
        if self.rig == "Maggot" {
            let count = |name: &str| self.values(bait).skip(1).filter(|v| *v == name).count();
            for name in ["Опарыш", "Кастер"] {
                let n = count(name);
                if n > 1 {
                    baits.retain(|v| v != name);
                    baits.push(format!("{name} × {n}"));
                }
            }
        }
        if !baits.is_empty() {
            labels.push(baits.join(" + "));
        }
        if !self.dip.is_empty() {
            labels.push(format!("Дип · {}", self.dip));
        }
        labels.join("\n")
    }

    pub(super) fn components(&self) -> Vec<String> {
        self.spec()
            .parts(&self.mount)
            .filter_map(|(key, label)| self.parts.get(key).map(|name| format!("{label} · {name}")))
            .collect()
    }

    fn choose_rig(&mut self, ui: &mut Ui, bait: &mut String) {
        caption(ui, "Тип оснастки");
        ComboBox::from_id_salt("rig")
            .width(ui.available_width())
            .height(330.)
            .truncate()
            .selected_text(if self.rig.is_empty() {
                "Свободный выбор"
            } else {
                &self.rig
            })
            .show_ui(ui, |ui| {
                let mut group = "";
                for r in RIGS {
                    // Прежний вариант оставляем доступным для уже сделанных записей.
                    if r.name == "Сбирулино с наживкой" && self.rig != r.name {
                        continue;
                    }
                    if r.group != group && !r.name.is_empty() {
                        ui.separator();
                        ui.colored_label(colors(ui).accent, r.group);
                        group = r.group;
                    }
                    if ui
                        .selectable_label(
                            r.name == self.rig,
                            if r.name.is_empty() { r.group } else { r.name },
                        )
                        .clicked()
                        && r.name != self.rig
                    {
                        self.select(r, self.best_mount(r, bait), bait);
                    }
                }
            });
    }

    fn choose_mount(&mut self, ui: &mut Ui, bait: &mut String) {
        caption(ui, "Тип монтажа");
        let r = self.spec();
        if r.mounts.is_empty() {
            ui.colored_label(colors(ui).muted, "Выберите тип каждой наживки ниже");
        } else {
            ComboBox::from_id_salt("mount")
                .height(280.)
                .width(ui.available_width())
                .truncate()
                .selected_text(&self.mount)
                .show_ui(ui, |ui| {
                    for (name, _) in r.mounts {
                        if ui.selectable_label(self.mount == *name, *name).clicked() {
                            self.select(r, name, bait);
                        }
                    }
                });
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, bait: &mut String) {
        if ui.available_width() >= 555. {
            ui.columns(2, |cols| {
                self.choose_rig(&mut cols[0], bait);
                self.choose_mount(&mut cols[1], bait);
            });
        } else {
            self.choose_rig(ui, bait);
            self.choose_mount(ui, bait);
        }
        let r = self.spec();
        let free = r.mounts.is_empty();
        let kinds = self.kinds();
        if free {
            for (i, (key, value)) in [(&mut self.first, bait), (&mut self.second, &mut self.bait2)]
                .into_iter()
                .enumerate()
            {
                ui.push_id(("free", i), |ui| {
                    slot(ui, i + 1, kinds[i], Some(key), value)
                });
            }
        } else if self.rig == "Maggot" {
            ui.push_id("corn", |ui| slot(ui, 1, kinds[0], None, bait));
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Пучок · {} шт.", kinds.len() - 1));
                for (button, option) in [("Все опарыши", "Опарыш"), ("Все кастеры", "Кастер")]
                {
                    if ui.button(button).clicked() {
                        self.bait2 = option.into();
                        self.more.fill(option.into());
                    }
                }
            });
            let columns = if ui.available_width() >= 600. {
                5
            } else if ui.available_width() >= 400. {
                3
            } else {
                2
            };
            let mut values = std::iter::once(&mut self.bait2)
                .chain(&mut self.more)
                .enumerate();
            for _ in (1..kinds.len()).step_by(columns) {
                ui.columns(columns, |cols| {
                    for (col, (i, value)) in cols.iter_mut().zip(values.by_ref()) {
                        let name = if value.is_empty() {
                            "—"
                        } else {
                            value.as_str()
                        };
                        ComboBox::from_id_salt(("larva", i))
                            .width(col.available_width())
                            .truncate()
                            .selected_text(format!("{} · {name}", i + 1))
                            .show_ui(col, |ui| {
                                for option in ["", "Опарыш", "Кастер"] {
                                    ui.selectable_value(
                                        value,
                                        option.to_owned(),
                                        if option.is_empty() {
                                            "Убрать"
                                        } else {
                                            option
                                        },
                                    );
                                }
                            });
                    }
                });
            }
        } else {
            for (i, (kind, value)) in kinds
                .iter()
                .zip([bait, &mut self.bait2].into_iter().chain(&mut self.more))
                .enumerate()
            {
                ui.push_id(("bait", i, kind), |ui| slot(ui, i + 1, kind, None, value));
            }
        }
        if r.dip {
            ui.push_id("dip", |ui| slot(ui, 0, "dip", None, &mut self.dip));
        }
        let label = if self.parts.is_empty() {
            "Компоненты снасти".into()
        } else {
            format!("Компоненты снасти · {}", self.parts.len())
        };
        egui::CollapsingHeader::new(label)
            .id_salt("gear")
            .show(ui, |ui| {
                let parts = r.parts(&self.mount).collect::<Vec<_>>();
                let n = if ui.available_width() < 460. { 1 } else { 2 };
                for row in parts.chunks(n) {
                    ui.columns(n, |cols| {
                        for (col, &(key, label)) in cols.iter_mut().zip(row) {
                            col.push_id(key, |ui| {
                                let kind = match key {
                                    "hook2" | "hook3" | "assist" => "hook",
                                    "leader2" | "leader3" => "leader",
                                    "extras2" | "extras3" => "extras",
                                    "stake1" | "stake2" | "stake3" => "side",
                                    _ => key,
                                };
                                let choices = catalog::choices(kind);
                                let mut value = self.parts.get(key).cloned().unwrap_or_default();
                                if choices.is_empty() {
                                    super::field(ui, label, &mut value, "Не указано", 120);
                                } else {
                                    caption(ui, label);
                                    search::input(
                                        ui,
                                        &mut value,
                                        "Найти или вписать",
                                        choices,
                                        120,
                                    );
                                }
                                if value.is_empty() {
                                    self.parts.remove(key);
                                } else {
                                    self.parts.insert(key.into(), value);
                                }
                            });
                        }
                    });
                }
            });
    }
}
fn caption(ui: &mut Ui, s: &str) {
    ui.colored_label(colors(ui).muted, RichText::new(s).small());
}

fn slot(ui: &mut Ui, n: usize, kind: &str, key: Option<&mut String>, value: &mut String) {
    let label = if kind == "dip" { "Дип" } else { title(kind) };
    let width = ui.available_width();
    ui.horizontal(|ui| {
        let w = if width < 480. { 139. } else { 175. };
        let mut code = kind;
        if let Some(key) = key {
            ComboBox::from_id_salt("type")
                .width(w)
                .truncate()
                .selected_text(format!("{n} · {label}"))
                .show_ui(ui, |ui| {
                    for &(code, name) in TYPES {
                        if ui.selectable_label(code == kind, name).clicked() && code != kind {
                            *key = if code == "bait" {
                                String::new()
                            } else {
                                code.into()
                            };
                            value.clear();
                        }
                    }
                });
            code = if key.is_empty() { "bait" } else { key.as_str() };
        } else {
            let text = if kind == "dip" {
                label.into()
            } else {
                format!("{n} · {label}")
            };
            ui.allocate_ui_with_layout(
                egui::vec2(w, 32.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(w);
                    ui.add(
                        egui::Label::new(RichText::new(text).color(colors(ui).accent)).truncate(),
                    );
                },
            );
        }
        ui.vertical(|ui| {
            let hint = match n {
                0 => "Без дипа",
                1 => "Найти или вписать",
                2 => "Вторая наживка",
                3 => "Третья наживка",
                4 => "Четвёртая наживка",
                _ => "Найти или вписать",
            };
            search::input(ui, value, hint, catalog::choices(code), 120);
        });
    });
}

#[cfg(test)]
mod tests;
