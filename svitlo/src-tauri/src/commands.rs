use crate::engine;
use crate::i18n::{f, t};
use crate::settings::{Mode, Region, Settings, SOUNDS};
use crate::state::{lock, AppState};
use crate::view::{self, StatusView};
use outage_core::api::{Building, City, Client, Street};
use outage_core::toe::ToeClient;
use outage_core::{is_group, is_selectable_group, TEST_GROUP};
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as _;

type S<'a> = State<'a, Arc<AppState>>;

async fn buildings_for(
    lviv: Client,
    toe: ToeClient,
    region: Region,
    city_id: i64,
    street_id: i64,
) -> outage_core::Result<Vec<Building>> {
    match region {
        Region::Lviv => lviv.buildings(city_id, street_id).await,
        Region::Ternopil => toe.buildings(city_id, street_id).await,
        // у ДТЕК-областях адреси немає: черга обирається вручну
        Region::Odesa | Region::Dnipro | Region::KyivOblast | Region::Kyiv | Region::Zhytomyr | Region::Zaporizhzhia | Region::Cherkasy | Region::Mykolaiv | Region::Rivne | Region::Khmelnytskyi => Ok(Vec::new()),
    }
}

#[tauri::command]
pub async fn list_cities(state: S<'_>, region: Region) -> Result<Vec<City>, String> {
    if let Some(c) = lock(&state.cities).get(&region).cloned() {
        return Ok(c);
    }
    let (lviv, toe) = (state.client.clone(), state.toe.clone());
    let cities = match region {
        Region::Lviv => lviv.cities().await,
        Region::Ternopil => toe.cities().await,
        Region::Odesa | Region::Dnipro | Region::KyivOblast | Region::Kyiv | Region::Zhytomyr | Region::Zaporizhzhia | Region::Cherkasy | Region::Mykolaiv | Region::Rivne | Region::Khmelnytskyi => Ok(Vec::new()),
    }
    .map_err(|e| e.to_string())?;
    lock(&state.cities).insert(region, cities.clone());
    Ok(cities)
}

