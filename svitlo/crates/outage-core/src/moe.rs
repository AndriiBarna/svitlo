//! Графіки відключень Миколаївобленерго (`https://off.energy.mk.ua`).
//!
//! Сайт — односторінковий застосунок, що бере дані з JSON-API (адреса не потрібна):
//! * `/api/schedule/time-series` — 48 піввгодинних слотів доби: `{"id":1,"start":"00:00:00","end":"00:30:00"}`;
//! * `/api/outage-queue/by-type/3` — підчерги: `{"id":14,"name":"1.1"}` (інші типи — черги та ГАВ, нам не потрібні);
//! * `/api/v2/schedule/active` — графіки на сьогодні й завтра: `{"from":"2026-12-28T22:00:00.000000Z", "series":[
//!   {"time_series_id":18,"outage_queue_id":20,"type":"OFF","updated_at":"…Z"}, …]}`. `from` — початок київської доби в UTC.
//!
//! Типи: `OFF` — прогнозоване відключення, `PROBABLY_OFF` — жовті піввгодини навколо нього (час
//! перемикання підчерги), `SURE_OFF` — поточне відключення, `POSSIBLE_OUTAGE` — фон «відключення можливе
//! за збільшення обсягів». Перші три разом дають ті самі двогодинні вікна, що компанія пише в новинах
//! («1.1 — 16:00–18:00»), тож це й вважаємо відключенням; `POSSIBLE_OUTAGE` ігноруємо.

use crate::model::{is_group, normalize, DaySchedule, Interval, DEFAULT_GROUPS};
use crate::{Error, Result};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

#[derive(Deserialize)]
pub struct Slot {
    pub id: u32,
    pub start: String,
    pub end: String,
}

#[derive(Deserialize)]
pub struct Queue {
    pub id: u32,
    pub name: String,
}

#[derive(Deserialize)]
pub struct Series {
    pub time_series_id: u32,
    pub outage_queue_id: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub updated_at: Option<String>,
}

#[derive(Deserialize)]
pub struct Sched {
    pub from: String,
    pub series: Vec<Series>,
}

fn kyiv(t: DateTime<Utc>) -> NaiveDateTime {
    t.with_timezone(&chrono_tz::Europe::Kyiv).naive_local()
}

fn utc(s: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| Error::Parse(format!("час «{s}»: {e}")))
}

/// "08:30:00" -> 510.
fn hm(s: &str) -> Option<u16> {
    let mut it = s.split(':');
    let (h, m): (u16, u16) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    (h <= 24 && m < 60).then_some(h * 60 + m)
}

fn is_outage(kind: &str) -> bool {
    matches!(kind, "OFF" | "PROBABLY_OFF" | "SURE_OFF")
}

/// Збирає графік по добах із трьох відповідей API.
pub fn build(slots: &[Slot], queues: &[Queue], scheds: &[Sched]) -> Result<Vec<DaySchedule>> {
    let mut span: HashMap<u32, Interval> = HashMap::new();
    for s in slots {
        let (Some(a), Some(b)) = (hm(&s.start), hm(&s.end)) else {
            return Err(Error::Parse(format!("слот {} «{}–{}»", s.id, s.start, s.end)));
        };
        // останній слот закінчується о "00:00:00" — це кінець доби
        let b = if b <= a { 1440 } else { b };
        span.insert(s.id, Interval { start: a, end: b });
    }
    let names: HashMap<u32, &str> = queues.iter().filter(|q| is_group(&q.name)).map(|q| (q.id, q.name.as_str())).collect();
    if span.is_empty() || names.is_empty() {
        return Err(Error::Empty);
    }

    let mut days: BTreeMap<chrono::NaiveDate, DaySchedule> = BTreeMap::new();
    for sc in scheds {
        let date = kyiv(utc(&sc.from)?).date();
        let mut groups: BTreeMap<String, Vec<Interval>> = DEFAULT_GROUPS.iter().map(|g| (g.to_string(), Vec::new())).collect();
        let mut updated: Option<DateTime<Utc>> = None;
        for x in &sc.series {
            if let Some(u) = x.updated_at.as_deref().and_then(|u| utc(u).ok()) {
                updated = Some(updated.map_or(u, |o| o.max(u)));
            }
            if !is_outage(&x.kind) {
                continue;
            }
            let (Some(name), Some(iv)) = (names.get(&x.outage_queue_id), span.get(&x.time_series_id)) else { continue };
            groups.entry((*name).to_string()).or_default().push(*iv);
        }
        for v in groups.values_mut() {
            *v = normalize(std::mem::take(v));
        }
        days.insert(date, DaySchedule { date, updated_at: updated.map(kyiv), groups });
    }
    if days.is_empty() {
        return Err(Error::Empty);
    }
    Ok(days.into_values().collect())
}

#[derive(Clone)]
pub struct MoeClient {
    http: reqwest::Client,
}

