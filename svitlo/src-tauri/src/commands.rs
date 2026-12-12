use crate::engine;
use crate::i18n::{f, t};
use crate::settings::{Mode, Region, Settings};
use crate::state::{lock, AppState};
use crate::view::{self, StatusView};
use outage_core::api::{Building, City, Client, Street};
use outage_core::toe::ToeClient;
use outage_core::{is_group, is_selectable_group, DEFAULT_GROUPS, TEST_GROUP};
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

/// Список черг для ручного вибору: типові + ті, що реально є в завантаженому графіку.
#[tauri::command]
pub fn list_groups(state: S<'_>) -> Vec<String> {
    let mut set: BTreeSet<String> = DEFAULT_GROUPS.iter().map(|s| s.to_string()).collect();
    for d in lock(&state.schedules).iter() {
        set.extend(d.groups.keys().cloned());
    }
    let mut v: Vec<String> = set.into_iter().collect();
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

#[tauri::command]
pub fn test_notification(app: AppHandle, state: S<'_>) {
    let (lang, sound) = {
        let s = lock(&state.settings);
        (s.lang, s.sound.clone())
    };
    let sound = if sound.is_empty() { None } else { Some(sound.as_str()) };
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
