//! Графіки відключень ДТЕК (Одеська, Дніпропетровська, Київська області).
//!
//! Сторінка `…/ua/shutdowns` кожного регіонального сайту ДТЕК містить у inline-скрипті
//! `DisconSchedule.fact = {"data": {<unix-час початку доби>: {"GPV1.1": {"1": "yes", …, "24": "no"}, …}},
//! "update": "12.12.2026 23:24", "today": …}`. Адреса не потрібна: у графіку одразу є всі черги.
//!
//! Ключ години `"1"` — це 00:00–01:00, `"24"` — 23:00–24:00. Значення (так їх малює і сам сайт):
//! `yes` — електроенергія є; `no` — немає; `first` — немає перші 30 хв; `second` — немає другі 30 хв;
//! `maybe`/`mfirst`/`msecond` — те саме, але «можливо». «Можливо» ми, як і сайт, вважаємо відключенням.

use crate::model::{is_group, normalize, DaySchedule, Interval};
use crate::{Error, Result};
use chrono::{DateTime, NaiveDateTime};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

const KEY: &str = "DisconSchedule.fact";

#[derive(Deserialize)]
struct RawFact {
    /// unix-час початку доби → черга → година ("1".."24") → код.
    data: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>,
    update: Option<String>,
}

/// Підрядок `{ … }` (з урахуванням рядків JSON і екранування), що починається з першої `{` у `s`.
fn balanced_object(s: &str) -> Option<&str> {
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for (i, c) in s.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(&s[..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Знаходить об'єкт у присвоєнні `DisconSchedule.fact = {…}` (а не в `DisconSchedule.fact.data` чи `==`).
fn extract_fact(html: &str) -> Option<&str> {
    let mut from = 0;
    while let Some(pos) = html[from..].find(KEY) {
        let after = from + pos + KEY.len();
        if let Some(rest) = html[after..].trim_start().strip_prefix('=') {
            if !rest.starts_with('=') {
                let rest = rest.trim_start();
                if rest.starts_with('{') {
                    return balanced_object(rest);
                }
            }
        }
        from = after;
    }
    None
}

/// Проміжок відключення в межах години, що починається з хвилини `s`.
fn cell(s: u16, code: &str) -> Result<Option<Interval>> {
    let (a, b) = match code {
        "yes" => return Ok(None),
        "no" | "maybe" => (s, s + 60),
        "first" | "mfirst" => (s, s + 30),
        "second" | "msecond" => (s + 30, s + 60),
        other => return Err(Error::Parse(format!("невідомий код ДТЕК «{other}»"))),
    };
    Ok(Some(Interval { start: a, end: b }))
}

pub(crate) fn parse_fact(json: &str) -> Result<Vec<DaySchedule>> {
    let raw: RawFact = serde_json::from_str(json).map_err(|e| Error::Parse(format!("графік ДТЕК: {e}")))?;
    let updated_at = raw.update.as_deref().and_then(|u| NaiveDateTime::parse_from_str(u.trim(), "%d.%m.%Y %H:%M").ok());
    let mut days = Vec::new();
    for (ts, groups) in raw.data {
        let secs: i64 = ts.parse().map_err(|_| Error::Parse(format!("час доби «{ts}»")))?;
        let date = DateTime::from_timestamp(secs, 0)
            .ok_or_else(|| Error::Parse(format!("час доби «{ts}»")))?
            .with_timezone(&chrono_tz::Europe::Kyiv)
            .date_naive();
        let mut map = BTreeMap::new();
        for (name, hours) in groups {
            let group = name.strip_prefix("GPV").unwrap_or(&name).to_string();
            if !is_group(&group) {
                continue;
            }
            let mut iv = Vec::new();
            for (h, code) in hours {
                let hour = h
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (1..=24).contains(n))
                    .ok_or_else(|| Error::Parse(format!("година «{h}»")))?;
                if let Some(i) = cell((hour - 1) * 60, &code)? {
                    iv.push(i);
                }
            }
            map.insert(group, normalize(iv));
        }
        if !map.is_empty() {
            days.push(DaySchedule { date, updated_at, groups: map });
        }
    }
    if days.is_empty() {
        return Err(Error::Empty);
    }
    days.sort_by_key(|d| d.date);
    Ok(days)
}

/// Розбирає HTML сторінки відключень ДТЕК.
pub fn parse_page(html: &str) -> Result<Vec<DaySchedule>> {
    let Some(json) = extract_fact(html) else {
        if emergency_notice(html) {
            return Err(Error::Config(
                "ДТЕК зараз не публікує графік: діють екстрені відключення, графіки не діють. Він з'явиться тут, щойно його опублікують.".into(),
            ));
        }
        return Err(Error::Parse("на сторінці ДТЕК немає графіка (її верстку змінено або доступ обмежено)".into()));
    };
    parse_fact(json)
}

/// Чи сказано на сторінці, що діють екстрені відключення й графіки не застосовуються
/// («За наказом НЕК Укренерго введені екстрені відключення… Графіки відключень при цьому не діють»).
fn emergency_notice(html: &str) -> bool {
    let tag = regex::Regex::new(r"(?s)<[^>]*>").unwrap();
    let text = tag.replace_all(html, " ").replace("&nbsp;", " ").replace('\u{a0}', " ").to_lowercase();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text.contains("графіки відключень при цьому не діють")
}

#[derive(Clone)]
pub struct DtekClient {
    http: reqwest::Client,
}

impl DtekClient {
    pub fn new() -> Result<Self> {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::ACCEPT,
            reqwest::header::HeaderValue::from_static("text/html,application/xhtml+xml;q=0.9,*/*;q=0.8"),
        );
        headers.insert(
            reqwest::header::ACCEPT_LANGUAGE,
            reqwest::header::HeaderValue::from_static("uk-UA,uk;q=0.9,en;q=0.5"),
        );
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self { http })
    }

    /// Завантажує сторінку регіону (наприклад, `https://www.dtek-oem.com.ua/ua/shutdowns`) і розбирає графік.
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

    #[test]
    fn emergency_page_gives_clear_message() {
        let html = "<html><body><div class=\"note\">Шановні клієнти! За наказом НЕК Укренерго введені екстрені відключення електроенергії. \
            Графіки&nbsp;відключень при цьому <b>не діють</b>.</div></body></html>";
        match parse_page(html) {
            Err(Error::Config(m)) => assert!(m.contains("екстрені відключення")),
            other => panic!("очікувалась Config, а не {other:?}"),
        }
        // без згадки про екстрені відключення лишається загальна помилка розбору
        assert!(matches!(parse_page("<html>порожньо</html>"), Err(Error::Parse(_))));
    }

    /// Справжній фрагмент даних сторінки (дві черги Київської області, 13.12.2026), решта сторінки скорочена.
    const PAGE: &str = r#"<html><script>
DisconSchedule.preset = {"time_zone":{"1":["00-01","00:00","01:00"]}}
DisconSchedule.fact = {"data":{"1797112800":{"GPV1.1":{"1":"yes","2":"no","3":"no","4":"no","5":"no","6":"first","7":"yes","8":"yes","9":"yes","10":"yes","11":"yes","12":"yes","13":"no","14":"no","15":"no","16":"no","17":"no","18":"no","19":"first","20":"yes","21":"yes","22":"yes","23":"yes","24":"second"},"GPV1.2":{"1":"yes","2":"no","3":"no","4":"no","5":"no","6":"first","7":"yes","8":"yes","9":"yes","10":"yes","11":"yes","12":"yes","13":"yes","14":"no","15":"no","16":"no","17":"no","18":"no","19":"first","20":"yes","21":"yes","22":"yes","23":"yes","24":"second"}}},"update":"12.12.2026 23:25","today":1797112800}
DisconSchedule.currentWeekDayIndex = 7
if (DisconSchedule.fact.data[key] == undefined) { }
</script></html>"#;

    #[test]
    fn real_page_fragment_becomes_intervals() {
        let days = parse_page(PAGE).unwrap();
        assert_eq!(days.len(), 1);
        // 1797112800 = 2026-12-12 22:00 UTC = 13.12 00:00 за Києвом
        assert_eq!(days[0].date.to_string(), "2026-12-13");
        assert_eq!(days[0].updated_at.unwrap().to_string(), "2026-12-12 23:25:00");
        // «first» у годині 6 (05:00–06:00) = 05:00–05:30; «second» у годині 24 = 23:30–24:00
        assert_eq!(days[0].groups["1.1"], vec![iv(60, 330), iv(720, 1110), iv(1410, 1440)]);
        assert_eq!(days[0].groups["1.2"], vec![iv(60, 330), iv(780, 1110), iv(1410, 1440)]);
    }

    #[test]
    fn half_hour_codes_and_maybe() {
        let j = r#"{"data":{"1797112800":{"GPV2.1":{"1":"second","2":"first","3":"mfirst","4":"msecond","5":"maybe","6":"yes"}}}}"#;
        let d = parse_fact(j).unwrap();
        // 00:30–01:00, 01:00–01:30, 02:00–02:30, 03:30–04:00, 04:00–05:00
        assert_eq!(d[0].groups["2.1"], vec![iv(30, 90), iv(120, 150), iv(210, 300)]);
        assert!(d[0].updated_at.is_none());
    }

    #[test]
    fn dnipro_style_groups_and_two_days() {
        let j = r#"{"data":{"1797199200":{"GPV10.1":{"1":"no"}},"1797112800":{"GPV1.1":{"1":"yes"},"GPV18.1":{"24":"no"}}}}"#;
        let d = parse_fact(j).unwrap();
        assert_eq!(d.len(), 2);
        assert!(d[0].date < d[1].date); // відсортовано за датою
        assert_eq!(d[0].groups.keys().collect::<Vec<_>>(), vec!["1.1", "18.1"]);
        assert_eq!(d[1].groups["10.1"], vec![iv(0, 60)]);
    }

    #[test]
    fn kyiv_city_has_sixty_groups() {
        // ДТЕК КЕМ: GPV1.1 … GPV60.1, лише коди yes/no/first/second
        let groups: Vec<String> = (1..=60).map(|n| format!("\"GPV{n}.1\":{{\"1\":\"no\",\"2\":\"first\",\"3\":\"yes\"}}")).collect();
        let j = format!(r#"{{"data":{{"1797112800":{{{}}}}},"update":"15.12.2026 07:14"}}"#, groups.join(","));
        let d = parse_fact(&j).unwrap();
        assert_eq!(d[0].groups.len(), 60);
        assert_eq!(d[0].groups["60.1"], vec![iv(0, 90)]);
        assert_eq!(d[0].updated_at.unwrap().to_string(), "2026-12-15 07:14:00");
    }

    #[test]
    fn extraction_skips_non_assignments() {
        // згадка в умові та у читанні поля не мають збивати пошук
        let html = r#"x DisconSchedule.fact.data[1] y; if (DisconSchedule.fact == null) {} DisconSchedule.fact = {"data":{"1797112800":{"GPV1.1":{"1":"no"}}},"s":"}{\"}"}"#;
        assert_eq!(parse_page(html).unwrap()[0].groups["1.1"], vec![iv(0, 60)]);
    }

    #[test]
    fn errors_are_loud() {
        assert!(matches!(parse_page("<html>blocked</html>"), Err(Error::Parse(_))));
        assert!(matches!(parse_fact(r#"{"data":{}}"#), Err(Error::Empty)));
        assert!(parse_fact(r#"{"data":{"1797112800":{"GPV1.1":{"1":"zzz"}}}}"#).is_err());
        assert!(parse_fact(r#"{"data":{"1797112800":{"GPV1.1":{"25":"no"}}}}"#).is_err());
        assert!(parse_fact(r#"{"data":{"abc":{"GPV1.1":{"1":"no"}}}}"#).is_err());
        assert!(parse_page(r#"DisconSchedule.fact = {"data":{"1"#).is_err()); // обірваний JSON
    }
}