impl MoeClient {
    pub fn new() -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self { http })
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, url: String) -> Result<T> {
        let text = self.http.get(&url).send().await?.error_for_status()?.text().await?;
        serde_json::from_str(&text).map_err(|e| Error::Parse(format!("{url}: {e}")))
    }

    /// `base` — корінь сайту без слеша в кінці, напр. `https://off.energy.mk.ua`.
    pub async fn schedules(&self, base: &str) -> Result<Vec<DaySchedule>> {
        let slots: Vec<Slot> = self.get(format!("{base}/api/schedule/time-series")).await?;
        let queues: Vec<Queue> = self.get(format!("{base}/api/outage-queue/by-type/3")).await?;
        let scheds: Vec<Sched> = self.get(format!("{base}/api/v2/schedule/active")).await?;
        build(&slots, &queues, &scheds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iv(s: u16, e: u16) -> Interval {
        Interval { start: s, end: e }
    }

    /// 48 слотів, як у справжньому API.
    fn slots() -> Vec<Slot> {
        (0..48u32)
            .map(|i| {
                let (a, b) = (i * 30, (i + 1) * 30);
                Slot { id: i + 1, start: format!("{:02}:{:02}:00", a / 60, a % 60), end: format!("{:02}:{:02}:00", (b / 60) % 24, b % 60) }
            })
            .collect()
    }

    fn queues() -> Vec<Queue> {
        // id у справжньому API мають пропуски (18, 23 — не підчерги); тут беремо реальні з 14
        let names = [(14, "1.1"), (15, "1.2"), (16, "2.1"), (17, "2.2"), (19, "3.1"), (20, "3.2"), (21, "4.1"), (22, "4.2"), (24, "5.1"), (25, "5.2"), (26, "6.1"), (27, "6.2"), (1, "1"), (11, "1")];
        names.iter().map(|(id, n)| Queue { id: *id, name: n.to_string() }).collect()
    }

    fn s(slot: u32, queue: u32, kind: &str) -> Series {
        Series { time_series_id: slot, outage_queue_id: queue, kind: kind.into(), updated_at: Some("2026-12-29T20:12:08.000000Z".into()) }
    }

    #[test]
    fn builds_windows_from_off_and_yellow_slots() {
        // 3.2 (id 20): жовті 08:00–08:30 і 09:30–10:00, відключення 08:30–09:30 (слоти 17..20)
        let sc = Sched {
            from: "2026-12-28T22:00:00.000000Z".into(),
            series: vec![
                s(17, 20, "PROBABLY_OFF"),
                s(18, 20, "OFF"),
                s(19, 20, "OFF"),
                s(20, 20, "PROBABLY_OFF"),
                s(30, 20, "POSSIBLE_OUTAGE"), // фон — не відключення
                s(47, 27, "OFF"),
                s(48, 27, "SURE_OFF"), // 23:30–24:00, кінець доби
                s(5, 1, "OFF"),        // це «черга 1», а не підчерга — ігноруємо
                s(5, 999, "OFF"),      // невідома черга
            ],
        };
        let d = build(&slots(), &queues(), &[sc]).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].date.to_string(), "2026-12-29"); // 22:00Z = північ за Києвом
        assert_eq!(d[0].groups["3.2"], vec![iv(480, 600)]);
        assert_eq!(d[0].groups["6.2"], vec![iv(1380, 1440)]);
        assert!(d[0].groups["1.1"].is_empty());
        assert_eq!(d[0].groups.len(), 12);
        assert_eq!(d[0].updated_at.unwrap().to_string(), "2026-12-29 22:12:08");
    }

    #[test]
    fn summer_time_day_boundary() {
        let sc = Sched { from: "2026-07-14T21:00:00.000000Z".into(), series: vec![s(1, 14, "OFF")] };
        let d = build(&slots(), &queues(), &[sc]).unwrap();
        assert_eq!(d[0].date.to_string(), "2026-07-15");
        assert_eq!(d[0].groups["1.1"], vec![iv(0, 30)]);
    }

    #[test]
    fn two_days_sorted_and_errors() {
        let a = Sched { from: "2026-12-29T22:00:00.000000Z".into(), series: vec![] };
        let b = Sched { from: "2026-12-28T22:00:00.000000Z".into(), series: vec![] };
        let d = build(&slots(), &queues(), &[a, b]).unwrap();
        assert_eq!(d.iter().map(|x| x.date.to_string()).collect::<Vec<_>>(), vec!["2026-12-29", "2026-12-30"]);
        assert!(matches!(build(&slots(), &queues(), &[]), Err(Error::Empty)));
        assert!(matches!(build(&[], &queues(), &[]), Err(Error::Empty)));
        let bad = Sched { from: "вчора".into(), series: vec![] };
        assert!(build(&slots(), &queues(), &[bad]).is_err());
    }

    #[test]
    fn parses_real_json_shapes() {
        let slots: Vec<Slot> = serde_json::from_str(r#"[{"id":1,"start":"00:00:00","end":"00:30:00","created_at":null,"updated_at":null}]"#).unwrap();
        let queues: Vec<Queue> = serde_json::from_str(r#"[{"id":14,"name":"1.1","type_id":3,"enabled":0,"created_at":null,"updated_at":"2026-12-29T20:10:44.000000Z","deleted":0}]"#).unwrap();
        let scheds: Vec<Sched> = serde_json::from_str(r#"[{"id":242,"from":"2026-12-28T22:00:00.000000Z","to":"2026-12-29T21:59:00.000000Z","series":[{"id":1,"outage_schedule_id":242,"time_series_id":1,"outage_queue_id":14,"created_at":"2026-12-29T20:12:08.000000Z","updated_at":"2026-12-29T20:12:08.000000Z","type":"SURE_OFF"}]}]"#).unwrap();
        let d = build(&slots, &queues, &scheds).unwrap();
        assert_eq!(d[0].groups["1.1"], vec![iv(0, 30)]);
    }
}
