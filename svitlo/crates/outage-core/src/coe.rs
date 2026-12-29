//! Графіки відключень Черкасиобленерго (`https://www.cherkasyoblenergo.com`).
//!
//! Окремої сторінки з таблицею немає: на кожну добу виходить новина «Графік погодинних відключень (ГПВ)
//! на 29 грудня» (і «Оновлено графік … на 29 грудня»). У тексті — рядки `1.1 00:00 - 02:00, 06:00 - 08:00`
//! (години відсутності електропостачання) для 12 підчерг, а в `<div class="post-meta-date">` — час публікації.
//! Клієнт бере посилання на новини з головної та зі сторінки «Новини», відкриває ті, що стосуються ГПВ,
//! і на кожну дату використовує найсвіжішу за часом публікації. Черги, яких у ній немає, вважаються
//! без відключень; новини без жодного рядка з чергою (ГОП, ГАВ, прогнози тощо) ігноруються.
//! Року в назві немає — його вибираємо так, щоб дата була найближчою до «сьогодні».

use crate::model::{is_group, normalize, DaySchedule, Interval, DEFAULT_GROUPS};
use crate::{Error, Result};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use regex::Regex;
use std::collections::BTreeMap;
use std::time::Duration;

const MONTHS: [&str; 12] = [
    "січня", "лютого", "березня", "квітня", "травня", "червня", "липня", "серпня", "вересня", "жовтня", "листопада", "грудня",
];

/// Розібрана новина з графіком на одну добу.
#[derive(Debug, Clone, PartialEq)]
pub struct Posted {
    pub date: NaiveDate,
    pub published: NaiveDateTime,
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

fn title_date(title: &str, today: NaiveDate) -> Option<NaiveDate> {
    let re = Regex::new(r"(\d{1,2})\s+([А-Яа-яІіЇїЄєҐґ]+)").unwrap();
    let lower = title.to_lowercase();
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
    let line = Regex::new(r"^\s*(\d+\.\d+)\s+(\d{1,2}:\d{2}.*?)\s*$").unwrap();
    let range = Regex::new(r"(\d{1,2}:\d{2})\s*[–-]\s*(\d{1,2}:\d{2})").unwrap();
    let mut out = BTreeMap::new();
    for l in body.lines() {
        let Some(c) = line.captures(l) else { continue };
        if !is_group(&c[1]) {
            continue;
        }
        let mut iv = Vec::new();
        for r in range.captures_iter(&c[2]) {
            match (hm(&r[1]), hm(&r[2])) {
                (Some(a), Some(b)) if a < b => iv.push(Interval { start: a, end: b }),
                _ => return Err(Error::Parse(format!("інтервал «{}» у рядку «{}»", &r[0], l.trim()))),
            }
        }
        out.insert(c[1].to_string(), normalize(iv));
    }
    Ok(out)
}

/// Розбирає сторінку однієї новини. `None` — це не графік ГПВ (інша новина або немає рядків із чергами).
pub fn parse_article(html: &str, today: NaiveDate) -> Result<Option<Posted>> {
    let title_re = Regex::new(r"(?s)<title[^>]*>(.*?)</title>").unwrap();
    let Some(t) = title_re.captures(html) else { return Ok(None) };
    let title = text_of(&t[1]);
    let upper = title.to_uppercase();
    if !upper.contains("ГПВ") || upper.contains("ПРОГНОЗ") {
        return Ok(None);
    }
    let Some(date) = title_date(&title, today) else { return Ok(None) };
    let meta = Regex::new(r#"class\s*=\s*"[^"]*post-meta-date[^"]*"[^>]*>\s*(\d{2}\.\d{2}\.\d{4}\s+\d{1,2}:\d{2})"#).unwrap();
    let Some(m) = meta.captures(html) else {
        return Err(Error::Parse("у новині Черкасиобленерго немає часу публікації (верстку змінено?)".into()));
    };
    let published = NaiveDateTime::parse_from_str(&m[1].split_whitespace().collect::<Vec<_>>().join(" "), "%d.%m.%Y %H:%M")
        .map_err(|e| Error::Parse(format!("час публікації «{}»: {e}", &m[1])))?;
    let body_start = m.get(0).unwrap().end();
    let groups = parse_groups(&text_of(&html[body_start..]))?;
    if groups.is_empty() {
        return Ok(None);
    }
    Ok(Some(Posted { date, published, groups }))
}

/// Посилання на новини про ГПВ зі сторінки (головної чи списку новин), без повторів, у порядку появи.
pub fn article_links(html: &str) -> Vec<String> {
    let re = Regex::new(r#"href\s*=\s*"(/media/[^"?#]*)"#).unwrap();
    let mut out: Vec<String> = Vec::new();
    for c in re.captures_iter(html) {
        let href = c[1].to_string();
        let slug = href.to_lowercase();
        if slug.contains("hpv") && !slug.contains("prohnoz") && !out.contains(&href) {
            out.push(href);
        }
    }
    out
}

/// Для кожної дати лишає найсвіжішу новину.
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
            DaySchedule { date: p.date, updated_at: Some(p.published), groups }
        })
        .collect())
}

