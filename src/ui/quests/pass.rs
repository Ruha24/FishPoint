//! Импорт открытой карточки MMXXVII. Счётчик игры задаёт верхнюю границу
//! добавляемых видов, а не количество новых поимок. Старые отметки сохраняются.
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

pub(in crate::ui) fn read_card(user: &mut Value, fields: &[String]) -> Option<String> {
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
    let mut details = Vec::new();
    if q.species_goal > 0 {
        for row in rows {
            let mut cells = row.split('|');
            let key = fish_key(cells.next()?);
            let name = q.choices.get(&key)?;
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
                || details.iter().any(|(n, _)| n == name)
            {
                return None;
            }
            let lake = if water.is_empty() && q.waters.len() == 1 {
                &q.waters[0]
            } else {
                water
            };
            details.push((
                name.clone(),
                json!({"grams":grams,"water":lake,"rig":rig,"bait":bait,"cm":cm}),
            ));
        }
        if details.len() > limit {
            return None;
        }
    }
    let label = book.label(q);
    let mut updated = json!({(FIELD):user[FIELD]});
    credit::strip(&mut updated);
    if q.species_goal > 0 {
        let mut names = arr(book.entry(&updated, q)).to_vec();
        for (name, detail) in details {
            if !names.iter().any(|n| fish_key(s(n)) == fish_key(&name)) {
                names.push(json!(name));
            }
            let stored = &mut updated[FIELD]["passFish"][branch][id][&name];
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
        if names.len() > limit {
            return None;
        }
        // Остальные виды могут быть за пределами видимой страницы. Не добавляем
        // фиктивных рыб и не складываем счётчик игры с локальными поимками.
        if unit == "steps"
            && count > names.len()
            && count as u64
                > updated[FIELD]["passCount"][branch][id]
                    .as_u64()
                    .unwrap_or_default()
        {
            updated[FIELD]["passCount"][branch][id] = json!(count);
        }
        if !names.is_empty() {
            book.set_entry(&mut updated, q, Value::Array(names));
        }
    } else if unit == "grams" && count as u64 > book.entry(&updated, q).as_u64().unwrap_or_default()
    {
        book.set_entry(&mut updated, q, json!(count));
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
            format!("видов {seen} из {count} в игре · прокрути список")
        } else {
            format!("{seen}/{goal} видов")
        }
    } else {
        format!("{count}/{goal} г")
    };
    Some(format!("Пасс РР4 · {label} · {status}"))
}
