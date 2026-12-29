//! Графіки відключень Запоріжжяобленерго (`https://www.zoe.com.ua/outage/`).
//!
//! Сторінка — стрічка записів `<article id="post-N">`, найновіші зверху. Нас цікавлять записи двох видів:
//! «29 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ ДІЯТИМУТЬ ГПВ» (початковий графік доби) і
//! «ОНОВЛЕНО ГПВ НА 29 ГРУДНЯ … (оновлено 19:40)». У тексті — рядки `1.1: 14:30 – 19:30, 23:30 – 24:00`
//! (години відсутності електропостачання). Записи «ПРОГНОЗ ГПВ…» черг не містять і пропускаються.
//!
//! На кожну дату береться запис із найбільшим номером поста (найновіший); черги, яких у ньому немає,
//! вважаються без відключень. Записи без жодного рядка з чергою ігноруються (щоб не витлумачити зміну
//! верстки як «відключень немає»). Року в заголовку немає — його вибираємо так, щоб дата була
//! найближчою до «сьогодні».

use crate::model::{is_group, normalize, DaySchedule, Interval, DEFAULT_GROUPS};
use crate::{Error, Result};
use chrono::{Datelike, NaiveDate};
use regex::Regex;
use std::collections::BTreeMap;
use std::time::Duration;

const MONTHS: [&str; 12] = [
    "січня", "лютого", "березня", "квітня", "травня", "червня", "липня", "серпня", "вересня", "жовтня", "листопада", "грудня",
];

fn text_of(html: &str) -> String {
    let br = Regex::new(r"(?i)<br\s*/?>|</p>|</h\d>").unwrap();
    let tag = Regex::new(r"(?s)<[^>]*>").unwrap();
    let s = br.replace_all(html, "\n");
    let s = tag.replace_all(&s, "");
    s.replace("&#8211;", "–").replace("&ndash;", "–").replace("&nbsp;", " ").replace("&#8212;", "–")
}

fn hm(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h <= 24 && m < 60 && h * 60 + m <= 1440).then_some(h * 60 + m)
}

/// Дата з заголовка («… НА 29 ГРУДНЯ …») — найближча до `today` з урахуванням року.
fn heading_date(heading: &str, today: NaiveDate) -> Option<NaiveDate> {
    let re = Regex::new(r"(\d{1,2})\s+([А-Яа-яІіЇїЄєҐґ]+)").unwrap();
    let lower = heading.to_lowercase();
    for c in re.captures_iter(&lower) {
        let Some(month) = MONTHS.iter().position(|m| *m == &c[2]) else { continue };
        let day: u32 = c[1].parse().ok()?;
        return [today.year() - 1, today.year(), today.year() + 1]
            .into_iter()
            .filter_map(|y| NaiveDate::from_ymd_opt(y, month as u32 + 1, day))
            .min_by_key(|d| (*d - today).num_days().abs());
    }
    None
}

fn parse_groups(body: &str) -> Result<BTreeMap<String, Vec<Interval>>> {
    let line = Regex::new(r"^\s*(\d+\.\d+)\s*:\s*(.+?)\s*$").unwrap();
    let range = Regex::new(r"(\d{1,2}:\d{2})\s*[–-]\s*(\d{1,2}:\d{2})").unwrap();
    let mut out = BTreeMap::new();
    for l in body.lines() {
        let Some(c) = line.captures(l) else { continue };
        if !is_group(&c[1]) {
            continue;
        }
        let mut iv = Vec::new();
        for r in range.captures_iter(&c[2]) {
            let (a, b) = (hm(&r[1]), hm(&r[2]));
            match (a, b) {
                (Some(a), Some(b)) if a < b => iv.push(Interval { start: a, end: b }),
                _ => return Err(Error::Parse(format!("інтервал «{}» у рядку «{}»", &r[0], l.trim()))),
            }
        }
        if iv.is_empty() {
            return Err(Error::Parse(format!("рядок «{}» без інтервалів", l.trim())));
        }
        out.insert(c[1].to_string(), normalize(iv));
    }
    Ok(out)
}

