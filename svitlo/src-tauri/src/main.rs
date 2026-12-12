// Не показувати консоль у release-збірці на Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engine;
mod i18n;
mod settings;
mod state;
mod tray;
mod view;

use std::sync::Arc;
use tauri::{Manager, WindowEvent};

/// Windows показує toast-сповіщення з іменем і значком лише для застосунків із зареєстрованим
/// AppUserModelID. Реєструємо його в реєстрі поточного користувача (без прав адміністратора);
/// деінсталятор прибирає цей ключ (див. nsis/hooks.nsh).
#[cfg(windows)]
fn register_aumid(identifier: &str, icon: &std::path::Path) {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE,
        REG_SZ,
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let sub = wide(&format!(r"Software\Classes\AppUserModelId\{identifier}"));
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if rc != 0 {
            return;
        }
        for (name, value) in [
            ("DisplayName", "Svitlo".to_string()),
            ("IconUri", icon.display().to_string()),
            ("IconBackgroundColor", "FFFFC83D".to_string()),
        ] {
            let (n, v) = (wide(name), wide(&value));
            RegSetValueExW(key, n.as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
        }
        RegCloseKey(key);
    }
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

            // значок для заголовка сповіщень (Windows бере його з файлу на диску)
            let icon_path = st.dir.join("icon.png");
            let _ = std::fs::write(&icon_path, include_bytes!("../icons/128x128.png"));
            #[cfg(windows)]
            register_aumid(&app.config().identifier, &icon_path);

            let lang = state::lock(&st.settings).lang;
            tray::build(app.handle(), lang)?;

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
            commands::uninstall_app,
        ])
        .run(tauri::generate_context!())
        .expect("не вдалося запустити застосунок");
}
