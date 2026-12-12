use crate::state::AppState;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const ICON_ON: &[u8] = include_bytes!("../icons/tray-on.png");
const ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");
const ICON_UNKNOWN: &[u8] = include_bytes!("../icons/tray-unknown.png");

fn icon_for(state: &str) -> &'static [u8] {
    match state {
        "on" => ICON_ON,
        "off" => ICON_OFF,
        _ => ICON_UNKNOWN,
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Відкрити", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "Перевірити графік зараз", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Вийти", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &refresh, &quit])?;

    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_UNKNOWN)?)
        .tooltip("Світло")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "refresh" => {
                let st = app.state::<Arc<AppState>>();
                st.force_fetch.store(true, Ordering::SeqCst);
                st.wake.notify_one();
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Міняє іконку (лампочка увімкнена / вимкнена / невідомо) та підказку.
pub fn update(app: &AppHandle, state: &str, tooltip: &str) {
    if let Some(tray) = app.tray_by_id("main") {
        if let Ok(img) = Image::from_bytes(icon_for(state)) {
            let _ = tray.set_icon(Some(img));
        }
        let _ = tray.set_tooltip(Some(tooltip));
    }
    // значок вікна (панель завдань) теж показує стан: лампочка горить / погасла
    if let Some(w) = app.get_webview_window("main") {
        if let Ok(img) = Image::from_bytes(icon_for(state)) {
            let _ = w.set_icon(img);
        }
        // заголовок вікна видно у віконці-підказці над кнопкою на панелі завдань
        let _ = w.set_title(&format!("Світло · {tooltip}"));
    }
}
