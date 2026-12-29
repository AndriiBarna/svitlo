//! Тексти бекенду двома мовами (українська / англійська).
//! Ключ → (uk, en). Підстановки: {0}, {1}, ...

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    #[serde(rename = "uk")]
    Uk,
    #[serde(rename = "en")]
    En,
}

fn pair(key: &str) -> (&'static str, &'static str) {
    match key {
        // --- загальне ---
        "app" => ("Svitlo", "Svitlo"),
        "dur.min" => ("{0} хв", "{0} min"),
        "dur.h" => ("{0} год", "{0} h"),
        "dur.hmin" => ("{0} год {1} хв", "{0} h {1} min"),
        "when.today" => ("о {0}", "at {0}"),
        "when.tomorrow" => ("завтра о {0}", "tomorrow at {0}"),
        "when.date" => ("{0} о {1}", "{0} at {1}"),
        "day.today" => ("Сьогодні", "Today"),
        "day.tomorrow" => ("Завтра", "Tomorrow"),
        "day.other" => ("Графік", "Schedule"),
        "day.today.lc" => ("сьогодні", "today"),
        "day.tomorrow.lc" => ("завтра", "tomorrow"),
        "no_outages" => ("відключень немає", "no outages"),
        // --- головний екран ---
        "setup.headline" => ("Налаштуйте адресу", "Set up your address"),
        "setup.detail" => (
            "Відкрийте налаштування, щоб обрати адресу або чергу",
            "Open settings to choose an address or group",
        ),
        "off.headline" => ("Електроенергії немає", "No electricity"),
        "off.uncertain" => ("До {0} — далі графіка ще немає", "Until {0} — no schedule published after that"),
        "off.detail" => (
            "Електроенергія має з'явитися {0} · через {1}",
            "Electricity should return {0} · in {1}",
        ),
        "on.headline" => ("Електроенергія є", "Electricity is on"),
        "on.next" => ("Відключення {0} · через {1}", "Outage {0} · in {1}"),
        "on.none" => (
            "За відомим графіком відключень більше немає",
            "No more outages in the known schedule",
        ),
        "unk.headline" => ("Немає даних", "No data"),
        "unk.error" => ("Графік не завантажено: {0}", "Schedule not loaded: {0}"),
        "unk.loading" => ("Завантажую графік…", "Loading schedule…"),
        "unk.nodata" => (
            "У графіку немає даних для групи {0} на сьогодні",
            "The schedule has no data for group {0} today",
        ),
        "test.title" => (
            "Тест: відключення через 1,5 хв після вибору",
            "Test: outage 1.5 min after selection",
        ),
        "addr.test" => ("Тестова група", "Test group"),
        "addr.manual" => ("Черга обрана вручну", "Group chosen manually"),
        "region.lviv" => ("Львівська область", "Lviv region"),
        "region.ternopil" => ("Тернопільська область", "Ternopil region"),
        "region.odesa" => ("Одеська область", "Odesa region"),
        "region.dnipro" => ("Дніпропетровська область", "Dnipropetrovsk region"),
        "region.kyiv_oblast" => ("Київська область", "Kyiv region"),
        "region.kyiv" => ("м. Київ", "Kyiv city"),
        "region.zhytomyr" => ("Житомирська область", "Zhytomyr region"),
        "region.zaporizhzhia" => ("Запорізька область", "Zaporizhzhia region"),
        "region.cherkasy" => ("Черкаська область", "Cherkasy region"),
        "region.mykolaiv" => ("Миколаївська область", "Mykolaiv region"),
        "region.rivne" => ("Рівненська область", "Rivne region"),
        "region.khmelnytskyi" => ("Хмельницька область", "Khmelnytskyi region"),
        "addr.manual_city" => ("{0}, черга обрана вручну", "{0}, group chosen manually"),
        // --- трей ---
        "tray.open" => ("Відкрити", "Open"),
        "tray.refresh" => ("Перевірити графік зараз", "Check schedule now"),
        "tray.quit" => ("Вийти", "Quit"),
        "tip.setup" => ("Svitlo — налаштуйте адресу", "Svitlo — set up your address"),
        // --- сповіщення ---
        "n.lead.title" => ("Скоро відключення електроенергії", "Power outage soon"),
        "n.lead.body" => (
            "Через {0} ({1}). Електроенергія має повернутися {2}.",
            "In {0} ({1}). Electricity should return at {2}.",
        ),
        "n.start.title" => ("Електроенергію відключено", "Power outage started"),
        "n.start.body" => (
            "За графіком. Електроенергія має з'явитися {0} (через {1}).",
            "As scheduled. Electricity should return {0} (in {1}).",
        ),
        "n.start.body_uncertain" => (
            "За графіком. Час повернення поки невідомий — графіка далі ще немає.",
            "As scheduled. Return time unknown — no schedule published after that.",
        ),
        "n.end.title" => ("Електроенергія з'явилась", "Electricity is back"),
        "n.end.next" => ("Наступне відключення {0}.", "Next outage {0}."),
        "n.end.none" => (
            "За відомим графіком відключень більше немає.",
            "No more outages in the known schedule.",
        ),
        "n.added" => ("Опубліковано графік на {0}", "Schedule published for {0}"),
        "n.changed" => ("Графік на {0} змінено", "Schedule for {0} changed"),
        "n.was_now" => ("Було: {0}\nСтало: {1}", "Was: {0}\nNow: {1}"),
        "n.test.title" => ("Svitlo — перевірка", "Svitlo — test"),
        "n.test.body" => ("Сповіщення працюють.", "Notifications work."),
        // --- помилки налаштувань ---
        "e.pick_group" => ("Оберіть чергу (наприклад, 3.1)", "Choose a group (for example 3.1)"),
        "e.pick_city" => ("Оберіть населений пункт", "Choose a locality"),
        "e.pick_street" => ("Оберіть вулицю", "Choose a street"),
        "e.pick_building" => ("Оберіть номер будинку", "Choose a building number"),
        "e.no_building" => ("Такого будинку немає у списку", "This building is not in the list"),
        "e.group_by_addr" => (
            "Не вдалося визначити чергу за адресою: {0}",
            "Could not determine the group from the address: {0}",
        ),
        "e.group" => ("Не вдалося визначити чергу", "Could not determine the group"),
        "e.toe_manual" => (
            "Для Тернопільської області графік доступний лише за адресою",
            "For Ternopil region the schedule is available by address only",
        ),
        "e.toe_addr" => (
            "Оберіть адресу (населений пункт, вулицю, будинок) — для цієї області графік видається лише за адресою",
            "Choose an address (locality, street, building) — in this region the schedule is only available by address",
        ),
        "e.uninstall" => ("Не вдалося запустити деінсталятор: {0}", "Could not start the uninstaller: {0}"),
        "e.uninstall_na" => (
            "Деінсталятор доступний лише в установленій версії (Параметри Windows → Застосунки).",
            "The uninstaller is only available in the installed version (Windows Settings → Apps).",
        ),
        _ => ("", ""),
    }
}

/// Текст за ключем без підстановок.
pub fn t(lang: Lang, key: &str) -> String {
    let (uk, en) = pair(key);
    match lang {
        Lang::Uk => uk,
        Lang::En => en,
    }
    .to_string()
}

/// Текст за ключем з підстановками {0}, {1}, ...
pub fn f(lang: Lang, key: &str, args: &[&str]) -> String {
    let mut s = t(lang, key);
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), a);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_match_between_languages() {
        let keys = [
            "dur.hmin", "when.date", "off.detail", "n.lead.body", "n.was_now", "n.start.body", "e.group_by_addr",
        ];
        for k in keys {
            let (uk, en) = pair(k);
            for i in 0..3 {
                let p = format!("{{{i}}}");
                assert_eq!(uk.contains(&p), en.contains(&p), "{k} {p}");
            }
        }
    }

    #[test]
    fn substitution() {
        assert_eq!(f(Lang::En, "dur.hmin", &["1", "5"]), "1 h 5 min");
        assert_eq!(f(Lang::Uk, "when.today", &["14:30"]), "о 14:30");
    }
}
