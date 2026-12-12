//! Клієнт API Тернопільобленерго (сайт poweron.toe.com.ua → api-poweron.toe.com.ua).
//!
//! * `pw_cities`, `pw_streets` — населені пункти та вулиці (API Platform, як і у Львівобленерго)
//! * `pw-accounts/building-names` — будинки вулиці + група (`chergGpv`, напр. "3.2" або "6.1#Пд")
//! * `a_gpv_g` — графік для групи. Сайт додає до запиту адресу споживача (`time` та заголовок
//!   `X-debug-key`), без неї API віддає порожню відповідь, тож графік можна отримати лише за адресою.
//!
//! Графік — півгодинні слоти доби: "0" — електроенергія є, "1" — немає, "10" — час на
//! перемикання (можлива відсутність електроенергії). Слоти "1" та "10" ми вважаємо відключенням.

use crate::api::{aggregate_buildings, cities_from_json, parse_collection, streets_from_json, Building, City, RawAccount, Street};
use crate::model::{normalize, DaySchedule, Interval};
use crate::{now_kyiv, Error, Result};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration as StdDuration;

const API: &str = "https://api-poweron.toe.com.ua/api";
const SLOT_MIN: u16 = 30;

#[derive(Deserialize)]
struct RawGraph {
    #[serde(rename = "dateCreate")]
    date_create: Option<String>,
    #[serde(rename = "dateGraph")]
    date_graph: String,
    /// Об'єкт `{група: {times: {"00:00": "0", ...}}}`; для порожнього дня сервер може віддати `[]`.
    #[serde(rename = "dataJson", default)]
    data_json: serde_json::Value,
}

#[derive(Deserialize)]
struct RawBuildingNames {
    #[serde(rename = "buildingNames", default)]
    building_names: Vec<RawAccount>,
}

/// Standard base64 (для заголовка `X-debug-key`, який надсилає й сам сайт).
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn hm_to_min(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.trim().parse::<u16>().ok()?, m.trim().parse::<u16>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Півгодинні слоти → проміжки відключень (суміжні зливаються).
fn slots_to_intervals(times: &serde_json::Map<String, serde_json::Value>) -> Result<Vec<Interval>> {
    let mut out = Vec::new();
    for (k, v) in times {
        let start = hm_to_min(k).ok_or_else(|| Error::Parse(format!("незрозумілий час слота «{k}»")))?;
        let code = match v {
            serde_json::Value::String(s) => s.trim().to_string(),
            serde_json::Value::Number(n) => n.to_string(),
            other => return Err(Error::Parse(format!("незрозуміле значення слота {k}: {other}"))),
        };
        match code.as_str() {
            "0" => {}
            "1" | "10" => out.push(Interval { start, end: (start + SLOT_MIN).min(1440) }),
            other => return Err(Error::Parse(format!("невідомий код слота {k}: «{other}»"))),
        }
    }
    Ok(normalize(out))
}

/// Розбирає відповідь `a_gpv_g` для однієї групи. Дні, де для групи немає запису, пропускаються.
pub(crate) fn parse_graphs(json: &str, group: &str) -> Result<Vec<DaySchedule>> {
    let mut best: BTreeMap<NaiveDate, DaySchedule> = BTreeMap::new();
    for g in parse_collection::<RawGraph>(json)? {
        let date = DateTime::parse_from_rfc3339(&g.date_graph)
            .map_err(|e| Error::Parse(format!("дата графіка «{}»: {e}", g.date_graph)))?
            .date_naive();
        let Some(times) = g.data_json.get(group).and_then(|d| d.get("times")).and_then(|t| t.as_object()) else {
            continue;
        };
        let updated_at: Option<NaiveDateTime> = g
            .date_create
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&chrono_tz::Europe::Kyiv).naive_local());
        let day = DaySchedule {
            date,
            updated_at,
            groups: BTreeMap::from([(group.to_string(), slots_to_intervals(times)?)]),
        };
        // для однієї дати може бути кілька версій — беремо найсвіжішу
        match best.get(&date) {
            Some(old) if old.updated_at >= day.updated_at => {}
            _ => {
                best.insert(date, day);
            }
        }
    }
    if best.is_empty() {
        return Err(Error::Empty);
    }
    Ok(best.into_values().collect())
}

pub(crate) fn parse_building_names(json: &str) -> Result<Vec<Building>> {
    let r: RawBuildingNames =
        serde_json::from_str(json).map_err(|e| Error::Parse(format!("неочікувана відповідь сервера ({e})")))?;
    Ok(aggregate_buildings(r.building_names))
}

#[derive(Clone)]
pub struct ToeClient {
    http: reqwest::Client,
    api: String,
}

impl ToeClient {
    pub fn new() -> Result<Self> {
        Self::with_base(API)
    }

