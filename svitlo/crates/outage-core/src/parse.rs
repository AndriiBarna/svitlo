//! Розбір `rawHtml` елементів `Today` / `Tomorrow` з `api.loe.lviv.ua`.
//!
//! Очікуваний вигляд (після зняття тегів):
//! ```text
//! Графік погодинних відключень на 12.12.2026
//! Інформація станом на 21:01 11.12.2026
//! Група 3.1. Електроенергії немає з 06:00 до 07:30, з 14:30 до 18:00.
//! ```

use crate::model::{normalize, DaySchedule, Interval};
use crate::{Error, Result};
use chrono::{NaiveDate, NaiveDateTime};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

static RE_BREAK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</p\s*>|<br\s*/?>|</div\s*>|</li\s*>|</tr\s*>").unwrap());
static RE_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static RE_DATE_HDR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)графік[^\n]*?\bна\s+(\d{1,2})\.(\d{1,2})\.(\d{4})").unwrap()
});
static RE_UPDATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)станом\s+на\s+(\d{1,2}):(\d{2})\s+(\d{1,2})\.(\d{1,2})\.(\d{4})").unwrap()
});
static RE_GROUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*група\s+(\d+\.\d+)\s*\.?\s*(.*)$").unwrap());
static RE_INTERVAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d{1,2}):(\d{2})\s*(?:до|-|–|—)\s*(\d{1,2}):(\d{2})").unwrap()
});

fn html_to_text(html: &str) -> String {
    let with_breaks = RE_BREAK.replace_all(html, "\n");
    let no_tags = RE_TAG.replace_all(&with_breaks, "");
    no_tags
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace('\u{a0}', " ")
}

fn interval(h1: u32, m1: u32, h2: u32, m2: u32) -> Option<Interval> {
    if h1 > 23 || h2 > 24 || m1 > 59 || m2 > 59 {
        return None;
    }
    let start = (h1 * 60 + m1) as u16;
    let mut end = (h2 * 60 + m2) as u16;
    if end > 1440 {
        return None;
    }
    // "до 00:00" або "до 24:00" означає кінець доби
    if end <= start {
        end = 1440;
    }
    Some(Interval { start, end })
}

/// `Ok(None)` — порожня відповідь (наприклад, графік на завтра ще не опубліковано).
/// `Err` — дані є, але формат не розпізнано (краще показати помилку, ніж хибне «світло є»).
pub fn parse_day(html: &str) -> Result<Option<DaySchedule>> {
    let text = html_to_text(html);
    if text.trim().is_empty() {
        return Ok(None);
    }

    let date = RE_DATE_HDR
        .captures(&text)
        .and_then(|c| {
            NaiveDate::from_ymd_opt(c[3].parse().ok()?, c[2].parse().ok()?, c[1].parse().ok()?)
        })
        .ok_or_else(|| Error::Parse("не знайдено дату в заголовку".into()))?;

    let updated_at: Option<NaiveDateTime> = RE_UPDATED.captures(&text).and_then(|c| {
        NaiveDate::from_ymd_opt(c[5].parse().ok()?, c[4].parse().ok()?, c[3].parse().ok()?)?
            .and_hms_opt(c[1].parse().ok()?, c[2].parse().ok()?, 0)
    });

    let mut groups: BTreeMap<String, Vec<Interval>> = BTreeMap::new();
    for line in text.lines() {
        let Some(c) = RE_GROUP.captures(line) else { continue };
        let name = c[1].to_string();
        let mut ivs = Vec::new();
        for m in RE_INTERVAL.captures_iter(&c[2]) {
            let parsed = (|| {
                interval(
                    m[1].parse().ok()?,
                    m[2].parse().ok()?,
                    m[3].parse().ok()?,
                    m[4].parse().ok()?,
                )
            })();
            match parsed {
                Some(i) => ivs.push(i),
                None => return Err(Error::Parse(format!("некоректний час у рядку «{}»", line.trim()))),
            }
        }
        groups.insert(name, normalize(ivs));
    }

    if groups.is_empty() {
        return Err(Error::Parse("не знайдено жодної групи".into()));
    }
    Ok(Some(DaySchedule { date, updated_at, groups }))
}

