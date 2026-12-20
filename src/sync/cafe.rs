use super::{SyncData, limited, now_ms, read_json, server_ms};
use anyhow::{Result, ensure};
use reqwest::{
    StatusCode,
    header::{ETAG, HeaderValue, IF_NONE_MATCH},
};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_secs(15);
const HOUR_MS: i64 = 3_600_000;

#[derive(Default, Clone, Copy)]
pub(super) struct Schedule {
    deadline: Option<Instant>,
    offset_ms: i64,
    error: Option<&'static str>,
}

impl Schedule {
    fn response(&self, mut shared: Value, remote: bool, now: i64, tick: Instant) -> Value {
        let at = shared["at"].as_i64().unwrap_or_default();
        let started = shared["startedAt"].as_i64().filter(|t| *t > 0 && *t <= at);
        // Если запуск задержался, показываем ожидание этой публикации.
        // До первой загрузки ориентируемся на начало следующего часа UTC.
        let anchor = started.unwrap_or(at);
        let scheduled = if anchor > 0 {
            anchor + HOUR_MS - self.offset_ms
        } else {
            now + HOUR_MS - (now + self.offset_ms).rem_euclid(HOUR_MS)
        };
        let remaining = self
            .deadline
            .map(|d| d.saturating_duration_since(tick))
            .unwrap_or_default();
        let mut poll = (remaining.as_secs_f64().ceil() as i64).max(1);
        if scheduled > now {
            poll = poll.min((scheduled - now + 999) / 1000);
        }
        json!({
            "groups": shared["groups"].take(),
            "sharedAt": at,
            "startedAt": started,
            "nextEstimate": started.is_none(),
            "refreshAt": remote.then_some(scheduled),
            "refreshIn": if remote { poll } else { HOUR_MS / 1000 },
            "syncError": self.error,
        })
    }
}

fn valid_order(order: &Value) -> bool {
    order["expires"].is_i64()
        && ["fish", "details", "price"]
            .iter()
            .all(|key| order[*key].is_string())
}

fn valid(snapshot: &Value) -> bool {
    let Some(groups) = snapshot["groups"].as_array() else {
        return false;
    };
    // Метки передаются в Date браузера в миллисекундах.
    let at = snapshot["at"].as_i64().unwrap_or_default();
    (1..=8_640_000_000_000_000 - HOUR_MS).contains(&at)
        && !groups.is_empty()
        && groups.iter().all(|group| {
            group["name"].is_string()
                && group["at"] == at
                && group["orders"]
                    .as_array()
                    .is_some_and(|orders| orders.iter().all(valid_order))
        })
}

fn snapshot(path: &Path) -> Value {
    read_json(path)
        .filter(valid)
        .unwrap_or_else(|| json!({"at": 0, "groups": []}))
}

impl SyncData {
    pub fn cafe(&self) -> Value {
        let shared = snapshot(&self.data.join("cafe-shared.json"));
        let schedule = *self.schedule.lock().unwrap();
        schedule.response(shared, self.remote(), now_ms(), Instant::now())
    }

    pub(super) fn start_cafe(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        thread::spawn(move || {
            let mut etag = None;
            while let Some(sync) = weak.upgrade() {
                let deadline = Instant::now() + POLL;
                let result = sync.poll_cafe(etag.as_ref());
                {
                    let mut schedule = sync.schedule.lock().unwrap();
                    schedule.deadline = Some(deadline);
                    match result {
                        Ok((offset, next_etag)) => {
                            etag = next_etag;
                            if offset.abs_diff(schedule.offset_ms) >= 1000 {
                                schedule.offset_ms = offset;
                            }
                            schedule.error = None;
                        }
                        Err(_) => schedule.error = Some("Не удалось обновить заказы кафе."),
                    }
                }
                drop(sync);
                thread::sleep(deadline.saturating_duration_since(Instant::now()));
            }
        });
    }

    pub(super) fn poll_cafe(
        &self,
        etag: Option<&HeaderValue>,
    ) -> Result<(i64, Option<HeaderValue>)> {
        let path = self.data.join("cafe-shared.json");
        let etag = etag.filter(|_| path.exists());
        let start = now_ms();
        let slot = start / POLL.as_millis() as i64;
        let mut request = self.request(&format!("cafe.json?check={slot}"), 10)?;
        if let Some(tag) = etag {
            request = request.header(IF_NONE_MATCH, tag);
        }
        let response = request.send()?;
        let date = server_ms(&response);
        // Date округлён вниз до целой секунды. Сравниваем середину секунды
        // с серединой интервала между отправкой запроса и чтением ответа.
        let offset = || date.map_or(0, |time| time + 500 - (start + now_ms()) / 2);
        if response.status() == StatusCode::NOT_MODIFIED && etag.is_some() {
            return Ok((offset(), etag.cloned()));
        }
        ensure!(response.status() == StatusCode::OK, "Нет данных кафе");
        let next = response.headers().get(ETAG).cloned();
        let bytes = limited(response, 4 * 1024 * 1024)?;
        let measured = offset();
        let new: Value = serde_json::from_slice(&bytes)?;
        ensure!(valid(&new), "Неверные данные кафе");
        let _lock = self.file_lock("cafe-shared.lock")?;
        let cached = snapshot(&path);
        let at = new["at"].as_i64().unwrap();
        let cached_at = cached["at"].as_i64().unwrap();
        if at > cached_at {
            crate::atomic_write(&path, &bytes)?;
        }
        Ok((measured, if at >= cached_at { next } else { None }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_follows_collection_start_even_when_overdue() {
        let tick = Instant::now();
        let now = 1_797_641_100_000_i64;
        let mut state = Schedule {
            deadline: Some(tick + Duration::from_secs(10)),
            offset_ms: 2_000,
            error: Some("offline"),
        };
        let shared = json!({"at": now + 49_000, "startedAt": now, "groups": []});
        let late = state.response(shared.clone(), true, now + 3_700_000, tick);
        assert_eq!(late["refreshAt"], now + HOUR_MS - 2_000);
        assert_eq!(late["refreshIn"], 10);
        assert_eq!(late["nextEstimate"], false);
        assert_eq!(late["syncError"], "offline");
        state.error = None;
        let near = state.response(shared, true, now + HOUR_MS - 3_500, tick);
        assert_eq!(near["refreshIn"], 2);
        assert!(near["syncError"].is_null());
        let old = json!({"at": now, "startedAt": now + 1, "groups": []});
        let estimate = state.response(old, true, now, tick);
        assert!(estimate["startedAt"].is_null());
        assert_eq!(estimate["nextEstimate"], true);
        assert_eq!(estimate["refreshAt"], now + HOUR_MS - 2_000);
    }

    #[test]
    fn initial_schedule_uses_top_of_hour_utc() {
        let state = Schedule {
            offset_ms: 2_000,
            ..Default::default()
        };
        let boundary = HOUR_MS - state.offset_ms;
        for (now, expected) in [
            (37 * 60_000, boundary),
            (boundary - 1, boundary),
            (boundary, boundary + HOUR_MS),
        ] {
            let slot = state.response(json!({"at": 0, "groups": []}), true, now, Instant::now());
            assert_eq!(slot["refreshAt"], expected);
            assert_eq!(slot["refreshIn"], 1);
            assert_eq!(slot["nextEstimate"], true);
        }
    }
}