    pub fn with_base(api: &str) -> Result<Self> {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::ACCEPT,
            reqwest::header::HeaderValue::from_static("application/ld+json, application/json;q=0.9, */*;q=0.8"),
        );
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(StdDuration::from_secs(20))
            .build()?;
        Ok(Self { http, api: api.into() })
    }

    async fn get_text(&self, req: reqwest::RequestBuilder) -> Result<String> {
        Ok(req.send().await?.error_for_status()?.text().await?)
    }

    pub async fn cities(&self) -> Result<Vec<City>> {
        let txt = self.get_text(self.http.get(format!("{}/pw_cities?pagination=false", self.api))).await?;
        cities_from_json(&txt)
    }

    pub async fn streets(&self, city_id: i64) -> Result<Vec<Street>> {
        let txt = self
            .get_text(self.http.get(format!("{}/pw_streets?pagination=false&city.id={}", self.api, city_id)))
            .await?;
        streets_from_json(&txt)
    }

    pub async fn buildings(&self, city_id: i64, street_id: i64) -> Result<Vec<Building>> {
        let txt = self
            .get_text(
                self.http
                    .get(format!("{}/pw-accounts/building-names?cityId={}&streetId={}", self.api, city_id, street_id)),
            )
            .await?;
        parse_building_names(&txt)
    }

    /// Графік для групи будинку на вчора-сьогодні-завтра (те, що показує сайт).
    pub async fn schedules(&self, city_id: i64, street_id: i64, building: &str, group: &str) -> Result<Vec<DaySchedule>> {
        let today = now_kyiv().date();
        let after = format!("{}T12:00:00+00:00", today - Duration::days(1));
        let before = format!("{}T00:00:00+00:00", today + Duration::days(1));
        let key = format!("{city_id}/{street_id}/{building}");
        let time = key.replace('/', "");
        let req = self
            .http
            .get(format!("{}/a_gpv_g", self.api))
            .query(&[("before", before.as_str()), ("after", after.as_str()), ("group[]", group), ("time", time.as_str())])
            .header("X-debug-key", base64(key.as_bytes()));
        parse_graphs(&self.get_text(req).await?, group)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"@context":"/api/contexts/ActualGpvGraph","hydra:member":[{"@id":"/api/actual_gpv_graphs/70",
      "id":70,"dateCreate":"2026-12-12T22:51:09Z","dateGraph":"2026-12-13T00:00:00Z","dataJson":{"6.1#Пд":{"times":{
      "00:00":"0","00:30":"0","05:00":"0","05:30":"10","06:00":"1","06:30":"1","07:00":"1","07:30":"1","08:00":"1",
      "08:30":"1","09:00":"1","09:30":"10","10:00":"0","14:00":"0","14:30":"10","15:00":"1","15:30":"1","16:00":"1",
      "16:30":"1","17:00":"1","17:30":"1","18:00":"10","18:30":"0","23:30":"0"}}}}],"hydra:totalItems":1}"#;

    fn iv(s: u16, e: u16) -> Interval {
        Interval { start: s, end: e }
    }

    #[test]
    fn base64_known_values() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64("22123/41269/1".as_bytes()), "MjIxMjMvNDEyNjkvMQ==");
    }

    #[test]
    fn slots_become_intervals_including_switch_slots() {
        let days = parse_graphs(SAMPLE, "6.1#Пд").unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date.to_string(), "2026-12-13");
        // перемикання (10) + відключення (1) + перемикання (10): 05:30–10:00 та 14:30–18:30
        assert_eq!(days[0].groups["6.1#Пд"], vec![iv(330, 600), iv(870, 1110)]);
        // 22:51 UTC = 00:51 за Києвом наступного дня
        assert_eq!(days[0].updated_at.unwrap().to_string(), "2026-12-13 00:51:09");
    }

    #[test]
    fn midnight_slot_ends_at_24() {
        let m = serde_json::json!({"23:00":"0","23:30":"1"});
        assert_eq!(slots_to_intervals(m.as_object().unwrap()).unwrap(), vec![iv(1410, 1440)]);
    }

    #[test]
    fn missing_group_or_empty_answer_is_error_unknown_code_is_loud() {
        assert!(matches!(parse_graphs(SAMPLE, "1.1"), Err(Error::Empty)));
        assert!(matches!(parse_graphs(r#"{"hydra:member":[]}"#, "1.1"), Err(Error::Empty)));
        let bad = r#"{"hydra:member":[{"dateGraph":"2026-12-13T00:00:00Z","dataJson":{"1.1":{"times":{"00:00":"7"}}}}]}"#;
        assert!(parse_graphs(bad, "1.1").is_err());
        let empty_arr = r#"{"hydra:member":[{"dateGraph":"2026-12-13T00:00:00Z","dataJson":[]}]}"#;
        assert!(matches!(parse_graphs(empty_arr, "1.1"), Err(Error::Empty)));
    }

    #[test]
    fn newest_version_of_a_day_wins() {
        let j = r#"{"hydra:member":[
          {"dateCreate":"2026-12-12T10:00:00Z","dateGraph":"2026-12-13T00:00:00Z","dataJson":{"1.1":{"times":{"00:00":"1"}}}},
          {"dateCreate":"2026-12-12T20:00:00Z","dateGraph":"2026-12-13T00:00:00Z","dataJson":{"1.1":{"times":{"01:00":"1"}}}}]}"#;
        let d = parse_graphs(j, "1.1").unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].groups["1.1"], vec![iv(60, 90)]);
    }

    #[test]
    fn building_names_response() {
        let j = r#"{"filters":{"cityId":95},"buildingNames":[
          {"id":1,"buildingName":"10","chergGpv":"3.2"},{"id":2,"buildingName":"2","chergGpv":"6.1#Пд"},
          {"id":3,"buildingName":"5","chergGpv":"Не входить"}]}"#;
        let b = parse_building_names(j).unwrap();
        assert_eq!(b.iter().map(|x| (x.name.as_str(), x.group.as_str())).collect::<Vec<_>>(), vec![("2", "6.1#Пд"), ("10", "3.2")]);
    }
}
