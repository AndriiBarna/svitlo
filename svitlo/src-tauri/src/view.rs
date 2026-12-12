//! Модель для інтерфейсу: усі українські тексти формуються тут, в одному місці.

use crate::state::{lock, AppState};
use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};
use outage_core::{compute_status, fmt_hm, fmt_intervals, now_kyiv, DaySchedule, PowerState};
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

pub fn fmt_dur(total_secs: i64) -> String {
    let mins = ((total_secs.max(0) + 59) / 60).max(1);
    match (mins / 60, mins % 60) {
        (0, m) => format!("{m} хв"),
        (h, 0) => format!("{h} год"),
        (h, m) => format!("{h} год {m} хв"),
    }
}

fn when_label(t: NaiveDateTime, now: NaiveDateTime) -> String {
    let hm = format!("{:02}:{:02}", t.hour(), t.minute());
    if t.date() == now.date() {
        format!("о {hm}")
    } else if t.date() == now.date() + Duration::days(1) {
        format!("завтра о {hm}")
    } else {
        format!("{} о {hm}", t.format("%d.%m"))
    }
}

pub fn day_label(date: NaiveDate, today: NaiveDate) -> &'static str {
    if date == today {
        "Сьогодні"
    } else if date == today + Duration::days(1) {
        "Завтра"
    } else {
        "Графік"
    }
}

fn day_view(d: &DaySchedule, group: &str, today: NaiveDate) -> Option<DayView> {
    let ivs = d.groups.get(group)?;
    Some(DayView {
        title: format!("{}, {}", day_label(d.date, today), d.date.format("%d.%m")),
        intervals: ivs
            .iter()
            .map(|i| IntervalView {
                start: i.start,
                end: i.end,
                label: format!("{}–{}", fmt_hm(i.start), fmt_hm(i.end)),
            })
            .collect(),
        summary: fmt_intervals(ivs),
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

    let mut v = StatusView {
        configured: settings.configured,
        state: "unknown",
        headline: "Налаштуйте адресу".into(),
        detail: "Відкрийте налаштування, щоб обрати адресу або чергу".into(),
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

    v.today = days.iter().find(|d| d.date == today).and_then(|d| day_view(d, &settings.group, today));
    v.tomorrow = days
        .iter()
        .find(|d| d.date == today + Duration::days(1))
        .and_then(|d| day_view(d, &settings.group, today));
    v.schedule_updated = days
        .iter()
        .filter(|d| d.date >= today)
        .filter_map(|d| d.updated_at)
        .max()
        .map(|t| t.format("%H:%M %d.%m").to_string());

    let st = compute_status(&days, &settings.group, now);
    match st.state {
        PowerState::Off => {
            v.state = "off";
            v.headline = "Світла немає".into();
            let o = st.current_outage.expect("Off має поточне відключення");
            v.detail = if st.end_uncertain {
                format!("До {} — далі графіка ще немає", fmt_hm_dt(o.end))
            } else {
                format!(
                    "Світло має з'явитися {} · через {}",
                    when_label(o.end, now),
                    fmt_dur((o.end - now).num_seconds())
                )
            };
        }
        PowerState::On => {
            v.state = "on";
            v.headline = "Світло є".into();
            v.detail = match st.next_outage {
                Some(o) => format!(
                    "Відключення {} · через {}",
                    when_label(o.start, now),
                    fmt_dur((o.start - now).num_seconds())
                ),
                None => "За відомим графіком відключень більше немає".into(),
            };
        }
        PowerState::Unknown => {
            v.detail = match &fetch.error {
                Some(e) => format!("Графік не завантажено: {e}"),
                None if days.is_empty() => "Завантажую графік…".into(),
                None => format!("У графіку немає даних для групи {} на сьогодні", settings.group),
            };
            v.headline = "Немає даних".into();
        }
    }
    v
}

fn fmt_hm_dt(t: NaiveDateTime) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(fmt_dur(30), "1 хв");
        assert_eq!(fmt_dur(300), "5 хв");
        assert_eq!(fmt_dur(3600), "1 год");
        assert_eq!(fmt_dur(4320), "1 год 12 хв");
        assert_eq!(fmt_dur(-5), "1 хв");
    }
}