#[cfg(test)]
pub(crate) const FIXTURE_TODAY: &str = "<div><p><b>Графік погодинних відключень на 12.12.2026</b></p>\n\
<p><b>Інформація станом на 21:01 11.12.2026</b></p>\n\
<p>Група 1.1. Електроенергії немає з 18:00 до 20:00.</p>\n\
<p>Група 1.2. Електроенергії немає з 07:30 до 11:00.</p>\n\
<p>Група 2.1. Електроенергії немає з 07:30 до 11:00.</p>\n\
<p>Група 2.2. Електроенергії немає з 06:00 до 07:30, з 14:30 до 18:00.</p>\n\
<p>Група 3.1. Електроенергії немає з 06:00 до 07:30, з 14:30 до 18:00.</p>\n\
<p>Група 3.2. Електроенергії немає з 11:00 до 14:30.</p>\n\
<p>Група 4.1. Електроенергії немає з 07:30 до 11:00.</p>\n\
<p>Група 4.2. Електроенергії немає з 18:00 до 20:00.</p>\n\
<p>Група 5.1. Електроенергії немає з 14:30 до 18:00.</p>\n\
<p>Група 5.2. Електроенергії немає з 06:00 до 07:30, з 18:00 до 20:00.</p>\n\
<p>Група 6.1. Електроенергії немає з 11:00 до 14:30.</p>\n\
<p>Група 6.2. Електроенергії немає з 11:00 до 14:30.</p></div>";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_fixture() {
        let d = parse_day(FIXTURE_TODAY).unwrap().unwrap();
        assert_eq!(d.date, NaiveDate::from_ymd_opt(2026, 12, 12).unwrap());
        assert_eq!(
            d.updated_at,
            NaiveDate::from_ymd_opt(2026, 12, 11).unwrap().and_hms_opt(21, 1, 0)
        );
        assert_eq!(d.groups.len(), 12);
        assert_eq!(
            d.groups["3.1"],
            vec![Interval { start: 360, end: 450 }, Interval { start: 870, end: 1080 }]
        );
        assert_eq!(d.groups["1.1"], vec![Interval { start: 1080, end: 1200 }]);
    }

    #[test]
    fn empty_is_none() {
        assert_eq!(parse_day("").unwrap(), None);
        assert_eq!(parse_day("<div> </div>").unwrap(), None);
    }

    #[test]
    fn midnight_end_and_no_outage() {
        let html = "<p>Графік погодинних відключень на 13.12.2026</p>\
                    <p>Група 1.1. Електроенергії немає з 22:00 до 24:00.</p>\
                    <p>Група 1.2. Електроенергія є.</p>\
                    <p>Група 2.1. Електроенергії немає з 20:00 до 00:00.</p>";
        let d = parse_day(html).unwrap().unwrap();
        assert_eq!(d.groups["1.1"], vec![Interval { start: 1320, end: 1440 }]);
        assert!(d.groups["1.2"].is_empty());
        assert_eq!(d.groups["2.1"], vec![Interval { start: 1200, end: 1440 }]);
        assert_eq!(d.updated_at, None);
    }

    #[test]
    fn adjacent_intervals_are_merged() {
        let html = "<p>Графік погодинних відключень на 13.12.2026</p>\
                    <p>Група 3.1. Електроенергії немає з 06:00 до 07:30, з 07:30 до 09:00.</p>";
        let d = parse_day(html).unwrap().unwrap();
        assert_eq!(d.groups["3.1"], vec![Interval { start: 360, end: 540 }]);
    }

    #[test]
    fn garbage_is_error_not_silent_power_on() {
        assert!(parse_day("<p>Щось зовсім інше</p>").is_err());
        assert!(parse_day("<p>Графік погодинних відключень на 13.12.2026</p>").is_err());
        let bad = "<p>Графік погодинних відключень на 13.12.2026</p>\
                   <p>Група 3.1. Електроенергії немає з 26:00 до 27:00.</p>";
        assert!(parse_day(bad).is_err());
    }
}
