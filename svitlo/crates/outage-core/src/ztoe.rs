//! Графіки відключень Житомиробленерго (`https://www.ztoe.com.ua/unhooking-search.php`).
//!
//! Сторінка містить HTML-таблицю: на кожну підчергу (1.1 … 6.2) один рядок із 48 клітинками по 30 хв
//! (перша — 00:00–00:30). Фон клітинки червоний (`#ff3333`) — підчергу відключають, білий — ні.
//! Над таблицею є заголовок із датою (`colspan="48"`, `29.12.2026`); якщо на сайті виставлено кілька днів,
//! заголовків кілька, а в рядках — по 48 клітинок на кожен день поспіль. Червоний колір означає
//! «відключається, коли Укренерго вводить обмеження», а не гарантоване відключення.
//!
//! Розбір навмисно строгий: невідомий колір, неповний рядок чи відсутня дата — помилка, а не вгадування.

use crate::model::{is_group, normalize, DaySchedule, Interval};
use crate::{Error, Result};
use chrono::{NaiveDate, NaiveDateTime};
use regex::Regex;
use std::collections::BTreeMap;
use std::time::Duration;

const SLOTS: usize = 48;

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%d.%m.%Y").ok()
}

/// `true` — клітинка означає відключення. Невідомі кольори дають помилку.
fn is_outage(color: &str) -> Result<bool> {
    match color.to_ascii_lowercase().as_str() {
        "#ffffff" | "#fff" | "white" => Ok(false),
        "#ff3333" | "#ff0000" | "red" => Ok(true),
        other => Err(Error::Parse(format!("невідомий колір клітинки Житомиробленерго «{other}»"))),
    }
}

