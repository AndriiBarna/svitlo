//! Клієнт відкритого API Львівобленерго (те саме, що використовує сайт poweron.loe.lviv.ua).
//!
//! * `power-api.loe.lviv.ua/api/pw_cities|pw_streets|pw_accounts` — населені пункти, вулиці, будинки + група (`chergGpv`)
//! * `api.loe.lviv.ua/api/menus?type=photo-grafic` — текстовий графік (`Today` / `Tomorrow`, поле `rawHtml`)

use crate::model::{is_group, DaySchedule};
use crate::parse::parse_day;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

const POWER_API: &str = "https://power-api.loe.lviv.ua/api";
const LOE_API: &str = "https://api.loe.lviv.ua/api";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct City {
    pub id: i64,
    pub name: String,
    /// Територіальна громада (щоб відрізняти однойменні села).
    pub otg: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Street {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Building {
    pub name: String,
    /// Група погодинних відключень, напр. "3.1".
    pub group: String,
    /// Для цього номера в API є кілька записів з різними групами (взято найчастішу).
    pub ambiguous: bool,
}

/// API Platform віддає або JSON-LD (`{"hydra:member": [...]}`), або простий масив —
/// залежно від заголовка Accept. Розуміємо обидва формати.
#[derive(Deserialize)]
#[serde(untagged)]
enum Collection<T> {
    Plain(Vec<T>),
    Hydra {
        #[serde(rename = "hydra:member")]
        member: Vec<T>,
    },
}

impl<T> Collection<T> {
    fn into_vec(self) -> Vec<T> {
        match self {
            Collection::Plain(v) => v,
            Collection::Hydra { member } => member,
        }
    }
}

pub(crate) fn parse_collection<T: serde::de::DeserializeOwned>(json: &str) -> Result<Vec<T>> {
    serde_json::from_str::<Collection<T>>(json)
        .map(Collection::into_vec)
        .map_err(|e| Error::Parse(format!("неочікувана відповідь сервера ({e}); початок: {}", head(json))))
}

fn head(s: &str) -> String {
    s.chars().take(120).collect()
}

#[derive(Deserialize, Debug)]
pub(crate) struct RawCity {
    id: i64,
    name: String,
    otg: Option<RawOtg>,
}
#[derive(Deserialize, Debug)]
struct RawOtg {
    name: String,
}
#[derive(Deserialize, Debug)]
pub(crate) struct RawStreet {
    id: i64,
    name: String,
}
#[derive(Deserialize, Debug)]
pub(crate) struct RawAccount {
    #[serde(rename = "buildingName")]
    pub(crate) building_name: String,
    #[serde(rename = "chergGpv")]
    pub(crate) cherg_gpv: Option<String>,
}
#[derive(Deserialize, Debug)]
struct RawMenu {
    #[serde(rename = "menuItems", default)]
    menu_items: Vec<RawMenuItem>,
}
#[derive(Deserialize, Debug)]
struct RawMenuItem {
    name: String,
    #[serde(rename = "rawHtml")]
    raw_html: Option<String>,
}

pub(crate) fn cities_from_json(json: &str) -> Result<Vec<City>> {
    let mut v: Vec<City> = parse_collection::<RawCity>(json)?
        .into_iter()
        // у даних ТОЕ є сотні записів без назви (лише громада, майже без вулиць) — для вибору вони марні
        .filter(|c| !c.name.trim().is_empty())
        .map(|c| City { id: c.id, name: c.name.trim().to_string(), otg: c.otg.map(|o| o.name).unwrap_or_default() })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name).then(a.otg.cmp(&b.otg)));
    Ok(v)
}

pub(crate) fn streets_from_json(json: &str) -> Result<Vec<Street>> {
    let mut v: Vec<Street> =
        parse_collection::<RawStreet>(json)?.into_iter().map(|s| Street { id: s.id, name: s.name }).collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(v)
}

/// Ключ природного сортування номерів будинків: "2" < "10" < "11-А".
fn building_sort_key(name: &str) -> (u64, String) {
    let digits: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
    (digits.parse().unwrap_or(u64::MAX), name.to_string())
}

