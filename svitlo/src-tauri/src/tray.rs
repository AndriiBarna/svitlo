use crate::i18n::{t, Lang};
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

fn make_menu(app: &AppHandle, lang: Lang) -> tauri::Result<Menu<tauri::Wry>> {
    let show = MenuItem::with_id(app, "show", t(lang, "tray.open"), true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", t(lang, "tray.refresh"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", t(lang, "tray.quit"), true, None::<&str>)?;
    Menu::with_items(app, &[&show, &refresh, &quit])
}

/// Перебудовує меню трея після зміни мови.
pub fn set_lang(app: &AppHandle, lang: Lang) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), make_menu(app, lang)) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn build(app: &AppHandle, lang: Lang) -> tauri::Result<()> {
    let menu = make_menu(app, lang)?;

    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_UNKNOWN)?)
        .tooltip("Svitlo")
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
        #[cfg(windows)]
        set_taskbar_icon(&w, state);
        // заголовок вікна видно у віконці-підказці над кнопкою на панелі завдань
        let _ = w.set_title(&format!("Svitlo · {tooltip}"));
    }
}

/// Кнопка на панелі завдань бере «велику» іконку вікна; `set_icon` міняє лише малу,
/// тому надсилаємо WM_SETICON напряму (іконки створюємо один раз і кешуємо).
#[cfg(windows)]
fn set_taskbar_icon(w: &tauri::WebviewWindow, state: &str) {
    use std::sync::OnceLock;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIcon, IsIconic, IsWindowVisible, SendMessageW, SetClassLongPtrW, ShowWindow, GCLP_HICON, GCLP_HICONSM,
        ICON_BIG, ICON_SMALL, SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNA, WM_SETICON,
    };
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    static LAST_IDX: AtomicUsize = AtomicUsize::new(usize::MAX);

    static ICONS: OnceLock<[isize; 3]> = OnceLock::new();
    let icons = ICONS.get_or_init(|| {
        // PNG → піксели → HICON (CreateIconFromResourceEx з «сирим» PNG повертав 0 і іконка не мінялась)
        let make = |bytes: &'static [u8]| -> isize {
            let Ok(img) = Image::from_bytes(bytes) else { return 0 };
            let (w, h) = (img.width() as usize, img.height() as usize);
            let mut bgra = img.rgba().to_vec();
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2); // RGBA → BGRA
            }
            let and_mask = vec![0u8; w * h];
            let h_icon = unsafe { CreateIcon(0 as _, w as i32, h as i32, 1, 32, and_mask.as_ptr(), bgra.as_ptr()) };
            h_icon as isize
        };
        let r = [make(ICON_ON), make(ICON_OFF), make(ICON_UNKNOWN)];
        if r.contains(&0) {
            eprintln!("[tray] не вдалося створити іконку панелі завдань: {r:?}");
        }
        r
    });
    let idx = match state {
        "on" => 0,
        "off" => 1,
        _ => 2,
    };
    let h = icons[idx];
    if h == 0 {
        return;
    }
    if let Ok(hwnd) = w.hwnd() {
        let hwnd = hwnd.0 as _;
        unsafe {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, h);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, h);
            // кнопка на панелі завдань може брати іконку класу вікна — міняємо й її
            SetClassLongPtrW(hwnd, GCLP_HICON, h);
            SetClassLongPtrW(hwnd, GCLP_HICONSM, h);
            // Windows 11 не перемальовує кнопку живцем (оновлюється лише коли вікно ховають і показують знову) —
            // робимо це самі, але лише коли іконка справді змінилась і вікно вже на екрані
            let changed = LAST_IDX.swap(idx, AtomicOrdering::SeqCst) != idx;
            if changed && IsWindowVisible(hwnd) != 0 {
                let minimized = IsIconic(hwnd) != 0;
                ShowWindow(hwnd, SW_HIDE);
                ShowWindow(hwnd, if minimized { SW_SHOWMINNOACTIVE } else { SW_SHOWNA });
            }
        }
    }
}
