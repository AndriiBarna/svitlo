//! Фоновий цикл: періодично завантажує графік, оновлює іконку в треї,
//! надсилає сповіщення «за N хвилин» і «графік змінився».

use crate::state::{lock, AppState};
use crate::{tray, view};
use chrono::{Duration as CDuration, NaiveDate, Utc};
use outage_core::notify::{self, ChangeKind, ScheduleChange};
use outage_core::{compute_status, fmt_hm, fmt_intervals, now_kyiv};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

/// Як часто перераховуємо стан (дешево: без мережі).
const TICK: Duration = Duration::from_secs(20);
const RETRY_AFTER_ERROR_MIN: i64 = 5;
const RETRY_WITHOUT_TODAY_MIN: i64 = 2;

/// Супервізор: якщо внутрішній цикл раптом упаде (паніка), перезапускаємо його.
pub async fn run(app: AppHandle, state: Arc<AppState>) {
    loop {
        let (a, s) = (app.clone(), state.clone());
        let r = tauri::async_runtime::spawn(async move { run_inner(a, s).await }).await;
        eprintln!("[engine] цикл зупинився: {r:?}; перезапуск за 5 с");
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn run_inner(app: AppHandle, state: Arc<AppState>) {
    loop {
        if fetch_due(&state) {
            fetch_now(&app, &state).await;
        }
        tick(&app, &state);
        tokio::select! {
            _ = tokio::time::sleep(TICK) => {}
            _ = state.wake.notified() => {}
        }
    }
}

fn fetch_due(state: &AppState) -> bool {
    let interval = {
        let s = lock(&state.settings);
        if !s.configured {
            return false;
        }
        CDuration::minutes(s.check_interval_min as i64)
    };
    if state.force_fetch.swap(false, Ordering::SeqCst) {
        return true;
    }
    // Порівнюємо за «настінним» часом, а не Instant: після сну комп'ютера перевірка настане одразу.
    let now = Utc::now();
    let f = lock(&state.fetch).clone();
    let Some(attempt) = f.last_attempt else { return true };
    if f.error.is_some() && now - attempt >= CDuration::minutes(RETRY_AFTER_ERROR_MIN) {
        return true;
    }
    let today = now_kyiv().date();
    let have_today = lock(&state.schedules).iter().any(|d| d.date == today);
    if !have_today && now - attempt >= CDuration::minutes(RETRY_WITHOUT_TODAY_MIN) {
        return true;
    }
    match f.last_ok {
        Some(ok) => now - ok >= interval,
        None => true,
    }
}

async fn fetch_now(app: &AppHandle, state: &Arc<AppState>) {
    let client = state.client.clone();
    let res = client.schedules().await;
    let now_utc = Utc::now();
    match res {
        Ok(fresh) => {
            let today = now_kyiv().date();
            let old = lock(&state.schedules).clone();
            let merged = notify::merge_cache(&old, &fresh, today);
            let (group, notify_changes) = {
                let s = lock(&state.settings);
                (s.group.clone(), s.notify_changes)
            };
            // Перший запуск (кеш порожній) — не сповіщаємо, лише запам'ятовуємо.
            if !old.is_empty() && notify_changes && !group.is_empty() {
                for ch in notify::diff_schedules(&old, &merged, &group, today) {
                    send_change(app, &ch, today);
                }
            }
            *lock(&state.schedules) = merged;
            state.save_schedules();
            let mut f = lock(&state.fetch);
            f.last_attempt = Some(now_utc);
            f.last_ok = Some(now_utc);
            f.last_ok_kyiv = Some(now_kyiv());
            f.error = None;
        }
        Err(e) => {
            eprintln!("[engine] не вдалося завантажити графік: {e}");
            let mut f = lock(&state.fetch);
            f.last_attempt = Some(now_utc);
            f.error = Some(e.to_string());
        }
    }
}

fn tick(app: &AppHandle, state: &Arc<AppState>) {
    let now = now_kyiv();
    let v = view::build_at(state, now);

    // іконка + підказка — лише коли щось змінилось
    let tip = if v.configured {
        format!("{} — {}", v.headline, v.detail)
    } else {
        "Світло — налаштуйте адресу".to_string()
    };
    let tip: String = tip.chars().take(120).collect();
    {
        let mut last = lock(&state.last_tray);
        let cur = (v.state.to_string(), tip.clone());
        if last.as_ref() != Some(&cur) {
            tray::update(app, v.state, &tip);
            *last = Some(cur);
        }
    }

    // сповіщення «за N хвилин»
    let (configured, group, leads) = {
        let s = lock(&state.settings);
        (s.configured, s.group.clone(), s.leads.clone())
    };
    if configured && v.state != "unknown" {
        let days = lock(&state.schedules).clone();
        let st = compute_status(&days, &group, now);
        let due = {
            let mut n = lock(&state.notified);
            notify::due_notification(now, st.next_outage.map(|o| o.start), &leads, &mut n)
        };
        if let (Some(d), Some(o)) = (due, st.next_outage) {
            let hm = |t: chrono::NaiveDateTime| fmt_hm(chrono::Timelike::hour(&t) as u16 * 60 + chrono::Timelike::minute(&t) as u16);
            let body = format!(
                "Через {} ({}). Світло має повернутися {}.",
                view::fmt_dur(d.minutes_left * 60),
                hm(o.start),
                hm(o.end)
            );
            send(app, "Скоро відключення світла", &body);
        }
    }

    let _ = app.emit("status", &v);
}

fn send_change(app: &AppHandle, ch: &ScheduleChange, today: NaiveDate) {
    let day = if ch.date == today {
        "сьогодні".to_string()
    } else if ch.date == today + CDuration::days(1) {
        "завтра".to_string()
    } else {
        ch.date.format("%d.%m").to_string()
    };
    let (title, body) = match &ch.kind {
        ChangeKind::Added => (format!("Опубліковано графік на {day}"), fmt_intervals(&ch.new)),
        ChangeKind::Modified { old } => (
            format!("Графік на {day} змінено"),
            format!("Було: {}\nСтало: {}", fmt_intervals(old), fmt_intervals(&ch.new)),
        ),
    };
    send(app, &title, &body);
}

pub fn send(app: &AppHandle, title: &str, body: &str) {
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        eprintln!("[engine] сповіщення не показано: {e}");
    }
}
