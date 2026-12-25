//! Пересчитываем совпадения только по первичным отметкам. Копия улова
//! в другом задании не подтверждает новую поимку и не может стать источником.
use super::*;

impl Book {
    pub(super) fn label(&self, q: &Quest) -> String {
        let branch = if self.key == "extra" {
            "Экстра"
        } else {
            "Обычные"
        };
        format!("{branch} №{}", q.number)
    }

    pub(super) fn automatic<'a>(&self, user: &'a Value, q: &Quest) -> &'a Value {
        &user[FIELD]["auto"][&self.key][q.number.to_string()]
    }
}

// В progress и списках выполненных оставляем итог в формате 1.9.6.
// В auto записываем только то, что можно убрать при следующем пересчёте.
pub(super) fn strip(user: &mut Value) {
    let Some(auto) = user
        .get_mut(FIELD)
        .and_then(Value::as_object_mut)
        .and_then(|v| v.remove("auto"))
    else {
        return;
    };
    for book in BOOKS.iter() {
        for q in &book.quests {
            let id = q.number.to_string();
            let old = &auto[&book.key][&id];
            if old["done"].is_string() && book.done(user, q) {
                book.mark(user, q, false);
            }
            if old["species"].is_object() && book.entry(user, q).is_array() {
                let entry = &mut user[FIELD]["progress"][&book.key][&id];
                if let Some(items) = entry.as_array_mut() {
                    items.retain(|name| !old["species"][s(name)].is_string());
                }
            }
        }
    }
}

struct Catch<'a> {
    quest: &'a Quest,
    source: String,
    key: String,
    pass: Value,
}

impl Catch<'_> {
    fn qualifies(&self, target: &Quest) -> bool {
        let from = self.quest;
        // В карточке пасса есть вес конкретного экземпляра и оснастка.
        // Глухая оснастка подтверждает поплавочную ловлю, но не конкретное удилище.
        if let Some(g) = self.pass["grams"].as_u64() {
            let water = s(&self.pass["water"]);
            let float = matches!(
                s(&self.pass["rig"]),
                "Глухая" | "Матчевая" | "Болонская" | "Скользящий поплавок"
            );
            if !std::ptr::eq(from, target)
                && !water.is_empty()
                && target.allows(water)
                && target.species_goal > 0
                && target.choices.contains_key(&self.key)
                && g >= target.min_grams as u64
                && (!target.small || g <= 100)
                && (target.any_gear || target.method == "float" && float && target.bait.is_empty())
            {
                return true;
            }
        }
        // Порог на одну рыбу может гарантировать всю сумму, но не даёт
        // точного веса для частичного пополнения счётчика.
        if std::ptr::eq(from, target)
            || !target.any_gear
            || from.min_grams < target.min_grams.max(target.grams_goal)
            || (target.small && !from.small)
        {
            return false;
        }
        if target.species_goal > 0 {
            if !target.choices.contains_key(&self.key) {
                return false;
            }
        } else if !target.fish.iter().any(|name| fish_key(name) == self.key) {
            return false;
        }
        if target.waters.is_empty() {
            return true;
        }
        // Если задание охватывает несколько водоёмов, учитываем все места,
        // где возможен этот вид. В справочнике есть не все водоёмы игры.
        // Без ограничений у источника место поимки остаётся неизвестным.
        let mut possible = false;
        for w in &from.waters {
            if from.waters.len() > 1
                && let Some(names) = progress::WATERS.get(w)
                && !names.iter().any(|name| fish_key(name) == self.key)
            {
                continue;
            }
            if !target.allows(w) {
                return false;
            }
            possible = true;
        }
        possible
    }
}

fn catches(user: &Value) -> Vec<Catch<'static>> {
    let mut out = Vec::new();
    for book in BOOKS.iter() {
        for q in &book.quests {
            let mut add = |key, pass| {
                out.push(Catch {
                    quest: q,
                    source: book.label(q),
                    key,
                    pass,
                })
            };
            if q.species_goal > 0 {
                for name in arr(book.entry(user, q)) {
                    let key = fish_key(s(name));
                    if q.choices.contains_key(&key) {
                        add(
                            key,
                            user[FIELD]["passFish"][&book.key][q.number.to_string()][s(name)]
                                .clone(),
                        );
                    }
                }
            } else if q.grams_goal == 0 && q.fish.len() == 1 && book.done(user, q) {
                // У задания «А или Б» галочка не говорит, что именно поймано.
                add(fish_key(&q.fish[0]), Value::Null);
            }
        }
    }
    out
}

pub(super) fn apply(user: &mut Value) {
    let catches = catches(user);
    for book in BOOKS.iter() {
        for q in &book.quests {
            if (!q.any_gear && q.method != "float") || book.filled(user, q) {
                continue;
            }
            let id = q.number.to_string();
            let mut items = arr(book.entry(user, q)).to_vec();
            // Перенос из соседней карточки может уточнить неизвестное
            // название, но не добавить ещё один шаг к счётчику РР4.
            let limit = user[FIELD]["passCount"][&book.key][&id]
                .as_u64()
                .filter(|&n| n > 0 && n < q.species_goal as u64);
            for catch in catches.iter().filter(|c| c.qualifies(q)) {
                if q.species_goal > 0 {
                    if limit.is_some_and(|n| items.len() as u64 >= n) {
                        break;
                    }
                    if items.iter().any(|name| fish_key(s(name)) == catch.key) {
                        continue;
                    }
                    let name = &q.choices[&catch.key];
                    items.push(json!(name));
                    user[FIELD]["auto"][&book.key][&id]["species"][name] = json!(catch.source);
                    if items.len() < q.species_goal {
                        continue;
                    }
                }
                if !book.done(user, q) {
                    book.mark(user, q, true);
                    user[FIELD]["auto"][&book.key][&id]["done"] = json!(catch.source);
                }
                break;
            }
            if items.len() > arr(book.entry(user, q)).len() {
                user[FIELD]["progress"][&book.key][&id] = Value::Array(items);
            }
        }
    }
}

pub(super) fn mark(v: &mut View, book: &Book, q: &Quest, done: bool) {
    edit(v, |user| book.mark(user, q, done));
}

pub(super) fn edit(v: &mut View, change: impl FnOnce(&mut Value)) {
    let before = v.user[FIELD]["auto"].clone();
    strip(v.user);
    change(v.user);
    apply(v.user);
    v.dirty = true;
    let mut added = Vec::new();
    for book in BOOKS.iter() {
        for q in &book.quests {
            let auto = book.automatic(v.user, q);
            let old = &before[&book.key][q.number.to_string()];
            if auto["done"].is_string() && !old["done"].is_string()
                || auto["species"]
                    .as_object()
                    .is_some_and(|map| map.keys().any(|name| old["species"][name].is_null()))
            {
                added.push(book.label(q));
            }
        }
    }
    if !added.is_empty() {
        v.action = Action::Toast(format!("Также зачтено в {}", added.join(", ")));
    }
}