pub(crate) fn aggregate_buildings(accounts: Vec<RawAccount>) -> Vec<Building> {
    let mut by_name: HashMap<String, HashMap<String, usize>> = HashMap::new();
    for a in accounts {
        let Some(g) = a.cherg_gpv.map(|g| g.trim().to_string()).filter(|g| is_group(g)) else {
            continue;
        };
        *by_name.entry(a.building_name.trim().to_string()).or_default().entry(g).or_default() += 1;
    }
    let mut out: Vec<Building> = by_name
        .into_iter()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, groups)| {
            let ambiguous = groups.len() > 1;
            let (group, _) = groups
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .expect("non-empty");
            Building { name, group, ambiguous }
        })
        .collect();
    out.sort_by_key(|b| building_sort_key(&b.name));
    out
}

pub(crate) fn parse_menu_response(json: &str) -> Result<Vec<DaySchedule>> {
    let menu = parse_collection::<RawMenu>(json)?.into_iter().next().ok_or(Error::Empty)?;
    let mut days = Vec::new();
    for item in menu.menu_items {
        if !(item.name.eq_ignore_ascii_case("today") || item.name.eq_ignore_ascii_case("tomorrow")) {
            continue; // Arhiv тощо
        }
        if let Some(d) = parse_day(item.raw_html.as_deref().unwrap_or(""))? {
            days.push(d);
        }
    }
    if days.is_empty() {
        return Err(Error::Empty);
    }
    days.sort_by_key(|d| d.date);
    Ok(days)
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    power_api: String,
    loe_api: String,
}

impl Client {
    pub fn new() -> Result<Self> {
        Self::with_base(POWER_API, LOE_API)
    }

