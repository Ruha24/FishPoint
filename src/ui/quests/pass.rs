//! Импорт открытой карточки MMXXVII. Уточняем счётчик по карточке,
//! сохраняя известные виды за пределами видимой страницы.
use super::*;

// Сигналы и подсказки из садка живут только до смены журнала.
// Нельзя сопоставить рыбу с конкретным забросом по порядку карточек.
#[derive(Default)]
pub(in crate::ui) struct Recovery {
    pub(in crate::ui) earlier: usize,
    pub(in crate::ui) poles: usize,
    small: std::collections::BTreeMap<String, usize>,
}

impl Recovery {
    pub(in crate::ui) fn receive(&mut self, fields: &[String]) -> bool {
        match fields.first().map(String::as_str) {
            Some("history") => {
                *self = Self::default();
                if let [_, total, poles] = fields
                    && let (Ok(n), Ok(m)) = (total.parse(), poles.parse())
                    && m <= n
                {
                    self.earlier = n;
                    self.poles = m;
                }
            }
            Some("keepnet") => {
                if self.poles > 0 && fields.len() <= 101 {
                    let q = &BOOKS[0].quests[31];
                    for cell in &fields[1..] {
                        if let Some((fish, weight)) = cell.split_once('|')
                            && let Ok(g @ 1..=100) = weight.parse::<usize>()
                            && let Some(name) = q.choices.get(&fish_key(fish))
                        {
                            let min = self.small.entry(name.clone()).or_insert(g);
                            *min = (*min).min(g);
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn show(&self, ui: &mut Ui, v: &mut View, book: &Book, q: &Quest) {
        if self.earlier == 0 || book.done(v.user, q) || book.filled(v.user, q) {
            return;
        }
        let pole = book.key == "extra" && q.number == 32 && self.poles > 0;
        let choices: Vec<_> = self
            .small
            .iter()
            .filter(|(name, _)| {
                pole && !arr(book.entry(v.user, q))
                    .iter()
                    .any(|n| s(n) == name.as_str())
            })
            .collect();
        if choices.is_empty() {
            ui.collapsing("Улов до запуска FishPoint", |ui| {
                ui.label(format!("Сигналов в журнале до подключения · {}. Вид и вес там не указаны. Открой {} в пассе РР4 на 3–4 секунды. Оставь номер, счётчик и нужную рыбу видимыми.", self.earlier, book.label(q)));
                if pole {
                    ui.label("Можно также открыть садок в РР4. Здесь появятся виды до 100 г для подтверждения.");
                }
                ui.label("Для чтения включи «Авточтение снасти и пасса» во вкладке «Улов».");
            });
        } else {
            ui.label("Из садка РР4 · нажми только на рыбу, пойманную махом с леской до 1,5 кг");
            ui.horizontal_wrapped(|ui| {
                for (name, grams) in choices {
                    if ui.button(format!("+ {name} · {grams} г")).clicked() {
                        credit::edit(v, |user| book.toggle(user, q, name));
                    }
                }
            });
        }
    }
}

// Очки РР4 и локальные отметки могут относиться к одним и тем же
// заданиям. Никогда не складываем их и не угадываем задания по сумме.
fn read_overview(user: &mut Value, fields: &[String]) -> Option<String> {
    let [_, branch, score, maximum, gifts, total, rows @ ..] = fields else {
        return None;
    };
    let book = BOOKS.iter().find(|b| b.key == *branch)?;
    let score = score.parse::<usize>().ok()?;
    let maximum = maximum.parse::<usize>().ok()?;
    if maximum != book.maximum()
        || score > maximum
        || total.parse::<usize>().ok()? != book.gifts.len()
        || gifts.parse::<usize>().ok()? != book.gifts.partition_point(|g| g.points <= score)
        || rows.len() > book.quests.len()
    {
        return None;
    }

    let mut updated = json!({(FIELD):user[FIELD]});
    if !updated[FIELD].is_object() {
        updated[FIELD] = json!({});
    }
    if !updated[FIELD]["gamePoints"].is_object() {
        updated[FIELD]["gamePoints"] = json!({});
    }
    updated[FIELD]["gamePoints"][branch] = json!(score);
    // Не пересчитываем отметки и связи между заданиями при чтении
    // только заголовка. В нём нет сведений о конкретных поимках.
    let mut visible_points = 0;
    let mut previous = 0;
    if !rows.is_empty() {
        credit::strip(&mut updated);
    }
    for row in rows {
        let mut parts = row.split('|');
        let id = parts.next()?.parse::<usize>().ok()?;
        let cost = parts.next()?.parse::<usize>().ok()?;
        let arc = parts.next()?.parse::<usize>().ok()?;
        let q = book.quests.get(id.checked_sub(1)?)?;
        if id <= previous
            || id != q.number
            || cost != q.points
            || arc > 180
            || parts.next().is_some()
        {
            return None;
        }
        previous = id;
        let old = updated[FIELD]["passCount"][branch][id.to_string()]
            .as_u64()
            .unwrap_or(0);
        if arc == 180 {
            // Почти полную дугу можно принять за галочку. Если число видов
            // уже известно, последний шаг подтверждаем карточкой или уловом.
            if old > 0 && old < q.species_goal as u64 && !book.done(&updated, q) {
                continue;
            }
            visible_points += cost;
            if visible_points > score {
                return None;
            }
            book.mark(&mut updated, q, true);
            if q.species_goal > 0 {
                updated[FIELD]["passCount"][branch][id.to_string()] = json!(q.species_goal);
            }
        } else if q.species_goal > 1 && !book.done(&updated, q) {
            // Дуга измерена по 180 отсчётам. У границы двух значений
            // ждём карточку с точным числом. Виды и вес не достраиваем.
            let scaled = arc * q.species_goal;
            let n = (scaled + 90) / 180;
            if n > 0 && n < q.species_goal && scaled.abs_diff(180 * n) <= 54 && n as u64 > old {
                updated[FIELD]["passCount"][branch][id.to_string()] = json!(n);
            }
        }
    }
    if !rows.is_empty() {
        credit::apply(&mut updated);
    }
    if updated[FIELD] == user[FIELD] {
        return None;
    }
    user[FIELD] = updated[FIELD].take();
    let name = if branch == "extra" {
        "Экстра"
    } else {
        "Обычные"
    };
    Some(format!("Пасс РР4 · {name} · {score}/{maximum} очк."))
}

fn card_fish(q: &Quest, row: &str) -> Option<(String, Value)> {
    let mut cells = row.split('|');
    let key = fish_key(cells.next()?);
    let name = if q.species_goal > 0 {
        q.choices.get(&key)?
    } else if !q.fish.is_empty() {
        q.fish.iter().find(|f| fish_key(f) == key)?
    } else {
        static NAMES: LazyLock<std::collections::BTreeMap<String, String>> = LazyLock::new(|| {
            let all: std::collections::BTreeMap<String, String> =
                serde_json::from_slice(crate::web("cafe-fish.json").unwrap()).unwrap();
            all.into_keys()
                .filter(|n| n.chars().any(char::is_lowercase))
                .map(|n| (fish_key(&n), n))
                .collect()
        });
        NAMES.get(&key)?
    };
    let grams = cells.next()?.parse::<usize>().ok()?;
    let water = cells.next()?;
    let rig = cells.next()?;
    let bait = cells.next()?;
    let cm = cells.next()?;
    if cells.next().is_some()
        || !(1..=5_000_000).contains(&grams)
        || grams < q.min_grams
        || q.small && grams > 100
        || !water.is_empty() && !q.allows(water)
        || rig.len() > 180
        || bait.len() > 240
        || cm.len() > 8
    {
        return None;
    }
    let lake = if water.is_empty() && q.waters.len() == 1 {
        &q.waters[0]
    } else {
        water
    };
    Some((
        name.clone(),
        json!({"grams":grams,"water":lake,"rig":rig,"bait":bait,"cm":cm}),
    ))
}

fn merge_fish(stored: &mut Value, detail: Value) {
    if stored.is_null() || stored["grams"] != detail["grams"] {
        *stored = detail;
    } else {
        for key in ["water", "rig", "bait", "cm"] {
            if s(&stored[key]).is_empty() && !s(&detail[key]).is_empty() {
                stored[key] = detail[key].clone();
            }
        }
    }
}

pub(in crate::ui) fn read_card(user: &mut Value, fields: &[String]) -> Option<String> {
    if fields.first().is_some_and(|tag| tag == "season") {
        return read_overview(user, fields);
    }
    let [tag, branch, id, unit, n, total, rows @ ..] = fields else {
        return None;
    };
    if tag != "pass" || rows.len() > 64 {
        return None;
    }
    let book = BOOKS.iter().find(|b| b.key == *branch)?;
    let number = id.parse::<usize>().ok()?;
    let q = book.quests.get(number.checked_sub(1)?)?;
    let count = n.parse::<usize>().ok()?;
    let goal = total.parse::<usize>().ok()?;
    if q.number != number || *id != number.to_string() || count == 0 || count > goal {
        return None;
    }
    let complete = match unit.as_str() {
        "done" if count == 1 && goal == 1 => true,
        "steps"
            if goal == q.species_goal
                || (q.species_goal == 0 && q.grams_goal == 0 && goal == 1) =>
        {
            count == goal
        }
        "grams" if goal == q.grams_goal => count == goal,
        _ => return None,
    };
    let limit = if complete { q.species_goal } else { count };
    let details: Vec<_> = rows.iter().filter_map(|row| card_fish(q, row)).collect();
    if !rows.is_empty() && details.is_empty() {
        return None;
    }
    let label = book.label(q);
    let mut updated = json!({(FIELD):user[FIELD]});
    credit::strip(&mut updated);
    if q.species_goal > 0 {
        let mut names = arr(book.entry(&updated, q)).to_vec();
        for (name, detail) in details {
            if !names.iter().any(|n| fish_key(s(n)) == fish_key(&name)) {
                if names.len() >= limit {
                    continue;
                }
                names.push(json!(name));
            }
            let stored = &mut updated[FIELD]["passFish"][branch][id][&name];
            merge_fish(stored, detail);
        }
        // Точное число заменяет и завышенную оценку по дуге. Не удаляем
        // известные поимки, если OCR прочитал меньше шагов, чем есть видов.
        if names.len() <= limit {
            updated[FIELD]["passCount"][branch][id] = json!(limit);
            if !complete && book.done(&updated, q) {
                book.mark(&mut updated, q, false);
            }
        }
        if !names.is_empty() {
            book.set_entry(&mut updated, q, Value::Array(names));
        }
    } else {
        // Список поимок не суммируем. В зачёт веса идёт только число из РР4.
        if !details.is_empty() {
            let stored = &mut updated[FIELD]["passRows"][branch][id];
            let mut records = arr(stored).to_vec();
            let mut occurrences = std::collections::BTreeMap::new();
            for (name, mut detail) in details {
                detail["name"] = json!(name);
                let ordinal = occurrences
                    .entry((name.clone(), detail["grams"].as_u64()))
                    .or_insert(0);
                let position = *ordinal;
                *ordinal += 1;
                if let Some(record) = records
                    .iter_mut()
                    .filter(|r| r["name"] == name && r["grams"] == detail["grams"])
                    .nth(position)
                {
                    merge_fish(record, detail);
                } else if q.grams_goal > 0 || records.is_empty() {
                    records.push(detail);
                }
            }
            *stored = Value::Array(records);
        }
        if unit == "grams" && count as u64 > book.entry(&updated, q).as_u64().unwrap_or_default() {
            book.set_entry(&mut updated, q, json!(count));
        }
    }
    if complete {
        book.mark(&mut updated, q, true);
    }
    credit::apply(&mut updated);
    if updated[FIELD] == user[FIELD] {
        return None;
    }
    user[FIELD] = updated[FIELD].take();
    let status = if complete {
        "выполнено".to_owned()
    } else if q.species_goal > 0 {
        let seen = arr(book.entry(user, q)).len();
        if seen < count {
            format!("распознано видов {seen} из {count} в игре")
        } else {
            format!("{seen}/{goal} видов")
        }
    } else {
        format!("{count}/{goal} г")
    };
    Some(format!("Пасс РР4 · {label} · {status}"))
}
