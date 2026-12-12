// Не показувати консоль у release-збірці на Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engine;
mod settings;
mod state;
mod tray;
mod view;

use std::sync::Arc;
use tauri::{Manager, WindowEvent};

/// Windows показує toast-сповіщення лише від застосунків із зареєстрованим AppUserModelID.
/// Реєструємо його в реєстрі поточного користувача (без прав адміністратора).
#[cfg(windows)]
fn register_aumid(identifier: &str) {
    use std::os::windows::process::CommandExt;
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{identifier}");
    let _ = std::process::Command::new("reg")
        .args(["add", &key, "/v", "DisplayName", "/t", "REG_SZ", "/d", "Світло", "/f"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .status();
}

fn main() {
    tauri::Builder::default()
        // має бути першим: другий запуск лише показує вікно першого
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        // Закриття вікна ховає його в трей, а не завершує програму
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let st = Arc::new(state::AppState::load(dir)?);
            app.manage(st.clone());

            #[cfg(windows)]
            register_aumid(&app.config().identifier);

            tray::build(app.handle())?;

            let minimized = std::env::args().any(|a| a == "--minimized");
            let configured = state::lock(&st.settings).configured;
            if !configured || !minimized {
                tray::show_main(app.handle());
            }

            tauri::async_runtime::spawn(engine::run(app.handle().clone(), st));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_cities,
            commands::list_streets,
            commands::list_buildings,
            commands::list_groups,
            commands::get_settings,
            commands::get_status,
            commands::save_settings,
            commands::refresh_now,
            commands::test_notification,
        ])
        .run(tauri::generate_context!())
        .expect("не вдалося запустити застосунок");
}
