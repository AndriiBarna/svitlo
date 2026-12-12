//! Логіка сповіщень: «за N хвилин до відключення» та «графік змінився».

use crate::model::{DaySchedule, Interval};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use std::collections::HashSet;

/// Ключ «вже сповіщали»: (початок відключення, запас у хвилинах).
pub type Notified = HashSet<(NaiveDateTime, u32)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DueNotification {
    pub outage_start: NaiveDateTime,
    /// Скільки хвилин лишилося насправді (округлено вгору, мінімум 1).
    pub minutes_left: i64,
}

/// Повертає сповіщення, якщо настав час. Викликати часто (кожні ~20 с).
///
/// Якщо кілька порогів настали одночасно (комп'ютер прокинувся, застосунок щойно запустили),
/// показується **одне** сповіщення з реальним залишком часу, а всі настали пороги
/// позначаються як відправлені — без «каскаду» з трьох вікон поспіль.
pub fn due_notification(
    now: NaiveDateTime,
    next_outage_start: Option<NaiveDateTime>,
    leads_min: &[u32],
    notified: &mut Notified,
) -> Option<DueNotification> {
    // забуваємо про відключення, що вже почалися
    notified.retain(|(start, _)| *start > now);

    let start = next_outage_start?;
    if start <= now {
        return None;
    }
    let due: Vec<u32> = leads_min
        .iter()
        .copied()
        .filter(|l| *l > 0 && now >= start - Duration::minutes(*l as i64))
        .collect();
    if due.is_empty() || due.iter().all(|l| notified.contains(&(start, *l))) {
        return None;
    }
    for l in due {
        notified.insert((start, l));
    }
    let secs = (start - now).num_seconds();
    Some(DueNotification { outage_start: start, minutes_left: ((secs + 59) / 60).max(1) })
}

