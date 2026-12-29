//! Графіки відключень Рівнеобленерго (`https://www.roe.vsei.ua/disconnections`).
//!
//! Сторінка статична (WordPress): одна HTML-таблиця «Графік погодинних відключень (ГПВ)». Рядок
//! `Підчерга | 1.1 | 1.2 | … | 6.2` — заголовок, далі по рядку на дату: `29.12.2026 | <години для 1.1> | …`.
//! Поки графік на дату не опубліковано, у клітинках стоїть «Очікується» — таку дату пропускаємо. У клітинці
//! з графіком беремо всі проміжки `08:00–10:00`; клітинка без проміжків («не заплановано» тощо) — без відключень.
//! Під таблицею є рядок `Оновлено: 29.12.2026 22:00`.

use crate::model::{is_group, normalize, DaySchedule, Interval, DEFAULT_GROUPS};
use crate::{Error, Result};
use chrono::{NaiveDate, NaiveDateTime};
use regex::Regex;
use std::collections::BTreeMap;
use std::time::Duration;

fn text_of(html: &str) -> String {
    let tag = Regex::new(r"(?s)<[^>]*>").unwrap();
    let s = tag.replace_all(html, " ");
    let s = s.replace("&nbsp;", " ").replace("&#8211;", "–").replace("&ndash;", "–").replace('\u{a0}', " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hm(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h <= 24 && m < 60 && h * 60 + m <= 1440).then_some(h * 60 + m)
}

/// Проміжки з тексту клітинки: «08:00–10:00; 14:00 - 16:00».
fn ranges(cell: &str) -> Result<Vec<Interval>> {
    let re = Regex::new(r"(\d{1,2}:\d{2})\s*[–—-]\s*(\d{1,2}:\d{2})").unwrap();
    let mut v = Vec::new();
    for c in re.captures_iter(cell) {
        match (hm(&c[1]), hm(&c[2])) {
            (Some(a), Some(b)) if a < b => v.push(Interval { start: a, end: b }),
            _ => return Err(Error::Parse(format!("інтервал «{}» у клітинці «{cell}»", &c[0]))),
        }
    }
    Ok(normalize(v))
}

/// Розбирає сторінку. Повертає лише дати, на які графік уже опубліковано.
pub fn parse_page(html: &str) -> Result<Vec<DaySchedule>> {
    let table_re = Regex::new(r"(?s)<table.*?</table>").unwrap();
    let Some(t) = table_re.find(html) else {
        return Err(Error::Parse("на сторінці Рівнеобленерго немає таблиці (верстку змінено?)".into()));
    };
    let row_re = Regex::new(r"(?s)<tr[^>]*>(.*?)</tr>").unwrap();
    let cell_re = Regex::new(r"(?s)<t[dh][^>]*>(.*?)</t[dh]>").unwrap();
    let date_re = Regex::new(r"^(\d{2})\.(\d{2})\.(\d{4})$").unwrap();

    let updated = Regex::new(r"Оновлено:\s*(\d{2}\.\d{2}\.\d{4})\s+(\d{1,2}:\d{2})")
        .unwrap()
        .captures(&html[t.end()..])
        .and_then(|c| NaiveDateTime::parse_from_str(&format!("{} {}", &c[1], &c[2]), "%d.%m.%Y %H:%M").ok());

    let mut names: Vec<String> = Vec::new();
    let mut days: BTreeMap<NaiveDate, DaySchedule> = BTreeMap::new();
    for r in row_re.captures_iter(t.as_str()) {
        let cells: Vec<String> = cell_re.captures_iter(&r[1]).map(|c| text_of(&c[1])).collect();
        let Some(first) = cells.first() else { continue };
        if first.starts_with("Підчерга") {
            names = cells[1..].iter().filter(|c| is_group(c)).cloned().collect();
            continue;
        }
        let Some(d) = date_re.captures(first) else { continue };
        let Some(date) = NaiveDate::from_ymd_opt(d[3].parse().unwrap_or(0), d[2].parse().unwrap_or(0), d[1].parse().unwrap_or(0)) else {
            return Err(Error::Parse(format!("дата «{first}»")));
        };
        if names.is_empty() || cells.len() < names.len() + 1 {
            return Err(Error::Parse(format!("у рядку {first} {} клітинок, а підчерг {}", cells.len().saturating_sub(1), names.len())));
        }
        let mut groups: BTreeMap<String, Vec<Interval>> = DEFAULT_GROUPS.iter().map(|g| (g.to_string(), Vec::new())).collect();
        let mut published = false;
        for (name, cell) in names.iter().zip(&cells[1..]) {
            if cell.to_lowercase().contains("очікується") {
                continue;
            }
            published = true;
            groups.insert(name.clone(), ranges(cell)?);
        }
        if published {
            days.insert(date, DaySchedule { date, updated_at: updated, groups });
        }
    }
    if days.is_empty() {
        return Err(Error::Empty);
    }
    Ok(days.into_values().collect())
}

#[derive(Clone)]
pub struct RoeClient {
    http: reqwest::Client,
}

impl RoeClient {
    pub fn new() -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self { http })
    }

    /// `base` — корінь сайту без слеша в кінці, напр. `https://www.roe.vsei.ua`.
    pub async fn schedules(&self, base: &str) -> Result<Vec<DaySchedule>> {
        let html = self.http.get(format!("{base}/disconnections")).send().await?.error_for_status()?.text().await?;
        parse_page(&html)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iv(s: u16, e: u16) -> Interval {
        Interval { start: s, end: e }
    }

    const NAMES: [&str; 12] = ["1.1", "1.2", "2.1", "2.2", "3.1", "3.2", "4.1", "4.2", "5.1", "5.2", "6.1", "6.2"];

    /// Розмітка за зразком справжньої сторінки (заголовки + рядок підчерг + рядки дат).
    fn page(rows: &[(&str, [&str; 12])], updated: &str) -> String {
        let head: String = NAMES.iter().map(|n| format!("<td>{n}</td>")).collect();
        let body: String = rows
            .iter()
            .map(|(d, cells)| {
                let c: String = cells.iter().map(|x| format!(r#"<td width="128"><p style="margin:0;">{x}</p></td>"#)).collect();
                format!(r#"<tr><td width="154"><span><strong><span>{d}</span></strong></span></td>{c}</tr>"#)
            })
            .collect();
        format!(
            r##"<div><table style="width: 100%;"><tbody><tr><td colspan="13"><strong>Графік погодинних відключень (ГПВ)</strong></td></tr>
            <tr><td rowspan="2"></td><td>Години відключення</td></tr><tr><td colspan="2">Черга <strong>№ 1</strong></td></tr>
            <tr><td>Підчерга</td>{head}</tr>{body}</tbody></table></div><br /> Оновлено: {updated} <p>Знайти свою чергу</p>"##
        )
    }

    const PENDING: [&str; 12] = ["Очікується"; 12];

    #[test]
    fn parses_published_and_skips_pending_days() {
        let mut c = ["не заплановано"; 12];
        c[6] = "15:00–17:00";
        c[8] = "17:00 - 20:00; 22:00–24:00";
        let h = page(&[("29.12.2026", c), ("30.12.2026", PENDING)], "29.12.2026 22:00");
        let d = parse_page(&h).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].date.to_string(), "2026-12-29");
        assert_eq!(d[0].updated_at.unwrap().to_string(), "2026-12-29 22:00:00");
        assert_eq!(d[0].groups["4.1"], vec![iv(900, 1020)]);
        assert_eq!(d[0].groups["5.1"], vec![iv(1020, 1200), iv(1320, 1440)]);
        assert!(d[0].groups["1.1"].is_empty());
        assert_eq!(d[0].groups.len(), 12);
    }

    #[test]
    fn partial_pending_counts_as_free_and_two_days_are_sorted() {
        let mut a = PENDING;
        a[0] = "08:00-10:00";
        let b = ["16:00-18:00"; 12];
        let h = page(&[("31.12.2026", b), ("30.12.2026", a)], "30.12.2026 21:30");
        let d = parse_page(&h).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].date.to_string(), "2026-12-30");
        assert_eq!(d[0].groups["1.1"], vec![iv(480, 600)]);
        assert!(d[0].groups["2.1"].is_empty());
        assert_eq!(d[1].groups["6.2"], vec![iv(960, 1080)]);
    }

    #[test]
    fn errors_are_loud() {
        // усе «Очікується» — нічого публікувати
        assert!(matches!(parse_page(&page(&[("29.12.2026", PENDING)], "29.12.2026 22:00")), Err(Error::Empty)));
        // немає таблиці
        assert!(parse_page("<html><body>Технічні роботи</body></html>").is_err());
        // зламаний інтервал
        let bad = ["20:00–19:00"; 12];
        assert!(parse_page(&page(&[("29.12.2026", bad)], "29.12.2026 22:00")).is_err());
        // клітинок менше, ніж підчерг
        let short = r#"<table><tr><td>Підчерга</td><td>1.1</td><td>1.2</td></tr><tr><td>29.12.2026</td><td>08:00-10:00</td></tr></table>"#;
        assert!(parse_page(short).is_err());
    }
}
