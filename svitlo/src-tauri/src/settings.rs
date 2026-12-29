use crate::i18n::{f, t, Lang};
use outage_core::{is_selectable_group, DEFAULT_GROUPS, TEST_GROUP};
use serde::{Deserialize, Serialize};

/// Область / енергопостачальник. Спосіб вибору черги залежить від області:
/// Львівська — за адресою або вручну; Тернопільська — лише за адресою (графік видається за адресою);
/// ДТЕК (Одеська, Дніпропетровська, Київська) — лише вручну, адреса не потрібна.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Region {
    #[default]
    #[serde(rename = "lviv")]
    Lviv,
    #[serde(rename = "ternopil")]
    Ternopil,
    #[serde(rename = "odesa")]
    Odesa,
    #[serde(rename = "dnipro")]
    Dnipro,
    #[serde(rename = "kyiv_oblast")]
    KyivOblast,
    #[serde(rename = "kyiv")]
    Kyiv,
    #[serde(rename = "zhytomyr")]
    Zhytomyr,
    #[serde(rename = "zaporizhzhia")]
    Zaporizhzhia,
    #[serde(rename = "cherkasy")]
    Cherkasy,
    #[serde(rename = "mykolaiv")]
    Mykolaiv,
    #[serde(rename = "rivne")]
    Rivne,
    #[serde(rename = "khmelnytskyi")]
    Khmelnytskyi,
}