#[derive(Clone)]
pub struct CoeClient {
    http: reqwest::Client,
}

impl CoeClient {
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

    /// `base` — корінь сайту без слеша в кінці, напр. `https://www.cherkasyoblenergo.com`.
    pub async fn schedules(&self, base: &str) -> Result<Vec<DaySchedule>> {
        let today = crate::now_kyiv().date();
        let mut links = article_links(&self.get(&format!("{base}/?lang=uk")).await?);
        // сторінка новин — запасне джерело, якщо головна вже заповнена іншими новинами
        if let Ok(list) = self.get(&format!("{base}/news?lang=uk")).await {
            for l in article_links(&list) {
                if !links.contains(&l) {
                    links.push(l);
                }
            }
        }
        links.truncate(10);
        let mut posts = Vec::new();
        for l in &links {
            let Ok(html) = self.get(&format!("{base}{l}?lang=uk")).await else { continue };
            if let Some(p) = parse_article(&html, today)? {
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

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 29).unwrap()
    }

    /// Розмітка за зразком справжньої новини (28.12.2026): час у `post-meta-date`, рядки черг у `<p>`
    /// з розбитими `<span>` і `&nbsp;`.
    fn article(title: &str, published: &str, lines: &[(&str, &str)]) -> String {
        let body: String = lines
            .iter()
            .map(|(g, t)| {
                let (a, b) = t.split_once(':').unwrap();
                format!(r#"<p style="text-align: justify;">{g}&nbsp;<span style="letter-spacing: 0.36px;">{a}</span><span>:{b}</span></p>"#)
            })
            .collect();
        format!(
            r#"<html><head><title>{title} — АТ «Черкасиобленерго»</title></head><body><main><h1>{title}</h1><div class="post-meta-date">{published}</div><div class="post"><p>Через постійні ворожі обстріли 29 грудня з 00:00 до 24:00 будуть застосовані ГПВ.</p><p><b>Години відсутності електропостачання:</b></p>{body}<p>Сторінка у Telegram</p></div></main></body></html>"#
        )
    }

    const L11: &str = "00:00 - 02:00, 06:00 - 08:00, 10:00 - 13:00, 16:00 - 19:00, 23:00 - 24:00";

    #[test]
    fn parses_real_style_article() {
        let h = article("Графік погодинних відключень (ГПВ) на 29 грудня", "28.12.2026 22:26", &[("1.1", L11), ("6.2", "04:00 - 06:00, 21:00 - 24:00")]);
        let p = parse_article(&h, today()).unwrap().unwrap();
        assert_eq!(p.date.to_string(), "2026-12-29");
        assert_eq!(p.published.to_string(), "2026-12-28 22:26:00");
        assert_eq!(p.groups["1.1"], vec![iv(0, 120), iv(360, 480), iv(600, 780), iv(960, 1140), iv(1380, 1440)]);
        assert_eq!(p.groups["6.2"], vec![iv(240, 360), iv(1260, 1440)]);
    }

    #[test]
    fn other_news_are_not_schedules() {
        let hop = article("Для промисловості та бізнесу 30 грудня діятимуть графіки обмеження потужності (ГОП)", "28.12.2026 20:00", &[]);
        assert_eq!(parse_article(&hop, today()).unwrap(), None);
        let no_lines = article("Графік погодинних відключень (ГПВ) на 30 грудня", "29.12.2026 20:00", &[]);
        assert_eq!(parse_article(&no_lines, today()).unwrap(), None);
        let forecast = article("Прогноз ГПВ на 30 грудня", "29.12.2026 20:00", &[("1.1", L11)]);
        assert_eq!(parse_article(&forecast, today()).unwrap(), None);
    }

    #[test]
    fn newest_post_per_date_wins_and_missing_groups_are_free() {
        let a = parse_article(&article("Графік погодинних відключень (ГПВ) на 29 грудня", "28.12.2026 22:26", &[("1.1", L11), ("2.1", "04:00 - 06:00")]), today()).unwrap().unwrap();
        let b = parse_article(&article("Оновлено графік погодинних відключень (ГПВ) на 29 грудня", "28.12.2026 22:28", &[("1.1", "10:00 - 11:00")]), today()).unwrap().unwrap();
        let c = parse_article(&article("Графік погодинних відключень (ГПВ) на 30 грудня", "29.12.2026 21:00", &[("3.1", "00:00 - 02:00")]), today()).unwrap().unwrap();
        // порядок вхідних новин не має значення
        let d = merge(vec![b, c, a]).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].date.to_string(), "2026-12-29");
        assert_eq!(d[0].updated_at.unwrap().to_string(), "2026-12-28 22:28:00");
        assert_eq!(d[0].groups["1.1"], vec![iv(600, 660)]);
        assert!(d[0].groups["2.1"].is_empty()); // у новішій новині 2.1 немає
        assert_eq!(d[0].groups.len(), 12);
        assert_eq!(d[1].groups["3.1"], vec![iv(0, 120)]);
    }

