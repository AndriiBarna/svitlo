//! Фоновий цикл: періодично завантажує графік, оновлює іконку в треї,
//! надсилає сповіщення «за N хвилин» і «графік змінився».

use crate::i18n::{f, t, Lang};
use crate::settings::{Mode, Region};
use crate::state::{lock, AppState};
use crate::{tray, view};
use chrono::{Duration as CDuration, NaiveDate, Utc};
use outage_core::notify::{self, ChangeKind, ScheduleChange};
use outage_core::{fmt_hm, fmt_intervals_or, is_group, now_kyiv};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

/// Як часто перераховуємо стан (дешево: без мережі).
const TICK: Duration = Duration::from_secs(5);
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
    let (client, toe, dtek, ztoe, zoe, coe, moe, roe, hoe) = (
        state.client.clone(),
        state.toe.clone(),
        state.dtek.clone(),
        state.ztoe.clone(),
        state.zoe.clone(),
        state.coe.clone(),
        state.moe.clone(),
        state.roe.clone(),
        state.hoe.clone(),
    );
    let s = lock(&state.settings).clone();
    let res = match s.region {
        Region::Lviv => client.schedules().await,
        Region::Ternopil => match (s.mode, s.city_id, s.street_id) {
            (Mode::Address, Some(city), Some(street)) if !s.building.is_empty() && is_group(&s.group) => {
                toe.schedules(city, street, &s.building, &s.group).await
            }
            _ => Err(outage_core::Error::Config(t(s.lang, "e.toe_addr"))),
        },
        Region::Odesa | Region::Dnipro | Region::KyivOblast | Region::Kyiv => match s.region.dtek_url() {
            Some(url) => dtek.schedules(url).await,
            None => Err(outage_core::Error::Empty),
        },
        Region::Zhytomyr => match s.region.ztoe_url() {
            Some(url) => ztoe.schedules(url).await,
            None => Err(outage_core::Error::Empty),
        },
        Region::Zaporizhzhia => match s.region.zoe_url() {
            Some(url) => zoe.schedules(url).await,
            None => Err(outage_core::Error::Empty),
        },
        Region::Cherkasy => match s.region.coe_url() {
            Some(url) => coe.schedules(url).await,
            None => Err(outage_core::Error::Empty),
        },
        Region::Mykolaiv => match s.region.moe_url() {
            Some(url) => moe.schedules(url).await,
            None => Err(outage_core::Error::Empty),
        },
        Region::Rivne => match s.region.roe_url() {
            Some(url) => roe.schedules(url).await,
            None => Err(outage_core::Error::Empty),
        },
        Region::Khmelnytskyi => match s.region.hoe_url() {
            Some(url) => hoe.schedules(url).await,
            None => Err(outage_core::Error::Empty),
        },
    };
    let now_utc = Utc::now();
    match res {
        Ok(fresh) => {
            let today = now_kyiv().date();
            let old = lock(&state.schedules).clone();
            let merged = notify::merge_cache(&old, &fresh, today);
            let (group, notify_changes, lang) = {
                let s = lock(&state.settings);
                (s.group.clone(), s.notify_changes, s.lang)
            };
            // Перший запуск (кеш порожній) — не сповіщаємо, лише запам'ятовуємо.
            if !old.is_empty() && notify_changes && !group.is_empty() {
                for ch in notify::diff_schedules(&old, &merged, &group, today) {
                    send_change(app, lang, &ch, today);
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
    let settings = lock(&state.settings).clone();
    let lang = settings.lang;

    // іконка + підказка — лише коли щось змінилось
    let tip = if v.configured { format!("{} — {}", v.headline, v.detail) } else { t(lang, "tip.setup") };
    let tip: String = tip.chars().take(120).collect();
    {
        let mut last = lock(&state.last_tray);
        let cur = (v.state.to_string(), tip.clone());
        if last.as_ref() != Some(&cur) {
            tray::update(app, v.state, &tip);
            *last = Some(cur);
        }
    }

    if settings.configured && v.state != "unknown" {
        let days = lock(&state.schedules).clone();
        let st = view::status_for(state, &settings, &days, now);
        let sound = if settings.sound.is_empty() { None } else { Some(settings.sound.as_str()) };
        let hm = |t: chrono::NaiveDateTime| fmt_hm(chrono::Timelike::hour(&t) as u16 * 60 + chrono::Timelike::minute(&t) as u16);

        // сповіщення «за N хвилин»
        let due = {
            let mut n = lock(&state.notified);
            notify::due_notification(now, st.next_outage.map(|o| o.start), &settings.leads, &mut n)
        };
        if let (Some(d), Some(o)) = (due, st.next_outage) {
            let body = f(
                lang,
                "n.lead.body",
                &[&view::fmt_dur(lang, d.minutes_left * 60), &hm(o.start), &hm(o.end)],
            );
            send(app, &t(lang, "n.lead.title"), &body, sound);
        }

        // сповіщення про початок / кінець відключення (лише при зміні стану, не при запуску)
        let prev = lock(&state.last_power).replace(v.state.to_string());
        if settings.notify_state {
            match (prev.as_deref(), v.state) {
                (Some("on"), "off") => {
                    let body = match st.current_outage {
                        Some(o) if !st.end_uncertain => f(
                            lang,
                            "n.start.body",
                            &[&view::when_label(lang, o.end, now), &view::fmt_dur(lang, (o.end - now).num_seconds())],
                        ),
                        _ => t(lang, "n.start.body_uncertain"),
                    };
                    send(app, &t(lang, "n.start.title"), &body, sound);
                }
                (Some("off"), "on") => {
                    let body = match st.next_outage {
                        Some(o) => f(lang, "n.end.next", &[&view::when_label(lang, o.start, now)]),
                        None => t(lang, "n.end.none"),
                    };
                    send(app, &t(lang, "n.end.title"), &body, None);
                }
                _ => {}
            }
        }
    }

    let _ = app.emit("status", &v);
}

fn send_change(app: &AppHandle, lang: Lang, ch: &ScheduleChange, today: NaiveDate) {
    let day = if ch.date == today {
        t(lang, "day.today.lc")
    } else if ch.date == today + CDuration::days(1) {
        t(lang, "day.tomorrow.lc")
    } else {
        ch.date.format("%d.%m").to_string()
    };
    let none = t(lang, "no_outages");
    let (title, body) = match &ch.kind {
        ChangeKind::Added => (f(lang, "n.added", &[&day]), fmt_intervals_or(&ch.new, &none)),
        ChangeKind::Modified { old } => (
            f(lang, "n.changed", &[&day]),
            f(lang, "n.was_now", &[&fmt_intervals_or(old, &none), &fmt_intervals_or(&ch.new, &none)]),
        ),
    };
    send(app, &title, &body, None);
}

/// Показує системне сповіщення. `sound` — ім'я звуку Windows (None — без звуку).
pub fn send(app: &AppHandle, title: &str, body: &str, sound: Option<&str>) {
    let mut b = app.notification().builder().title(title).body(body);
    if let Some(snd) = sound {
        b = b.sound(snd);
    }
    if let Err(e) = b.show() {
        eprintln!("[engine] сповіщення не показано: {e}");
    }
}