impl Region {
    /// Сторінка графіка ДТЕК; `None` для не-ДТЕК областей.
    pub fn dtek_url(self) -> Option<&'static str> {
        match self {
            Region::Odesa => Some("https://www.dtek-oem.com.ua/ua/shutdowns"),
            Region::Dnipro => Some("https://www.dtek-dnem.com.ua/ua/shutdowns"),
            Region::KyivOblast => Some("https://www.dtek-krem.com.ua/ua/shutdowns"),
            Region::Kyiv => Some("https://www.dtek-kem.com.ua/ua/shutdowns"),
            Region::Lviv | Region::Ternopil | Region::Zhytomyr | Region::Zaporizhzhia | Region::Cherkasy | Region::Mykolaiv | Region::Rivne | Region::Khmelnytskyi => None,
        }
    }

    /// Сторінка графіка Житомиробленерго (HTML-таблиця); `None` для інших областей.
    pub fn ztoe_url(self) -> Option<&'static str> {
        match self {
            Region::Zhytomyr => Some("https://www.ztoe.com.ua/unhooking-search.php"),
            _ => None,
        }
    }

    /// Сторінка графіка Запоріжжяобленерго (стрічка записів); `None` для інших областей.
    pub fn zoe_url(self) -> Option<&'static str> {
        match self {
            Region::Zaporizhzhia => Some("https://www.zoe.com.ua/outage/"),
            _ => None,
        }
    }

    /// Корінь сайту Черкасиобленерго (графіки — у новинах); `None` для інших областей.
    pub fn coe_url(self) -> Option<&'static str> {
        match self {
            Region::Cherkasy => Some("https://www.cherkasyoblenergo.com"),
            _ => None,
        }
    }

    /// Корінь сайту Миколаївобленерго (JSON-API графіка); `None` для інших областей.
    pub fn moe_url(self) -> Option<&'static str> {
        match self {
            Region::Mykolaiv => Some("https://off.energy.mk.ua"),
            _ => None,
        }
    }

    /// Корінь сайту Рівнеобленерго (таблиця на сторінці «Відключення»); `None` для інших областей.
    pub fn roe_url(self) -> Option<&'static str> {
        match self {
            Region::Rivne => Some("https://www.roe.vsei.ua"),
            _ => None,
        }
    }

    /// Корінь сайту Хмельницькобленерго (графіки — у дописах «Прогноз ГПВ»); `None` для інших областей.
    pub fn hoe_url(self) -> Option<&'static str> {
        match self {
            Region::Khmelnytskyi => Some("https://hoe.com.ua"),
            _ => None,
        }
    }

    /// Область, де графік однаковий для всіх адрес і користувач сам обирає чергу.
    pub fn manual_only(self) -> bool {
        self.dtek_url().is_some() || self.ztoe_url().is_some() || self.zoe_url().is_some() || self.coe_url().is_some()
            || self.moe_url().is_some()
            || self.roe_url().is_some()
            || self.hoe_url().is_some()
    }

    /// Ключ i18n з назвою області.
    pub fn name_key(self) -> &'static str {
        match self {
            Region::Lviv => "region.lviv",
            Region::Ternopil => "region.ternopil",
            Region::Odesa => "region.odesa",
            Region::Dnipro => "region.dnipro",
            Region::KyivOblast => "region.kyiv_oblast",
            Region::Kyiv => "region.kyiv",
            Region::Zhytomyr => "region.zhytomyr",
            Region::Zaporizhzhia => "region.zaporizhzhia",
            Region::Cherkasy => "region.cherkasy",
            Region::Mykolaiv => "region.mykolaiv",
            Region::Rivne => "region.rivne",
            Region::Khmelnytskyi => "region.khmelnytskyi",
        }
    }

    /// Черги, які є в області (поки графік не завантажено).
    pub fn default_groups(self) -> Vec<String> {
        match self {
            Region::Dnipro => (1..=18).map(|n| format!("{n}.1")).collect(),
            // у Києві (ДТЕК КЕМ) 60 черг: GPV1.1 … GPV60.1
            Region::Kyiv => (1..=60).map(|n| format!("{n}.1")).collect(),
            _ => DEFAULT_GROUPS.iter().map(|g| g.to_string()).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Група визначається за адресою (місто → вулиця → будинок).
    #[default]
    Address,
    /// Користувач сам вказує чергу.
    Manual,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub configured: bool,
    pub region: Region,
    pub mode: Mode,
    pub city_id: Option<i64>,
    pub city_name: String,
    pub street_id: Option<i64>,
    pub street_name: String,
    pub building: String,
    /// Визначена за адресою або обрана вручну група ("3.1").
    pub group: String,
    /// За скільки хвилин до відключення сповіщати.
    pub leads: Vec<u32>,
    /// Як часто перевіряти, чи не змінився графік (хвилини).
    pub check_interval_min: u32,
    pub notify_changes: bool,
    /// Сповіщати про початок і кінець відключення.
    pub notify_state: bool,
    /// Звук сповіщень про відключення (ім'я звуку Windows; порожній рядок — без звуку).
    pub sound: String,
    pub lang: Lang,
    pub autostart: bool,
}

/// Звуки, які вміє відтворювати системне сповіщення Windows.
pub const SOUNDS: &[&str] = &["", "Default", "IM", "Mail", "Reminder", "SMS", "Alarm", "Alarm2", "Call", "Call2"];

impl Default for Settings {
    fn default() -> Self {
        Self {
            configured: false,
            region: Region::Lviv,
            mode: Mode::Address,
            city_id: None,
            city_name: String::new(),
            street_id: None,
            street_name: String::new(),
            building: String::new(),
            group: String::new(),
            leads: vec![30, 15, 5, 1],
            check_interval_min: 60,
            notify_changes: true,
            notify_state: true,
            sound: "Default".into(),
            lang: Lang::Uk,
            autostart: true,
        }
    }
}

impl Settings {
    /// Нормалізує та перевіряє поля, які приходять з UI.
    pub fn sanitize(&mut self) -> Result<(), String> {
        self.leads.retain(|l| (1..=720).contains(l));
        self.leads.sort_unstable_by(|a, b| b.cmp(a));
        self.leads.dedup();
        self.leads.truncate(8);
        self.check_interval_min = self.check_interval_min.clamp(5, 1440);
        self.group = self.group.trim().to_string();
        self.building = self.building.trim().to_string();
        if !SOUNDS.contains(&self.sound.as_str()) {
            self.sound = "Default".into();
        }
        if self.region.manual_only() {
            // у цих областях немає вибору за адресою — лише черга
            self.mode = Mode::Manual;
            self.city_id = None;
            self.city_name.clear();
        }
        if self.region == Region::Ternopil && self.mode == Mode::Manual {
            return Err(t(self.lang, "e.toe_manual"));
        }
        if self.mode == Mode::Manual {
            if !is_selectable_group(&self.group) {
                return Err(t(self.lang, "e.pick_group"));
            }
            // у ручному режимі адреса не потрібна
            self.street_id = None;
            self.street_name.clear();
            self.building.clear();
        }
        Ok(())
    }

    pub fn address_label(&self) -> String {
        let l = self.lang;
        if self.group == TEST_GROUP {
            return t(l, "addr.test");
        }
        match self.mode {
            Mode::Address => {
                format!("{}, {} {}", self.city_name, self.street_name, self.building)
            }
            Mode::Manual if self.city_name.is_empty() && self.region != Region::Lviv => {
                f(l, "addr.manual_city", &[&t(l, self.region.name_key())])
            }
            Mode::Manual if self.city_name.is_empty() => t(l, "addr.manual"),
            Mode::Manual => f(l, "addr.manual_city", &[&self.city_name]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_cleans_leads_and_interval() {
        let mut s = Settings {
            mode: Mode::Manual,
            group: " 3.1 ".into(),
            leads: vec![5, 0, 30, 5, 99999, 15, 1],
            check_interval_min: 1,
            ..Default::default()
        };
        s.sanitize().unwrap();
        assert_eq!(s.leads, vec![30, 15, 5, 1]);
        assert_eq!(s.check_interval_min, 5);
        assert_eq!(s.group, "3.1");
    }

    #[test]
    fn manual_requires_valid_group() {
        let mut s = Settings { mode: Mode::Manual, group: "abc".into(), ..Default::default() };
        assert!(s.sanitize().is_err());
    }

    #[test]
    fn dtek_regions_are_queue_only_and_ignore_address() {
        let mut s = Settings {
            region: Region::Dnipro,
            mode: Mode::Address,
            city_id: Some(5),
            city_name: "Дніпро".into(),
            group: "10.1".into(),
            ..Default::default()
        };
        s.sanitize().unwrap();
        assert_eq!(s.mode, Mode::Manual);
        assert_eq!(s.city_id, None);
        assert!(s.city_name.is_empty());
        assert_eq!(s.address_label(), "Дніпропетровська область, черга обрана вручну");
        let mut bad = Settings { region: Region::Odesa, group: "x".into(), ..Default::default() };
        assert!(bad.sanitize().is_err());
    }

    #[test]
    fn region_serde_names_and_defaults() {
        assert_eq!(serde_json::to_string(&Region::KyivOblast).unwrap(), "\"kyiv_oblast\"");
        assert_eq!(serde_json::from_str::<Region>("\"odesa\"").unwrap(), Region::Odesa);
        assert_eq!(Region::Dnipro.default_groups().len(), 18);
        assert_eq!(Region::Odesa.default_groups().len(), 12);
        assert_eq!(Region::Kyiv.default_groups().len(), 60);
        assert_eq!(serde_json::to_string(&Region::Kyiv).unwrap(), "\"kyiv\"");
        assert!(Region::Kyiv.manual_only());
        assert!(Region::Lviv.dtek_url().is_none() && !Region::Ternopil.manual_only());
        assert_eq!(serde_json::to_string(&Region::Zhytomyr).unwrap(), "\"zhytomyr\"");
        assert!(Region::Zhytomyr.manual_only() && Region::Zhytomyr.dtek_url().is_none());
        assert!(Region::Zhytomyr.ztoe_url().unwrap().contains("ztoe.com.ua"));
        assert_eq!(Region::Zhytomyr.default_groups().len(), 12);
        assert_eq!(serde_json::to_string(&Region::Zaporizhzhia).unwrap(), "\"zaporizhzhia\"");
        assert!(Region::Zaporizhzhia.manual_only() && Region::Zaporizhzhia.zoe_url().unwrap().contains("zoe.com.ua"));
        assert_eq!(Region::Zaporizhzhia.default_groups().len(), 12);
        assert_eq!(serde_json::to_string(&Region::Cherkasy).unwrap(), "\"cherkasy\"");
        assert!(Region::Cherkasy.manual_only() && Region::Cherkasy.coe_url().unwrap().contains("cherkasyoblenergo"));
        assert_eq!(Region::Cherkasy.default_groups().len(), 12);
        assert_eq!(serde_json::to_string(&Region::Mykolaiv).unwrap(), "\"mykolaiv\"");
        assert_eq!(serde_json::to_string(&Region::Rivne).unwrap(), "\"rivne\"");
        assert_eq!(serde_json::to_string(&Region::Khmelnytskyi).unwrap(), "\"khmelnytskyi\"");
        assert!(Region::Mykolaiv.manual_only() && Region::Mykolaiv.moe_url().unwrap().contains("energy.mk.ua"));
        assert!(Region::Rivne.manual_only() && Region::Rivne.roe_url().unwrap().contains("roe.vsei.ua"));
        assert!(Region::Khmelnytskyi.manual_only() && Region::Khmelnytskyi.hoe_url().unwrap().contains("hoe.com.ua"));
        assert!(!Region::Lviv.manual_only() && Region::Lviv.moe_url().is_none());
        for r in [Region::Mykolaiv, Region::Rivne, Region::Khmelnytskyi] {
            assert_eq!(r.default_groups().len(), 12);
        }
    }
}
