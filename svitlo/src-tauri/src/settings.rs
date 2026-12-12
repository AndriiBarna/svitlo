use outage_core::{is_selectable_group, TEST_GROUP};
use serde::{Deserialize, Serialize};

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
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            configured: false,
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
        if self.mode == Mode::Manual {
            if !is_selectable_group(&self.group) {
                return Err("Оберіть чергу (наприклад, 3.1)".into());
            }
            // у ручному режимі адреса не потрібна
            self.street_id = None;
            self.street_name.clear();
            self.building.clear();
        }
        Ok(())
    }

    pub fn address_label(&self) -> String {
        if self.group == TEST_GROUP {
            return "Тестова група".to_string();
        }
        match self.mode {
            Mode::Address => {
                format!("{}, {} {}", self.city_name, self.street_name, self.building)
            }
            Mode::Manual if self.city_name.is_empty() => "Черга обрана вручну".to_string(),
            Mode::Manual => format!("{}, черга обрана вручну", self.city_name),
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
}
