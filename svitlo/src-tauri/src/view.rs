//! Модель для інтерфейсу: усі українські тексти формуються тут, в одному місці.

use crate::i18n::{f, t, Lang};
use crate::state::{lock, AppState};
use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};
use outage_core::notify::mark_elapsed_leads;
use outage_core::{
    compute_status, fmt_hm, fmt_intervals_or, now_kyiv, status_from_outages, DaySchedule, Outage, PowerState, Status,
    TEST_GROUP,
};
use crate::settings::Settings;
use serde::Serialize;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IntervalView {
    pub start: u16,
    pub end: u16,
    pub label: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DayView {
    pub title: String,
    pub intervals: Vec<IntervalView>,
    pub summary: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StatusView {
    pub configured: bool,
    /// "on" | "off" | "unknown"
    pub state: &'static str,
    pub headline: String,
    pub detail: String,
    pub group: String,
    pub address: String,
    pub now_min: u32,
    pub today: Option<DayView>,
    pub tomorrow: Option<DayView>,
    pub schedule_updated: Option<String>,
    pub last_checked: Option<String>,
    pub error: Option<String>,
}

pub fn fmt_dur(lang: Lang, total_secs: i64) -> String {
    let mins = ((total_secs.max(0) + 59) / 60).max(1);
    match (mins / 60, mins % 60) {
        (0, m) => f(lang, "dur.min", &[&m.to_string()]),
        (h, 0) => f(lang, "dur.h", &[&h.to_string()]),
        (h, m) => f(lang, "dur.hmin", &[&h.to_string(), &m.to_string()]),
    }
}

pub fn when_label(lang: Lang, at: NaiveDateTime, now: NaiveDateTime) -> String {
    let hm = format!("{:02}:{:02}", at.hour(), at.minute());
    if at.date() == now.date() {
        f(lang, "when.today", &[&hm])
    } else if at.date() == now.date() + Duration::days(1) {
        f(lang, "when.tomorrow", &[&hm])
    } else {
        f(lang, "when.date", &[&at.format("%d.%m").to_string(), &hm])
    }
}

pub fn day_label(lang: Lang, date: NaiveDate, today: NaiveDate) -> String {
    t(
        lang,
        if date == today {
            "day.today"
        } else if date == today + Duration::days(1) {
            "day.tomorrow"
        } else {
            "day.other"
        },
    )
}

fn day_view(lang: Lang, d: &DaySchedule, group: &str, today: NaiveDate) -> Option<DayView> {
    let ivs = d.groups.get(group)?;
    Some(DayView {
        title: format!("{}, {}", day_label(lang, d.date, today), d.date.format("%d.%m")),
        intervals: ivs
            .iter()
            .map(|i| IntervalView {
                start: i.start,
                end: i.end,
                label: format!("{}–{}", fmt_hm(i.start), fmt_hm(i.end)),
            })
            .collect(),
        summary: fmt_intervals_or(ivs, &t(lang, "no_outages")),
    })
}

pub fn build(state: &AppState) -> StatusView {
    build_at(state, now_kyiv())
}

pub fn build_at(state: &AppState, now: NaiveDateTime) -> StatusView {
    let settings = lock(&state.settings).clone();
    let days = lock(&state.schedules).clone();
    let fetch = lock(&state.fetch).clone();
    let today = now.date();
    let lang = settings.lang;

    let mut v = StatusView {
        configured: settings.configured,
        state: "unknown",
        headline: t(lang, "setup.headline"),
        detail: t(lang, "setup.detail"),
        group: settings.group.clone(),
        address: settings.address_label(),
        now_min: now.hour() * 60 + now.minute(),
        today: None,
        tomorrow: None,
        schedule_updated: None,
        last_checked: fetch.last_ok_kyiv.map(|t| t.format("%H:%M %d.%m").to_string()),
        error: fetch.error.clone(),
    };
    if !settings.configured {
        return v;
    }

    v.today = if settings.group == TEST_GROUP {
        test_day_view(state, lang)
    } else {
        days.iter().find(|d| d.date == today).and_then(|d| day_view(lang, d, &settings.group, today))
    };
    v.tomorrow = days
        .iter()
        .find(|d| d.date == today + Duration::days(1))
        .and_then(|d| day_view(lang, d, &settings.group, today));
    v.schedule_updated = days
        .iter()
        .filter(|d| d.date >= today)
        .filter_map(|d| d.updated_at)
        .max()
        .map(|t| t.format("%H:%M %d.%m").to_string());

    let st = status_for(state, &settings, &days, now);
    match st.state {
        PowerState::Off => {
            v.state = "off";
            v.headline = t(lang, "off.headline");
            let o = st.current_outage.expect("Off має поточне відключення");
            v.detail = if st.end_uncertain {
                f(lang, "off.uncertain", &[&fmt_hm_dt(o.end)])
            } else {
                f(
                    lang,
                    "off.detail",
                    &[&when_label(lang, o.end, now), &fmt_dur(lang, (o.end - now).num_seconds())],
                )
            };
        }
        PowerState::On => {
            v.state = "on";
            v.headline = t(lang, "on.headline");
            v.detail = match st.next_outage {
                Some(o) => f(
                    lang,
                    "on.next",
                    &[&when_label(lang, o.start, now), &fmt_dur(lang, (o.start - now).num_seconds())],
                ),
                None => t(lang, "on.none"),
            };
        }
        PowerState::Unknown => {
            v.detail = match &fetch.error {
                Some(e) => f(lang, "unk.error", &[e]),
                None if days.is_empty() => t(lang, "unk.loading"),
                None => f(lang, "unk.nodata", &[&settings.group]),
            };
            v.headline = t(lang, "unk.headline");
        }
    }
    v
}

/// Статус для обраної групи; для тестової — зі штучним відключенням (+90 с … +210 с від вибору).
pub fn status_for(state: &AppState, settings: &Settings, days: &[DaySchedule], now: NaiveDateTime) -> Status {
    if settings.group == TEST_GROUP {
        let o = ensure_test_run(state, settings, now);
        return status_from_outages(&[o], now, None);
    }
    compute_status(days, &settings.group, now)
}

fn ensure_test_run(state: &AppState, settings: &Settings, now: NaiveDateTime) -> Outage {
    let mut run = lock(&state.test_run);
    if let Some(o) = *run {
        return o;
    }
    let o = Outage { start: now + Duration::seconds(90), end: now + Duration::seconds(210) };
    // пороги, що «вже настали» (30/15/5 хв), вважаємо відправленими — лишається лише 1-хвилинний
    mark_elapsed_leads(o.start, &settings.leads, now, &mut lock(&state.notified));
    *run = Some(o);
    o
}

fn test_day_view(state: &AppState, lang: Lang) -> Option<DayView> {
    let o = (*lock(&state.test_run))?;
    let hms = |t: NaiveDateTime| format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second());
    let mins = |t: NaiveDateTime| (t.hour() * 60 + t.minute()) as u16;
    let (start, end) = (mins(o.start), mins(o.end));
    let label = format!("{}–{}", hms(o.start), hms(o.end));
    Some(DayView {
        title: t(lang, "test.title"),
        intervals: vec![IntervalView { start, end: if end > start { end } else { 1440 }, label: label.clone() }],
        summary: label,
    })
}

fn fmt_hm_dt(t: NaiveDateTime) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        let u = Lang::Uk;
        assert_eq!(fmt_dur(u, 30), "1 хв");
        assert_eq!(fmt_dur(u, 300), "5 хв");
        assert_eq!(fmt_dur(u, 3600), "1 год");
        assert_eq!(fmt_dur(u, 4320), "1 год 12 хв");
        assert_eq!(fmt_dur(u, -5), "1 хв");
        assert_eq!(fmt_dur(Lang::En, 4320), "1 h 12 min");
    }
}
