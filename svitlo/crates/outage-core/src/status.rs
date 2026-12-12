use crate::model::DaySchedule;
use chrono::{Duration, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// Абсолютний проміжок відключення (київський час). Сусідні доби злиті,
/// тож 22:00–24:00 + 00:00–02:00 дають один проміжок 22:00–02:00.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outage {
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerState {
    On,
    Off,
    /// Немає даних на сьогодні для цієї групи.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub state: PowerState,
    pub current_outage: Option<Outage>,
    pub next_outage: Option<Outage>,
    /// Кінець поточного відключення збігається з межею відомих даних
    /// (далі графіка ще немає, тож світло може не з'явитися).
    pub end_uncertain: bool,
}

pub fn outages_for_group(days: &[DaySchedule], group: &str) -> Vec<Outage> {
    let mut sorted: Vec<&DaySchedule> =
        days.iter().filter(|d| d.groups.contains_key(group)).collect();
    sorted.sort_by_key(|d| d.date);

    let mut out: Vec<Outage> = Vec::new();
    for d in sorted {
        let base = d.date.and_hms_opt(0, 0, 0).expect("valid midnight");
        for iv in &d.groups[group] {
            let s = base + Duration::minutes(iv.start as i64);
            let e = base + Duration::minutes(iv.end as i64);
            if let Some(last) = out.last_mut() {
                if s <= last.end {
                    if e > last.end {
                        last.end = e;
                    }
                    continue;
                }
            }
            out.push(Outage { start: s, end: e });
        }
    }
    out
}

pub fn compute_status(days: &[DaySchedule], group: &str, now: NaiveDateTime) -> Status {
    let known: Vec<&DaySchedule> = days.iter().filter(|d| d.groups.contains_key(group)).collect();
    let has_today = known.iter().any(|d| d.date == now.date());
    if !has_today {
        return Status {
            state: PowerState::Unknown,
            current_outage: None,
            next_outage: None,
            end_uncertain: false,
        };
    }
    let horizon = known
        .iter()
        .map(|d| d.date)
        .max()
        .map(|d| (d + Duration::days(1)).and_hms_opt(0, 0, 0).expect("valid midnight"))
        .expect("has_today implies non-empty");

    status_from_outages(&outages_for_group(days, group), now, Some(horizon))
}

/// Статус за готовим списком відключень. `horizon` — межа відомих даних (None — невідомої межі немає).
pub fn status_from_outages(outs: &[Outage], now: NaiveDateTime, horizon: Option<NaiveDateTime>) -> Status {
    let current = outs.iter().find(|o| o.start <= now && now < o.end).copied();
    let next = outs.iter().find(|o| o.start > now).copied();
    Status {
        state: if current.is_some() { PowerState::Off } else { PowerState::On },
        end_uncertain: match (current, horizon) {
            (Some(o), Some(h)) => o.end >= h,
            _ => false,
        },
        current_outage: current,
        next_outage: next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Interval;
    use crate::parse::{parse_day, FIXTURE_TODAY};
    use chrono::NaiveDate;

    fn dt(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }
    fn today() -> Vec<DaySchedule> {
        vec![parse_day(FIXTURE_TODAY).unwrap().unwrap()]
    }

    #[test]
    fn on_before_first_outage() {
        let s = compute_status(&today(), "3.1", dt(12, 5, 0));
        assert_eq!(s.state, PowerState::On);
        assert_eq!(s.next_outage.unwrap().start, dt(12, 6, 0));
        assert!(s.current_outage.is_none());
    }

    #[test]
    fn off_inside_outage_and_boundaries() {
        let d = today();
        let s = compute_status(&d, "3.1", dt(12, 6, 0));
        assert_eq!(s.state, PowerState::Off);
        assert_eq!(s.current_outage.unwrap().end, dt(12, 7, 30));
        assert_eq!(s.next_outage.unwrap().start, dt(12, 14, 30));
        // кінець проміжку — світло вже є
        assert_eq!(compute_status(&d, "3.1", dt(12, 7, 30)).state, PowerState::On);
        assert_eq!(compute_status(&d, "3.1", dt(12, 17, 59)).state, PowerState::Off);
        assert_eq!(compute_status(&d, "3.1", dt(12, 18, 0)).state, PowerState::On);
    }

    #[test]
    fn after_last_outage_has_no_next_and_other_group_differs() {
        let d = today();
        let s = compute_status(&d, "3.1", dt(12, 19, 0));
        assert_eq!(s.state, PowerState::On);
        assert!(s.next_outage.is_none());
        assert_eq!(compute_status(&d, "3.2", dt(12, 12, 0)).state, PowerState::Off);
    }

    #[test]
    fn unknown_without_today_or_group() {
        let d = today();
        assert_eq!(compute_status(&d, "3.1", dt(13, 10, 0)).state, PowerState::Unknown);
        assert_eq!(compute_status(&d, "9.9", dt(12, 10, 0)).state, PowerState::Unknown);
        assert_eq!(compute_status(&[], "3.1", dt(12, 10, 0)).state, PowerState::Unknown);
    }

    #[test]
    fn midnight_crossing_is_merged() {
        let mut d = today();
        d[0].groups.insert("3.1".into(), vec![Interval { start: 1320, end: 1440 }]);
        let mut next = d[0].clone();
        next.date = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        next.groups.insert("3.1".into(), vec![Interval { start: 0, end: 120 }]);
        d.push(next);

        let outs = outages_for_group(&d, "3.1");
        assert_eq!(outs, vec![Outage { start: dt(12, 22, 0), end: dt(13, 2, 0) }]);
        let s = compute_status(&d, "3.1", dt(13, 1, 0));
        assert_eq!(s.state, PowerState::Off);
        assert_eq!(s.current_outage.unwrap().start, dt(12, 22, 0));
    }

    /// Сценарій «тестової групи»: відключення через 90 с, триває 120 с.
    #[test]
    fn test_group_scenario_notifies_at_plus_30s_and_flips_icon_at_plus_90s() {
        use crate::notify::{due_notification, mark_elapsed_leads, Notified};
        let t0 = dt(12, 10, 0);
        let outage = Outage { start: t0 + Duration::seconds(90), end: t0 + Duration::seconds(210) };
        let leads = [30u32, 15, 5, 1];
        let mut notified = Notified::new();
        mark_elapsed_leads(outage.start, &leads, t0, &mut notified);

        let mut fired = vec![];
        let mut flips = vec![];
        let mut prev = PowerState::On;
        for s in (0..=240).step_by(5) {
            let now = t0 + Duration::seconds(s);
            if let Some(d) = due_notification(now, Some(outage.start), &leads, &mut notified) {
                fired.push((s, d.minutes_left));
            }
            let st = status_from_outages(&[outage], now, None);
            if st.state != prev {
                flips.push((s, st.state));
                prev = st.state;
            }
        }
        assert_eq!(fired, vec![(30, 1)]); // одне сповіщення, коли лишається 60 с
        assert_eq!(flips, vec![(90, PowerState::Off), (210, PowerState::On)]);
    }

    #[test]
    fn end_of_day_outage_without_tomorrow_is_uncertain() {
        let mut d = today();
        d[0].groups.insert("3.1".into(), vec![Interval { start: 1320, end: 1440 }]);
        let s = compute_status(&d, "3.1", dt(12, 23, 0));
        assert_eq!(s.state, PowerState::Off);
        assert!(s.end_uncertain);
        // а проміжок, що завершується всередині дня, — певний
        let s2 = compute_status(&today(), "3.1", dt(12, 6, 30));
        assert!(!s2.end_uncertain);
    }
}
