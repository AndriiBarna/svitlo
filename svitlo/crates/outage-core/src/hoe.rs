//! Графіки відключень Хмельницькобленерго (`https://hoe.com.ua`).
//!
//! Окремої таблиці немає: на кожну добу виходить допис «Прогноз ГПВ на 29 грудня» (`/post/prognoz-gpv-na-29-grudnja.html`).
//! У тексті є повна дата («29.12.2026 р.») і рядки `Підчерга 1.1 – 19:00-22:00; 22:00-24:00.` (години відсутності
//! електроенергії) для 12 підчерг; поруч із датою публікації («28 Гру 2026», без часу). Підчерги, яких у дописі
//! немає, вважаються без відключень. Якщо на одну дату є кілька дописів, береться пізніший за датою публікації,
//! а при рівності — той, що вище в стрічці на головній (свіжіший).

use crate::model::{is_group, normalize, DaySchedule, Interval, DEFAULT_GROUPS};
use crate::{Error, Result};
use chrono::NaiveDate;
use regex::Regex;
use std::collections::BTreeMap;
use std::time::Duration;

const MONTHS: [&str; 12] = ["січ", "лют", "бер", "кві", "тра", "чер", "лип", "сер", "вер", "жов", "лис", "гру"];

/// Розібраний допис з графіком на одну добу.
#[derive(Debug, Clone, PartialEq)]
pub struct Posted {
    pub date: NaiveDate,
    pub published: NaiveDate,
    pub groups: BTreeMap<String, Vec<Interval>>,
}

fn text_of(html: &str) -> String {
    let br = Regex::new(r"(?i)<br\s*/?>|</p>|</h\d>|</div>|</li>").unwrap();
    let tag = Regex::new(r"(?s)<[^>]*>").unwrap();
    let s = br.replace_all(html, "\n");
    let s = tag.replace_all(&s, "");
    s.replace("&nbsp;", " ").replace("&#8211;", "–").replace("&ndash;", "–").replace('\u{a0}', " ")
}

fn hm(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h <= 24 && m < 60 && h * 60 + m <= 1440).then_some(h * 60 + m)
}

fn parse_groups(body: &str) -> Result<BTreeMap<String, Vec<Interval>>> {
    let line = Regex::new(r"(?i)^\s*підчерга\s+(\d+\.\d+)\s*[–—-]\s*(.*?)\s*$").unwrap();
    let range = Regex::new(r"(\d{1,2}:\d{2})\s*[–—-]\s*(\d{1,2}:\d{2})").unwrap();
    let mut out = BTreeMap::new();
    for l in body.lines() {
        let Some(c) = line.captures(l) else { continue };
        if !is_group(&c[1]) {
            continue;
        }
        let rest = c[2].to_lowercase();
        let mut iv = Vec::new();
        for r in range.captures_iter(&c[2]) {
            match (hm(&r[1]), hm(&r[2])) {
                (Some(a), Some(b)) if a < b => iv.push(Interval { start: a, end: b }),
                _ => return Err(Error::Parse(format!("інтервал «{}» у рядку «{}»", &r[0], l.trim()))),
            }
        }
        // рядок без годин — це або «вимкнень немає», або службова примітка; фіксуємо лише перше
        if iv.is_empty() && !(rest.contains("немає") || rest.contains("не заплан") || rest.contains("не передбач")) {
            continue;
        }
        out.insert(c[1].to_string(), normalize(iv));
    }
    Ok(out)
}