/// Позначає як уже відправлені пороги, вікно яких відкрилося ще до `now`
/// (використовується для тестової групи, щоб не було «каскаду» одразу після вибору).
pub fn mark_elapsed_leads(
    outage_start: NaiveDateTime,
    leads_min: &[u32],
    now: NaiveDateTime,
    notified: &mut Notified,
) {
    for l in leads_min {
        if *l > 0 && now >= outage_start - Duration::minutes(*l as i64) {
            notified.insert((outage_start, *l));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// З'явився графік на дату, якої раніше не було (наприклад, на завтра).
    Added,
    /// Графік на відому дату змінився.
    Modified { old: Vec<Interval> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleChange {
    pub date: NaiveDate,
    pub kind: ChangeKind,
    pub new: Vec<Interval>,
}

/// Порівнює старий і новий кеш лише для вашої групи й лише для дат ≥ `from`.
pub fn diff_schedules(
    old: &[DaySchedule],
    new: &[DaySchedule],
    group: &str,
    from: NaiveDate,
) -> Vec<ScheduleChange> {
    let mut changes = Vec::new();
    for n in new.iter().filter(|d| d.date >= from) {
        let Some(new_iv) = n.groups.get(group) else { continue };
        let old_iv = old.iter().find(|o| o.date == n.date).and_then(|o| o.groups.get(group));
        match old_iv {
            None => changes.push(ScheduleChange {
                date: n.date,
                kind: ChangeKind::Added,
                new: new_iv.clone(),
            }),
            Some(o) if o != new_iv => changes.push(ScheduleChange {
                date: n.date,
                kind: ChangeKind::Modified { old: o.clone() },
                new: new_iv.clone(),
            }),
            _ => {}
        }
    }
    changes.sort_by_key(|c| c.date);
    changes
}

/// Зливає свіжозавантажені доби в кеш: дати з `fresh` замінюють старі,
/// решта лишається; доби старші за вчора відкидаються.
pub fn merge_cache(old: &[DaySchedule], fresh: &[DaySchedule], today: NaiveDate) -> Vec<DaySchedule> {
    let keep_from = today - Duration::days(1);
    let mut out: Vec<DaySchedule> = old
        .iter()
        .filter(|o| !fresh.iter().any(|f| f.date == o.date))
        .cloned()
        .chain(fresh.iter().cloned())
        .filter(|d| d.date >= keep_from)
        .collect();
    out.sort_by_key(|d| d.date);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{parse_day, FIXTURE_TODAY};

    fn dt(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }
    const LEADS: [u32; 4] = [30, 15, 5, 1];

    /// Імітація тіку кожні 20 секунд; повертає (час, залишок) усіх спрацювань.
    fn simulate(from: NaiveDateTime, to: NaiveDateTime, start: NaiveDateTime) -> Vec<(NaiveDateTime, i64)> {
        let mut n = Notified::new();
        let mut t = from;
        let mut fired = vec![];
        while t <= to {
            if let Some(d) = due_notification(t, Some(start), &LEADS, &mut n) {
                fired.push((t, d.minutes_left));
            }
            t += Duration::seconds(20);
        }
        fired
    }

    #[test]
    fn fires_four_times_at_the_right_moments() {
        let start = dt(12, 14, 30);
        let fired = simulate(dt(12, 13, 0), dt(12, 14, 31), start);
        let times: Vec<_> = fired.iter().map(|(t, _)| *t).collect();
        assert_eq!(times, vec![dt(12, 14, 0), dt(12, 14, 15), dt(12, 14, 25), dt(12, 14, 29)]);
        let left: Vec<_> = fired.iter().map(|(_, m)| *m).collect();
        assert_eq!(left, vec![30, 15, 5, 1]);
    }

    #[test]
    fn late_start_gives_single_notification_with_real_time_left() {
        let start = dt(12, 14, 30);
        let fired = simulate(dt(12, 14, 20), dt(12, 14, 31), start); // запуск за 10 хв
        // 10 хв лишилося: пороги 30 і 15 настали одразу -> одне вікно, далі 5 і 1
        assert_eq!(fired.len(), 3);
        assert_eq!(fired[0], (dt(12, 14, 20), 10));
        assert_eq!(fired[1].1, 5);
        assert_eq!(fired[2].1, 1);
    }

    #[test]
    fn no_notification_after_outage_started_or_when_too_early() {
        let start = dt(12, 14, 30);
        let mut n = Notified::new();
        assert!(due_notification(dt(12, 13, 0), Some(start), &LEADS, &mut n).is_none());
        assert!(due_notification(dt(12, 14, 30), Some(start), &LEADS, &mut n).is_none());
        assert!(due_notification(dt(12, 15, 0), Some(start), &LEADS, &mut n).is_none());
        assert!(due_notification(dt(12, 14, 0), None, &LEADS, &mut n).is_none());
    }

    #[test]
    fn custom_leads_and_empty_leads() {
        let start = dt(12, 14, 30);
        let mut n = Notified::new();
        assert!(due_notification(dt(12, 14, 0), Some(start), &[], &mut n).is_none());
        let d = due_notification(dt(12, 14, 20), Some(start), &[10, 45], &mut n).unwrap();
        assert_eq!(d.minutes_left, 10);
    }

    fn base() -> Vec<DaySchedule> {
        vec![parse_day(FIXTURE_TODAY).unwrap().unwrap()]
    }

    #[test]
    fn diff_detects_modified_and_added_only_for_my_group() {
        let old = base();
        let mut new = base();
        new[0].groups.insert("3.1".into(), vec![Interval { start: 360, end: 540 }]);
        new[0].groups.insert("1.1".into(), vec![]); // чужа група — ігноруємо
        let mut tomorrow = new[0].clone();
        tomorrow.date = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        new.push(tomorrow);

        let today = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let ch = diff_schedules(&old, &new, "3.1", today);
        assert_eq!(ch.len(), 2);
        assert!(matches!(ch[0].kind, ChangeKind::Modified { .. }));
        assert_eq!(ch[0].new, vec![Interval { start: 360, end: 540 }]);
        assert_eq!(ch[1].kind, ChangeKind::Added);

        // зміна лише чужої групи — тиша
        let mut other = base();
        other[0].groups.insert("1.1".into(), vec![]);
        assert!(diff_schedules(&old, &other, "3.1", today).is_empty());
        // однаковий графік — тиша
        assert!(diff_schedules(&old, &base(), "3.1", today).is_empty());
    }

    #[test]
    fn diff_ignores_past_dates() {
        let old = vec![];
        let new = base();
        let tomorrow = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        assert!(diff_schedules(&old, &new, "3.1", tomorrow).is_empty());
    }

    #[test]
    fn merge_replaces_by_date_and_drops_old() {
        let mut old = base();
        let mut ancient = old[0].clone();
        ancient.date = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        old.push(ancient);
        let mut fresh = base();
        fresh[0].groups.insert("3.1".into(), vec![]);
        let m = merge_cache(&old, &fresh, NaiveDate::from_ymd_opt(2026, 12, 12).unwrap());
        assert_eq!(m.len(), 1);
        assert!(m[0].groups["3.1"].is_empty());
    }
}
