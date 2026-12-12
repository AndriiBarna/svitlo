use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Групи погодинних відключень Львівобленерго (на випадок, якщо графік ще не завантажено).
pub const DEFAULT_GROUPS: [&str; 12] = [
    "1.1", "1.2", "2.1", "2.2", "3.1", "3.2", "4.1", "4.2", "5.1", "5.2", "6.1", "6.2",
];

/// Службова «тестова група»: відключення починається через 1,5 хвилини після вибору
/// і триває 2 хвилини. Потрібна, щоб перевірити сповіщення та іконку без очікування графіка.
pub const TEST_GROUP: &str = "TEST";

/// Проміжок відключення в хвилинах від початку доби. `end` ≤ 1440 (24:00).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interval {
    pub start: u16,
    pub end: u16,
}

/// Графік на одну добу: для кожної групи — відсортовані непересічні проміжки.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaySchedule {
    pub date: NaiveDate,
    /// «Інформація станом на …» з сайту.
    pub updated_at: Option<NaiveDateTime>,
    pub groups: BTreeMap<String, Vec<Interval>>,
}

/// 390 -> "06:30", 1440 -> "24:00".
pub fn fmt_hm(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// "06:00–07:30, 14:30–18:00" або "відключень немає".
pub fn fmt_intervals(v: &[Interval]) -> String {
    fmt_intervals_or(v, "відключень немає")
}

/// Те саме, але з власним текстом для порожнього списку (для іншої мови).
pub fn fmt_intervals_or(v: &[Interval], empty: &str) -> String {
    if v.is_empty() {
        return empty.to_string();
    }
    v.iter()
        .map(|i| format!("{}–{}", fmt_hm(i.start), fmt_hm(i.end)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Сортує та зливає проміжки, що перетинаються або дотикаються.
pub fn normalize(mut v: Vec<Interval>) -> Vec<Interval> {
    v.sort_by_key(|i| (i.start, i.end));
    let mut out: Vec<Interval> = Vec::with_capacity(v.len());
    for i in v {
        match out.last_mut() {
            Some(last) if i.start <= last.end => last.end = last.end.max(i.end),
            _ => out.push(i),
        }
    }
    out
}

/// Чи схоже значення на номер групи ("3.1"; у Тернопільській області буває й "6.1#Пд").
/// Відсіює "Не входить", "6 (48.6Гц)" тощо.
pub fn is_group(s: &str) -> bool {
    let (s, suffix) = match s.split_once('#') {
        Some((base, suf)) if !suf.trim().is_empty() => (base, Some(suf)),
        Some(_) => return false,
        None => (s, None),
    };
    let _ = suffix;
    let mut parts = s.split('.');
    matches!((parts.next(), parts.next(), parts.next()),
        (Some(a), Some(b), None) if !a.is_empty() && !b.is_empty()
            && a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit()))
}

/// Група, яку можна зберегти в налаштуваннях: справжня ("3.1") або тестова.
pub fn is_selectable_group(s: &str) -> bool {
    is_group(s) || s == TEST_GROUP
}