/// Розбирає сторінку допису. `None` — це не прогноз ГПВ на конкретну дату (ГОП, новини тощо).
pub fn parse_post(html: &str) -> Result<Option<Posted>> {
    let title_re = Regex::new(r"(?s)<title[^>]*>(.*?)</title>").unwrap();
    let Some(t) = title_re.captures(html) else { return Ok(None) };
    if !text_of(&t[1]).to_uppercase().contains("ГПВ") {
        return Ok(None);
    }
    let Some(start) = Regex::new(r#"class\s*=\s*"post""#).unwrap().find(html) else { return Ok(None) };
    let body = text_of(&html[start.end()..]);
    let Some(d) = Regex::new(r"(\d{2})\.(\d{2})\.(\d{4})\s*р").unwrap().captures(&body) else { return Ok(None) };
    let Some(date) = NaiveDate::from_ymd_opt(d[3].parse().unwrap_or(0), d[2].parse().unwrap_or(0), d[1].parse().unwrap_or(0)) else {
        return Err(Error::Parse(format!("дата «{}» у дописі Хмельницькобленерго", &d[0])));
    };
    let groups = parse_groups(&body)?;
    if groups.is_empty() {
        return Ok(None);
    }
    let pub_re = Regex::new(r"(?s)fa-calendar[^>]*>\s*</i>\s*(\d{1,2})\s+([А-Яа-яІіЇїЄє]+)\s+(\d{4})").unwrap();
    let Some(p) = pub_re.captures(&html[..start.start()]) else {
        return Err(Error::Parse("у дописі Хмельницькобленерго немає дати публікації (верстку змінено?)".into()));
    };
    let month = MONTHS.iter().position(|m| p[2].to_lowercase().starts_with(m));
    let published = month.and_then(|m| NaiveDate::from_ymd_opt(p[3].parse().ok()?, m as u32 + 1, p[1].parse().ok()?));
    let Some(published) = published else { return Err(Error::Parse(format!("дата публікації «{}»", &p[0]))) };
    Ok(Some(Posted { date, published, groups }))
}

/// Посилання на дописи про ГПВ зі сторінки (головної), без повторів, у порядку появи.
pub fn post_links(html: &str) -> Vec<String> {
    let re = Regex::new(r#"href\s*=\s*"(?:https?://(?:www\.)?hoe\.com\.ua)?(/post/[^"?#]*\.html)"#).unwrap();
    let mut out: Vec<String> = Vec::new();
    for c in re.captures_iter(html) {
        let href = c[1].to_string();
        let slug = href.to_lowercase();
        if slug.contains("gpv") && !slug.contains("gop") && !out.contains(&href) {
            out.push(href);
        }
    }
    out
}

/// Для кожної дати лишає пізніший допис (при рівності — той, що йде раніше у вхідному списку).
pub fn merge(posts: Vec<Posted>) -> Result<Vec<DaySchedule>> {
    let mut best: BTreeMap<NaiveDate, Posted> = BTreeMap::new();
    for p in posts {
        if best.get(&p.date).map_or(true, |old| p.published > old.published) {
            best.insert(p.date, p);
        }
    }
    if best.is_empty() {
        return Err(Error::Empty);
    }
    Ok(best
        .into_values()
        .map(|p| {
            let mut groups = p.groups;
            for g in DEFAULT_GROUPS {
                groups.entry(g.to_string()).or_default();
            }
            DaySchedule { date: p.date, updated_at: None, groups }
        })
        .collect())
}

#[derive(Clone)]
pub struct HoeClient {
    http: reqwest::Client,
}

impl HoeClient {
    pub fn new() -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("SvitloTracker/0.1 (+personal outage reminder)")
            .timeout(Duration::from_secs(25))
            .build()?;
        Ok(Self { http })
    }

    async fn get(&self, url: &str) -> Result<String> {
        Ok(self.http.get(url).send().await?.error_for_status()?.text().await?)
    }

    /// `base` — корінь сайту без слеша в кінці, напр. `https://hoe.com.ua`.
    pub async fn schedules(&self, base: &str) -> Result<Vec<DaySchedule>> {
        let mut links = post_links(&self.get(&format!("{base}/")).await?);
        links.truncate(8);
        let mut posts = Vec::new();
        for l in &links {
            let Ok(html) = self.get(&format!("{base}{l}")).await else { continue };
            if let Some(p) = parse_post(&html)? {
                posts.push(p);
            }
        }
        merge(posts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iv(s: u16, e: u16) -> Interval {
        Interval { start: s, end: e }
    }

    /// Розмітка за зразком справжнього допису (28.12.2026): дата публікації в `data-item`, текст у `div.post`.
    fn post(title: &str, published: &str, lead: &str, lines: &[&str]) -> String {
        let body: String = lines.chunks(2).map(|c| format!("<p>{}</p>", c.join("<br />\n"))).collect();
        format!(
            r#"<html><head><title>{title} | АТ Хмельницькобленерго</title></head><body><div class="page-heading"><h1>{title}</h1></div>
            <div class="page-top"><div class="data-item"> <i class="far fa-calendar"></i> {published} </div></div>
            <div class="post"><p>{lead}</p><p>Години відсутності електроенергії:</p>{body}<p>Для промислових споживачів діятиме <a href="https://hoe.com.ua/post/29122026-dijatime-gop.html">графік</a>.</p></div></body></html>"#
        )
    }

    const LEAD: &str = "За розпорядженням НЕК «Укренерго» 29.12.2026 р. на Хмельниччині будуть застосовані графіки погодинних відключень (ГПВ).";

    #[test]
    fn parses_real_style_post() {
        let h = post(
            "Прогноз ГПВ на 29 грудня",
            "28 Гру 2026",
            LEAD,
            &["Підчерга 1.1 – 19:00-22:00.", "Підчерга 1.2 – 19:00-22:00.", "Підчерга 4.1 – 11:00-14:00; 22:00-24:00.", "Підчерга 4.2 – вимкнень немає."],
        );
        let p = parse_post(&h).unwrap().unwrap();
        assert_eq!(p.date.to_string(), "2026-12-29");
        assert_eq!(p.published.to_string(), "2026-12-28");
        assert_eq!(p.groups["1.1"], vec![iv(1140, 1320)]);
        assert_eq!(p.groups["4.1"], vec![iv(660, 840), iv(1320, 1440)]);
        assert!(p.groups["4.2"].is_empty());
        assert_eq!(p.groups.len(), 4);
    }

    #[test]
    fn other_posts_are_not_schedules() {
        let gop = post("Діятиме ГОП 29.12.2026", "28 Гру 2026", "29.12.2026 р. для промисловості", &[]);
        assert_eq!(parse_post(&gop).unwrap(), None);
        let news = post("Нагородження енергетиків", "28 Гру 2026", "Професійне свято 28.12.2026 р.", &["Підчерга 1.1 – 19:00-22:00."]);
        assert_eq!(parse_post(&news).unwrap(), None);
        // службовий рядок без годин не стає «немає відключень»
        let note = post("Прогноз ГПВ на 29 грудня", "28 Гру 2026", LEAD, &["Підчерга 1.1 – відключення розпочнеться пізніше.", "Підчерга 1.2 – 08:00-10:00."]);
        let p = parse_post(&note).unwrap().unwrap();
        assert!(!p.groups.contains_key("1.1"));
        assert_eq!(p.groups["1.2"], vec![iv(480, 600)]);
    }

    #[test]
    fn later_post_wins_and_missing_groups_are_free() {
        let a = parse_post(&post("Прогноз ГПВ на 29 грудня", "27 Гру 2026", LEAD, &["Підчерга 1.1 – 08:00-10:00.", "Підчерга 2.1 – 11:00-12:00."])).unwrap().unwrap();
        let b = parse_post(&post("Оновлений прогноз ГПВ на 29 грудня", "28 Гру 2026", LEAD, &["Підчерга 1.1 – 10:00-11:00."])).unwrap().unwrap();
        let next = LEAD.replace("29.12", "30.12");
        let c = parse_post(&post("Прогноз ГПВ на 30 грудня", "29 Гру 2026", &next, &["Підчерга 3.1 – 00:00-02:00."])).unwrap().unwrap();
        let d = merge(vec![a.clone(), c, b.clone()]).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].groups["1.1"], vec![iv(600, 660)]);
        assert!(d[0].groups["2.1"].is_empty());
        assert_eq!(d[0].groups.len(), 12);
        assert_eq!(d[1].date.to_string(), "2026-12-30");
        // при однаковій даті публікації лишається перший у списку
        let mut b2 = b.clone();
        b2.groups.insert("1.1".into(), vec![iv(0, 60)]);
        let tie = merge(vec![b.clone(), b2]).unwrap();
        assert_eq!(tie[0].groups["1.1"], vec![iv(600, 660)]);
    }

    #[test]
    fn links_are_filtered_and_deduped() {
        let html = r#"<a href="/post/prognoz-gpv-na-30-grudnja.html">a</a>
            <a href="https://hoe.com.ua/post/prognoz-gpv-na-29-grudnja.html">b</a>
            <a href="/post/prognoz-gpv-na-29-grudnja.html">dup</a>
            <a href="https://hoe.com.ua/post/29122026-dijatime-gop.html">gop</a>
            <a href="/post/chat-boti-mesendzher.html">x</a>"#;
        assert_eq!(post_links(html), vec!["/post/prognoz-gpv-na-30-grudnja.html", "/post/prognoz-gpv-na-29-grudnja.html"]);
    }

    #[test]
    fn errors_are_loud() {
        assert!(matches!(merge(vec![]), Err(Error::Empty)));
        // немає дати публікації
        let h = post("Прогноз ГПВ на 29 грудня", "", LEAD, &["Підчерга 1.1 – 19:00-22:00."]).replace(r#"<i class="far fa-calendar"></i>"#, "");
        assert!(parse_post(&h).is_err());
        // зламаний інтервал
        assert!(parse_post(&post("Прогноз ГПВ на 29 грудня", "28 Гру 2026", LEAD, &["Підчерга 1.1 – 20:00-19:00."])).is_err());
    }
}