    #[test]
    fn links_are_filtered_and_deduped() {
        let html = r#"<a href="/media/dlya-promyslovosti-hrafiky-obmezhennya-potuzhnosti-hop?lang=uk">x</a>
            <a href="/media/onovleno-hrafik-pohodynnykh-vidklyuchen-hpv-na-29-hrudnya?lang=uk">a</a>
            <a href="/media/hrafik-pohodynnykh-vidklyuchen-hpv-na-29-hrudnya?lang=uk">b</a>
            <a href="/media/hrafik-pohodynnykh-vidklyuchen-hpv-na-29-hrudnya?lang=uk">dup</a>
            <a href="/news?lang=uk">n</a>"#;
        assert_eq!(
            article_links(html),
            vec!["/media/onovleno-hrafik-pohodynnykh-vidklyuchen-hpv-na-29-hrudnya", "/media/hrafik-pohodynnykh-vidklyuchen-hpv-na-29-hrudnya"]
        );
    }

    #[test]
    fn errors_are_loud() {
        assert!(matches!(merge(vec![]), Err(Error::Empty)));
        // немає часу публікації
        let no_time = article("Графік погодинних відключень (ГПВ) на 29 грудня", "", &[("1.1", L11)]);
        assert!(parse_article(&no_time, today()).is_err());
        // зламаний інтервал
        let bad = article("Графік погодинних відключень (ГПВ) на 29 грудня", "28.12.2026 22:26", &[("1.1", "20:00 - 19:00")]);
        assert!(parse_article(&bad, today()).is_err());
    }
}
