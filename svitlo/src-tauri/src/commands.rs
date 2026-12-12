use crate::engine;
use crate::i18n::{f, t};
use crate::settings::{Mode, Settings};
use crate::state::{lock, AppState};
use crate::view::{self, StatusView};
use outage_core::api::{Building, City, Street};
use outage_core::{is_group, is_selectable_group, DEFAULT_GROUPS, TEST_GROUP};
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as _;

type S<'a> = State<'a, Arc<AppState>>;

#[tauri::command]
pub async fn list_cities(state: S<'_>) -> Result<Vec<City>, String> {
    if let Some(c) = lock(&state.cities).clone() {
        return Ok(c);
    }
    let client = state.client.clone();
    let cities = client.cities().await.map_err(|e| e.to_string())?;
    *lock(&state.cities) = Some(cities.clone());
    Ok(cities)
}

#[tauri::command]
pub async fn list_streets(state: S<'_>, city_id: i64) -> Result<Vec<Street>, String> {
    let client = state.client.clone();
    client.streets(city_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_buildings(state: S<'_>, city_id: i64, street_id: i64) -> Result<Vec<Building>, String> {
    let client = state.client.clone();
    client.buildings(city_id, street_id).await.map_err(|e| e.to_string())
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
        let client = state.client.clone();
        match client.buildings(city, street).await {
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

    *lock(&state.settings) = s;
    state.save_settings();
    lock(&state.notified).clear(); // нові пороги мають право спрацювати
    *lock(&state.last_power) = None; // новий вибір — без «хибних» сповіщень про зміну стану
    crate::tray::set_lang(&app, lang);
    *lock(&state.test_run) = None; // тестова група стартує заново від моменту збереження
    state.force_fetch.store(true, Ordering::SeqCst);
    state.wake.notify_one();
    Ok(view::build(&state))
}