/// Розбирає HTML сторінки графіків.
pub fn parse_page(html: &str) -> Result<Vec<DaySchedule>> {
    let date_re = Regex::new(r#"(?s)colspan\s*=\s*"48"[^>]*>\s*<b[^>]*>\s*(\d{2}\.\d{2}\.\d{4})"#).unwrap();
    let dates: Vec<NaiveDate> = date_re
        .captures_iter(html)
        .map(|c| parse_date(&c[1]).ok_or_else(|| Error::Parse(format!("дата «{}»", &c[1]))))
        .collect::<Result<_>>()?;
    if dates.is_empty() {
        return Err(Error::Parse("на сторінці Житомиробленерго немає таблиці графіка (верстку змінено?)".into()));
    }

    let updated_at = Regex::new(r"(\d{2}:\d{2})\s+(\d{2}\.\d{2}\.\d{4})")
        .unwrap()
        .captures(html.split("Дата оновлення").nth(1).unwrap_or(""))
        .and_then(|c| NaiveDateTime::parse_from_str(&format!("{} {}", &c[2], &c[1]), "%d.%m.%Y %H:%M").ok());

    let label_re = Regex::new(r"(?s)<b[^>]*>\s*(\d+\.\d+)\s*</b>\s*</a>\s*</td>").unwrap();
    let cell_re = Regex::new(r#"(?is)<td[^>]*background:\s*(#[0-9a-f]{3,6}|white|red)\s*"?\s*[;>]"#).unwrap();

    let mut days: Vec<BTreeMap<String, Vec<Interval>>> = vec![BTreeMap::new(); dates.len()];
    for row in html.split("<tr").skip(1) {
        let Some(label) = label_re.captures(row) else { continue };
        let group = label[1].to_string();
        if !is_group(&group) {
            continue;
        }
        let rest = &row[label.get(0).unwrap().end()..];
        let colors: Vec<&str> = cell_re.captures_iter(rest).map(|c| c.get(1).unwrap().as_str()).collect();
        if colors.len() != SLOTS * dates.len() {
            return Err(Error::Parse(format!(
                "у рядку {group} {} клітинок замість {}",
                colors.len(),
                SLOTS * dates.len()
            )));
        }
        for (d, chunk) in colors.chunks(SLOTS).enumerate() {
            let mut iv = Vec::new();
            for (i, color) in chunk.iter().enumerate() {
                if is_outage(color)? {
                    let s = (i * 30) as u16;
                    iv.push(Interval { start: s, end: s + 30 });
                }
            }
            days[d].insert(group.clone(), normalize(iv));
        }
    }
    let out: Vec<DaySchedule> = dates
        .into_iter()
        .zip(days)
        .filter(|(_, g)| !g.is_empty())
        .map(|(date, groups)| DaySchedule { date, updated_at, groups })
        .collect();
    if out.is_empty() {
        return Err(Error::Empty);
    }
    Ok(out)
}

#[derive(Clone)]
pub struct ZtoeClient {
    http: reqwest::Client,
}

impl ZtoeClient {
    pub fn new() -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self { http })
    }

    pub async fn schedules(&self, url: &str) -> Result<Vec<DaySchedule>> {
        let html = self.http.get(url).send().await?.error_for_status()?.text().await?;
        parse_page(&html)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iv(s: u16, e: u16) -> Interval {
        Interval { start: s, end: e }
    }

    const CELL: &str = r#"<td style="text-align:center;border-top:1pt solid black; border-right:1pt solid black; border-bottom:1pt solid black; border-left:1pt solid black; background: COLOR"> <a href="/unhooking-search.php?pidcherga_id=1" target="_blank" style="text-decoration: none;">&nbsp;&nbsp;</a> </td>"#;

    /// Розмітка збудована за зразком справжньої сторінки (29.12.2026): заголовок з датою `colspan="48"`,
    /// рядок із міткою підчерги, спейсер `width:3pt`, далі 48 клітинок. `pattern`: `X` — червона, `.` — біла.
    fn row(label: &str, pattern: &str) -> String {
        let cells: String =
            pattern.chars().map(|c| CELL.replace("COLOR", if c == 'X' { "#ff3333" } else { "#ffffff" })).collect();
        format!(
            r#"<tr><td style="width:30pt; background: white;"><a href="/unhooking-search.php?pidcherga_id=1" target="_blank"><b style="font-size:12pt;color:black;">{label}</b></a></td> <td style="width:3pt">&nbsp;</td> {cells}</tr>"#
        )
    }

    fn page(dates: &[&str], rows: &[(&str, String)]) -> String {
        let heads: String = dates
            .iter()
            .map(|d| format!(r#"<td style="border-top:1pt solid black; background: white;" colspan="48"><b style="font-size:12pt;">{d}</b></td>"#))
            .collect();
        let body: String = rows.iter().map(|(l, p)| row(l, p)).collect();
        format!(
            r#"<html><h3>Графіки погодинних відключень</h3><p>Дата оновлення інформації - 14:30 29.12.2026</p><table><tr><td rowspan="2"><b>Черга</b></td><td rowspan="2"><b>Підчерга</b></td><td style="width:3pt">&nbsp;</td>{heads}</tr>{body}<tr><td colspan="2">РОЗ'ЯСНЕННЯ</td></tr><tr><td style="background: #ff3333">X</td><td>червоний колір</td></tr></table></html>"#
        )
    }

    fn pat(red: &[(usize, usize)]) -> String {
        (0..48).map(|i| if red.iter().any(|&(a, b)| i >= a && i < b) { 'X' } else { '.' }).collect()
    }

    #[test]
    fn parses_one_day_table() {
        let html = page(&["29.12.2026"], &[("1.1", pat(&[(0, 5), (14, 20)])), ("6.2", pat(&[(46, 48)]))]);
        let d = parse_page(&html).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].date.to_string(), "2026-12-29");
        assert_eq!(d[0].updated_at.unwrap().to_string(), "2026-12-29 14:30:00");
        // клітинки 0..5 = 00:00–02:30, 14..20 = 07:00–10:00
        assert_eq!(d[0].groups["1.1"], vec![iv(0, 150), iv(420, 600)]);
        assert_eq!(d[0].groups["6.2"], vec![iv(1380, 1440)]);
        assert_eq!(d[0].groups.len(), 2); // легенда внизу не стала чергою
    }

    #[test]
    fn two_days_side_by_side() {
        let both = format!("{}{}", pat(&[(0, 2)]), pat(&[(2, 4)]));
        let html = page(&["29.12.2026", "30.12.2026"], &[("2.1", both)]);
        let d = parse_page(&html).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].groups["2.1"], vec![iv(0, 60)]);
        assert_eq!(d[1].date.to_string(), "2026-12-30");
        assert_eq!(d[1].groups["2.1"], vec![iv(60, 120)]);
    }

    #[test]
    fn errors_are_loud() {
        assert!(matches!(parse_page("<html>nope</html>"), Err(Error::Parse(_))));
        // неповний рядок
        assert!(parse_page(&page(&["29.12.2026"], &[("1.1", pat(&[]).chars().take(47).collect())])).is_err());
        // невідомий колір
        let bad = page(&["29.12.2026"], &[("1.1", pat(&[]))]).replacen("#ffffff", "#00ff00", 1);
        assert!(parse_page(&bad).is_err());
        // таблиця є, але без рядків
        assert!(matches!(parse_page(&page(&["29.12.2026"], &[])), Err(Error::Empty)));
    }
}