#[tauri::command]
pub async fn list_streets(state: S<'_>, region: Region, city_id: i64) -> Result<Vec<Street>, String> {
    let (lviv, toe) = (state.client.clone(), state.toe.clone());
    match region {
        Region::Lviv => lviv.streets(city_id).await,
        Region::Ternopil => toe.streets(city_id).await,
        Region::Odesa | Region::Dnipro | Region::KyivOblast | Region::Kyiv | Region::Zhytomyr | Region::Zaporizhzhia | Region::Cherkasy | Region::Mykolaiv | Region::Rivne | Region::Khmelnytskyi => Ok(Vec::new()),
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_buildings(
    state: S<'_>,
    region: Region,
    city_id: i64,
    street_id: i64,
) -> Result<Vec<Building>, String> {
    buildings_for(state.client.clone(), state.toe.clone(), region, city_id, street_id)
        .await
        .map_err(|e| e.to_string())
}

/// Ключ природного сортування черг: "2.1" < "10.1" < "11.2"; незрозумілі — в кінець.
fn group_sort_key(g: &str) -> (u32, u32, String) {
    let mut it = g.split('#').next().unwrap_or(g).split('.').map(|p| p.parse::<u32>().ok());
    match (it.next().flatten(), it.next().flatten()) {
        (Some(a), Some(b)) => (a, b, g.to_string()),
        _ => (u32::MAX, u32::MAX, g.to_string()),
    }
}

/// Список черг для ручного вибору: типові для області + ті, що реально є в завантаженому графіку
/// (кеш береться лише якщо він належить цій самій області).
#[tauri::command]
pub fn list_groups(state: S<'_>, region: Region) -> Vec<String> {
    let mut set: BTreeSet<String> = region.default_groups().into_iter().collect();
    if lock(&state.settings).region == region {
        for d in lock(&state.schedules).iter() {
            set.extend(d.groups.keys().filter(|g| g.as_str() != TEST_GROUP).cloned());
        }
    }
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort_by_cached_key(|g| group_sort_key(g));
    v.push(TEST_GROUP.to_string()); // службова група для перевірки сповіщень
    v
}

#[tauri::command]
pub fn get_settings(state: S<'_>) -> Settings {
    lock(&state.settings).clone()
}

#[tauri::command]
pub fn get_status(state: S<'_>) -> StatusView {
    view::build(&state)
}

#[tauri::command]
pub fn refresh_now(state: S<'_>) {
    state.force_fetch.store(true, Ordering::SeqCst);
    state.wake.notify_one();
}

/// Тестове сповіщення. `sound`: ім'я звуку з випадаючого списку (для прослуховування ще до збереження);
/// без значення береться збережений у налаштуваннях. Порожній рядок — без звуку.
#[tauri::command]
pub fn test_notification(app: AppHandle, state: S<'_>, sound: Option<String>) {
    let (lang, saved) = {
        let s = lock(&state.settings);
        (s.lang, s.sound.clone())
    };
    let chosen = sound.filter(|s| SOUNDS.contains(&s.as_str())).unwrap_or(saved);
    let sound = if chosen.is_empty() { None } else { Some(chosen.as_str()) };
    engine::send(&app, &t(lang, "n.test.title"), &t(lang, "n.test.body"), sound);
}

/// Запускає деінсталятор (лише в установленій версії) і закриває застосунок.
#[tauri::command]
pub fn uninstall_app(app: AppHandle, state: S<'_>) -> Result<(), String> {
    let lang = lock(&state.settings).lang;
    let exe = std::env::current_exe().map_err(|e| f(lang, "e.uninstall", &[&e.to_string()]))?;
    let uninstaller = exe.parent().map(|d| d.join("uninstall.exe"));
    match uninstaller {
        Some(p) if p.exists() => {
            // автозапуск вимикаємо тут; решту ключів реєстру прибирає сам деінсталятор
            let _ = app.autolaunch().disable();
            std::process::Command::new(&p)
                .spawn()
                .map_err(|e| f(lang, "e.uninstall", &[&e.to_string()]))?;
            app.exit(0);
            Ok(())
        }
        _ => Err(t(lang, "e.uninstall_na")),
    }
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: S<'_>,
    settings: Settings,
) -> Result<StatusView, String> {
    let mut s = settings;
    let lang = s.lang;
    s.sanitize()?;

    if s.mode == Mode::Address {
        let city = s.city_id.ok_or(t(lang, "e.pick_city"))?;
        let street = s.street_id.ok_or(t(lang, "e.pick_street"))?;
        if s.building.is_empty() {
            return Err(t(lang, "e.pick_building"));
        }
        match buildings_for(state.client.clone(), state.toe.clone(), s.region, city, street).await {
            Ok(list) => {
                let b = list
                    .into_iter()
                    .find(|b| b.name == s.building)
                    .ok_or(t(lang, "e.no_building"))?;
                s.group = b.group;
            }
            Err(e) => {
                // Без мережі лишаємо стару групу, але лише якщо адреса та сама.
                let prev = lock(&state.settings).clone();
                let same = prev.mode == Mode::Address
                    && prev.city_id == s.city_id
                    && prev.street_id == s.street_id
                    && prev.building == s.building
                    && is_group(&prev.group);
                if same {
                    s.group = prev.group;
                } else {
                    return Err(f(lang, "e.group_by_addr", &[&e.to_string()]));
                }
            }
        }
    }
    if !is_selectable_group(&s.group) {
        return Err(t(lang, "e.group"));
    }
    s.configured = true;

    // автозапуск: помилку не вважаємо фатальною
    let al = app.autolaunch();
    let enabled = al.is_enabled().unwrap_or(false);
    if s.autostart && !enabled {
        if let Err(e) = al.enable() {
            eprintln!("[settings] автозапуск не ввімкнено: {e}");
        }
    } else if !s.autostart && enabled {
        let _ = al.disable();
    }

    // У Тернопільській області кеш графіка належить конкретній адресі/групі: при зміні скидаємо його,
    // щоб не показувати чужі дані й не сповіщати про «новий графік».
    let clear_cache = {
        let p = lock(&state.settings);
        (p.region != s.region)
            || (s.region == Region::Ternopil
                && (p.group != s.group || p.city_id != s.city_id || p.street_id != s.street_id || p.building != s.building))
    };
    *lock(&state.settings) = s;
    state.save_settings();
    if clear_cache {
        lock(&state.schedules).clear();
        state.save_schedules();
    }
    lock(&state.notified).clear(); // нові пороги мають право спрацювати
    *lock(&state.last_power) = None; // новий вибір — без «хибних» сповіщень про зміну стану
    crate::tray::set_lang(&app, lang);
    *lock(&state.test_run) = None; // тестова група стартує заново від моменту збереження
    state.force_fetch.store(true, Ordering::SeqCst);
    state.wake.notify_one();
    Ok(view::build(&state))
}

#[cfg(test)]
mod tests {
    use super::group_sort_key;

    #[test]
    fn groups_sort_numerically() {
        let mut v: Vec<String> = ["10.1", "2.1", "1.1", "18.1", "11.2", "3.2", "3.1", "6.1#Пд"].iter().map(|s| s.to_string()).collect();
        v.sort_by_cached_key(|g| group_sort_key(g));
        assert_eq!(v, ["1.1", "2.1", "3.1", "3.2", "6.1#Пд", "10.1", "11.2", "18.1"]);
    }
}