/// Розбирає HTML сторінки; `today` — київська дата (для визначення року).
pub fn parse_page(html: &str, today: NaiveDate) -> Result<Vec<DaySchedule>> {
    let id_re = Regex::new(r#"^[^>]*id\s*=\s*"post-(\d+)""#).unwrap();
    let head_re = Regex::new(r"(?s)<h[1-3][^>]*>(.*?)</h[1-3]>").unwrap();
    // дата → (номер поста, черги)
    let mut best: BTreeMap<NaiveDate, (u64, BTreeMap<String, Vec<Interval>>)> = BTreeMap::new();
    let mut saw_article = false;
    for art in html.split("<article").skip(1) {
        let art = art.split("</article>").next().unwrap_or(art);
        saw_article = true;
        let Some(id) = id_re.captures(art).and_then(|c| c[1].parse::<u64>().ok()) else { continue };
        let Some(h) = head_re.captures(art) else { continue };
        let heading = text_of(&h[1]).trim().to_string();
        let upper = heading.to_uppercase();
        if !upper.contains("ГПВ") || upper.contains("ПРОГНОЗ") {
            continue;
        }
        let Some(date) = heading_date(&heading, today) else { continue };
        let groups = parse_groups(&text_of(&art[h.get(0).unwrap().end()..]))?;
        if groups.is_empty() {
            continue;
        }
        if best.get(&date).map_or(true, |(old, _)| id > *old) {
            best.insert(date, (id, groups));
        }
    }
    if !saw_article {
        return Err(Error::Parse("на сторінці Запоріжжяобленерго немає записів (верстку змінено?)".into()));
    }
    let days: Vec<DaySchedule> = best
        .into_iter()
        .map(|(date, (_, mut groups))| {
            for g in DEFAULT_GROUPS {
                groups.entry(g.to_string()).or_default();
            }
            DaySchedule { date, updated_at: None, groups }
        })
        .collect();
    if days.is_empty() {
        return Err(Error::Empty);
    }
    Ok(days)
}

#[derive(Clone)]
pub struct ZoeClient {
    http: reqwest::Client,
}

impl ZoeClient {
    pub fn new() -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self { http })
    }

    pub async fn schedules(&self, url: &str) -> Result<Vec<DaySchedule>> {
        let html = self.http.get(url).send().await?.error_for_status()?.text().await?;
        parse_page(&html, crate::now_kyiv().date())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iv(s: u16, e: u16) -> Interval {
        Interval { start: s, end: e }
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 29).unwrap()
    }

    fn art(id: u32, heading: &str, lines: &[&str]) -> String {
        let body: String = lines.iter().map(|l| format!("{}<br />\n", l.replace('–', "&#8211;"))).collect();
        format!(
            r#"<article id="post-{id}"> <h2>{heading}</h2> <div class="content"> <p>За вказівкою НЕК “Укренерго” оновлено ГПВ.<br /> Години відсутності електропостачання по чергам (підчергам) (з урахуванням 30 хвилин на перемикання):</p> <p>{body}</p> </div></article>"#
        )
    }

    /// Фрагменти записів справжньої сторінки (29.12.2026), решту ліній скорочено.
    fn page() -> String {
        [
            art(394455, "ОНОВЛЕНО ГПВ НА 29 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ (оновлено 19:40)", &["1.1: 14:30 – 19:30", "2.1: 06:30 – 10:30, 23:30 – 24:00", "3.2: 14:30 – 19:30"]),
            art(394442, "ПРОГНОЗ ГПВ НА 30 ГРУДНЯ", &["з 08:00 до 24:00 – 1 черга"]),
            art(394439, "ОНОВЛЕНО ГПВ НА 29 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ (оновлено 05:03)", &["1.1: 14:30 – 19:30", "3.1: 15:30 – 20:30"]),
            art(394437, "29 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ ДІЯТИМУТЬ ГПВ", &["1.1: 14:30 – 19:30", "3.1: 15:30 – 20:30"]),
            art(394438, "ОНОВЛЕНО ГПВ НА 28 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ (оновлено 21:27)", &["1.2: 07:00 – 10:30, 19:00 – 22:00"]),
        ]
        .concat()
    }

    #[test]
    fn latest_post_per_date_wins() {
        let d = parse_page(&page(), today()).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].date.to_string(), "2026-12-28");
        assert_eq!(d[0].groups["1.2"], vec![iv(420, 630), iv(1140, 1320)]);
        assert_eq!(d[1].date.to_string(), "2026-12-29");
        // найновіший пост 394455: 3.1 у ньому немає → без відключень; 2.1 має два інтервали
        assert_eq!(d[1].groups["1.1"], vec![iv(870, 1170)]);
        assert_eq!(d[1].groups["2.1"], vec![iv(390, 630), iv(1410, 1440)]);
        assert_eq!(d[1].groups["3.2"], vec![iv(870, 1170)]);
        assert!(d[1].groups["3.1"].is_empty());
        assert_eq!(d[1].groups.len(), 12); // усі черги присутні
    }

    #[test]
    fn year_rolls_over_new_year() {
        let h = art(1, "31 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ ДІЯТИМУТЬ ГПВ", &["1.1: 00:00 – 03:00"])
            + &art(2, "ОНОВЛЕНО ГПВ НА 1 СІЧНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ (оновлено 05:00)", &["1.1: 01:00 – 02:00"]);
        let d = parse_page(&h, today()).unwrap();
        assert_eq!(d[0].date.to_string(), "2026-12-31");
        assert_eq!(d[1].date.to_string(), "2027-01-01");
    }

    #[test]
    fn errors_are_loud() {
        assert!(matches!(parse_page("<html>nope</html>", today()), Err(Error::Parse(_))));
        // записи є, але жодного з чергами → не вважаємо це «відключень немає»
        let only_forecast = art(5, "ПРОГНОЗ ГПВ НА 30 ГРУДНЯ", &["1.1: 01:00 – 02:00"]);
        assert!(matches!(parse_page(&only_forecast, today()), Err(Error::Empty)));
        // зламаний інтервал
        let bad = art(6, "29 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ ДІЯТИМУТЬ ГПВ", &["1.1: 20:00 – 19:00"]);
        assert!(parse_page(&bad, today()).is_err());
        let bad2 = art(7, "29 ГРУДНЯ ПО ЗАПОРІЗЬКІЙ ОБЛАСТІ ДІЯТИМУТЬ ГПВ", &["1.1: 25:00 – 26:00"]);
        assert!(parse_page(&bad2, today()).is_err());
    }
}