    pub fn with_base(power_api: &str, loe_api: &str) -> Result<Self> {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::ACCEPT,
            reqwest::header::HeaderValue::from_static("application/ld+json, application/json;q=0.9, */*;q=0.8"),
        );
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(Duration::from_secs(20))
            .build()?;
        Ok(Self { http, power_api: power_api.into(), loe_api: loe_api.into() })
    }

    async fn get_text(&self, url: &str) -> Result<String> {
        Ok(self.http.get(url).send().await?.error_for_status()?.text().await?)
    }

    pub async fn cities(&self) -> Result<Vec<City>> {
        let txt = self.get_text(&format!("{}/pw_cities?pagination=false", self.power_api)).await?;
        cities_from_json(&txt)
    }

    pub async fn streets(&self, city_id: i64) -> Result<Vec<Street>> {
        let txt = self
            .get_text(&format!("{}/pw_streets?pagination=false&city.id={}", self.power_api, city_id))
            .await?;
        streets_from_json(&txt)
    }

    pub async fn buildings(&self, city_id: i64, street_id: i64) -> Result<Vec<Building>> {
        let txt = self
            .get_text(&format!(
                "{}/pw_accounts?pagination=false&city.id={}&street.id={}",
                self.power_api, city_id, street_id
            ))
            .await?;
        Ok(aggregate_buildings(parse_collection::<RawAccount>(&txt)?))
    }

    /// Графіки на сьогодні та (якщо опублікований) завтра.
    pub async fn schedules(&self) -> Result<Vec<DaySchedule>> {
        let txt = self
            .get_text(&format!("{}/menus?page=1&type=photo-grafic&jsonld=1", self.loe_api))
            .await?;
        parse_menu_response(&txt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buildings_from_real_sample_shape() {
        let json = r#"{"hydra:member":[
          {"id":1581,"buildingName":"11-А","chergGpv":"3.1","chergGav":"4"},
          {"id":4078,"buildingName":"27","chergGpv":"3.1"},
          {"id":4826,"buildingName":"27","chergGpv":"3.1"},
          {"id":5000,"buildingName":"9","chergGpv":"3.2"},
          {"id":5001,"buildingName":"9","chergGpv":"3.2"},
          {"id":5002,"buildingName":"9","chergGpv":"4.1"},
          {"id":5003,"buildingName":"2","chergGpv":"Не входить"},
          {"id":5004,"buildingName":"3","chergGpv":null}
        ]}"#;
        let b = aggregate_buildings(parse_collection::<RawAccount>(json).unwrap());
        let names: Vec<_> = b.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, vec!["9", "11-А", "27"]); // природне сортування, сміття відкинуто
        assert_eq!(b[0].group, "3.2");
        assert!(b[0].ambiguous);
        assert!(!b[2].ambiguous);
    }

    #[test]
    fn menu_response_picks_today_and_tomorrow_only() {
        let today = crate::parse::FIXTURE_TODAY.replace('"', "\\\"").replace('\n', "\\n");
        let json = format!(
            r#"{{"hydra:member":[{{"menuItems":[
              {{"name":"Today","rawHtml":"{today}"}},
              {{"name":"Arhiv"}},
              {{"name":"Tomorrow","rawHtml":""}}
            ]}}]}}"#
        );
        let days = parse_menu_response(&json).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].groups.len(), 12);
    }

    #[test]
    fn menu_response_errors_are_loud() {
        assert!(parse_menu_response("{}").is_err());
        assert!(parse_menu_response(r#"{"hydra:member":[]}"#).is_err());
        assert!(parse_menu_response(r#"{"hydra:member":[{"menuItems":[{"name":"Today","rawHtml":""}]}]}"#).is_err());
        assert!(parse_menu_response(
            r#"{"hydra:member":[{"menuItems":[{"name":"Today","rawHtml":"<p>нова верстка</p>"}]}]}"#
        )
        .is_err());
    }

    #[test]
    fn collections_accept_both_hydra_and_plain_array() {
        let hydra = r#"{"@context":"/api/contexts/PwCity","hydra:totalItems":2,"hydra:member":[
            {"@id":"/api/pw_cities/1","id":1,"name":"Броди","codeOtg":"X","otg":{"@id":"/api/pw_otgs/9","name":"Бродівська"}},
            {"id":693,"name":"Львів","otg":null}]}"#;
        let plain = r#"[{"id":1,"name":"Броди","otg":{"name":"Бродівська"}},{"id":693,"name":"Львів"}]"#;
        for json in [hydra, plain] {
            let v = parse_collection::<RawCity>(json).unwrap();
            assert_eq!(v.len(), 2);
            assert_eq!(v[0].name, "Броди");
            assert_eq!(v[0].otg.as_ref().map(|o| o.name.as_str()), Some("Бродівська"));
            assert_eq!(v[1].id, 693);
        }
        let e = parse_collection::<RawCity>("<html>blocked</html>").unwrap_err().to_string();
        assert!(e.contains("<html>"), "{e}");
    }

    #[test]
    fn plain_menu_response_also_works() {
        let today = crate::parse::FIXTURE_TODAY.replace('"', "\\\"").replace('\n', "\\n");
        let json = format!(r#"[{{"menuItems":[{{"name":"Today","rawHtml":"{today}"}}]}}]"#);
        assert_eq!(parse_menu_response(&json).unwrap().len(), 1);
    }

    #[test]
    fn group_validation() {
        assert!(is_group("3.1"));
        assert!(!is_group("Не входить"));
        assert!(!is_group("6 (48.6Гц)"));
        assert!(!is_group("3."));
        assert!(!is_group("3.1.2"));
        assert!(is_group("6.1#Пд")); // Тернопільщина
        assert!(!is_group("6.1#"));
        assert!(!is_group("#Пд"));
    }

    #[test]
    fn cities_without_name_are_dropped() {
        let j = r#"[{"id":1,"name":"","otg":{"name":"Гусятинська"}},{"id":2,"name":" ","otg":null},{"id":3,"name":" Буданів ","otg":{"name":"Білобожницька"}}]"#;
        let v = cities_from_json(j).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].id, v[0].name.as_str(), v[0].otg.as_str()), (3, "Буданів", "Білобожницька"));
    }
}
