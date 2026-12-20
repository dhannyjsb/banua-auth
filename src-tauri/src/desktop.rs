use crate::{accounts::Reply, repository::Repository, vault};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{App, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_SET_VALUE},
    RegKey,
};

const DEFAULT: &str = "Ctrl+Shift+O";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Banua Authenticator";
static OPENING: AtomicBool = AtomicBool::new(false);

#[derive(serde::Serialize, Clone)]
pub struct Settings {
    shortcut: String,
    registered: bool,
    startup: bool,
    embedded: bool,
    timeout: u32,
}
struct Desktop(Mutex<Settings>);

fn valid(s: &str) -> bool {
    let Some((mods, key)) = s.rsplit_once('+') else {
        return false;
    };
    matches!(mods, "Ctrl+Shift" | "Ctrl+Alt" | "Alt+Shift")
        && key.len() == 1
        && key.as_bytes()[0].is_ascii_uppercase()
}

fn command(path: &std::path::Path) -> Reply<String> {
    let path = path.to_str().ok_or("Invalid application path")?;
    let value = format!("\"{path}\" --startup");
    if value.encode_utf16().count() >= 260 {
        return Err("Application path is too long for startup");
    }
    Ok(value)
}

fn startup_value() -> Option<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .ok()?
        .get_value(VALUE)
        .ok()
}

fn startup_enabled() -> bool {
    startup_value().is_some_and(|v| {
        std::env::current_exe()
            .ok()
            .and_then(|p| command(&p).ok())
            .as_ref()
            == Some(&v)
    })
}

fn set_startup(enabled: bool) -> Reply<()> {
    if !cfg!(feature = "custom-protocol") {
        return Err("Startup requires the standalone executable");
    }
    let cmd = command(&std::env::current_exe().map_err(|_| "Missing executable")?)?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let error = "Windows could not update startup";
    if enabled {
        let (run, _) = root.create_subkey(RUN).map_err(|_| error)?;
        run.set_value(VALUE, &cmd).map_err(|_| error)?;
    } else if startup_enabled() {
        root.open_subkey_with_flags(RUN, KEY_SET_VALUE)
            .and_then(|run| run.delete_value(VALUE))
            .map_err(|_| error)?;
    }
    Ok(())
}

pub fn install(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let db = app.state::<Repository>().db()?;
    let (shortcut, timeout): (String, u32) =
        db.query_row("SELECT shortcut,timeout FROM desktop WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let shortcut = if valid(&shortcut) {
        shortcut
    } else {
        DEFAULT.into()
    };
    let registered = app.global_shortcut().register(shortcut.as_str()).is_ok();
    app.manage(Desktop(Mutex::new(Settings {
        shortcut,
        registered,
        timeout,
        startup: startup_enabled(),
        embedded: cfg!(feature = "custom-protocol"),
    })));
    if !std::env::args_os().any(|arg| arg == "--startup") {
        app.get_webview_window("main")
            .ok_or("Missing main window")?
            .show()?;
    }
    Ok(())
}

fn authorize(window: &Window) -> Reply<()> {
    if window.label() != "main" || vault::session().active.is_none() {
        return Err("Unlock the main vault first");
    }
    Ok(())
}

#[tauri::command]
pub fn desktop_settings(window: Window) -> Reply<Settings> {
    authorize(&window)?;
    let desktop = window.state::<Desktop>();
    let mut settings = desktop.0.lock().map_err(|_| "Settings unavailable")?;
    settings.startup = startup_enabled();
    Ok(settings.clone())
}

#[tauri::command]
pub fn set_startup_enabled(window: Window, enabled: bool) -> Reply<bool> {
    authorize(&window)?;
    set_startup(enabled)?;
    Ok(startup_enabled())
}

#[tauri::command]
pub fn save_shortcut(window: Window, shortcut: String) -> Reply<()> {
    authorize(&window)?;
    if !valid(&shortcut) {
        return Err("Choose a supported shortcut");
    }
    let desktop = window.state::<Desktop>();
    let mut settings = desktop.0.lock().map_err(|_| "Settings unavailable")?;
    if settings.registered && settings.shortcut == shortcut {
        return Ok(());
    }
    let db = window.state::<Repository>().db()?;
    let shortcuts = window.global_shortcut();
    shortcuts
        .register(shortcut.as_str())
        .map_err(|_| "Shortcut unavailable. Try a different combination.")?;
    if !matches!(
        db.execute("UPDATE desktop SET shortcut=? WHERE id=1", [&shortcut]),
        Ok(1)
    ) {
        let _ = shortcuts.unregister(shortcut.as_str());
        return Err("Could not save shortcut");
    }
    if settings.registered && shortcuts.unregister(settings.shortcut.as_str()).is_err() {
        let _ = shortcuts.unregister(shortcut.as_str());
        let _ = db.execute(
            "UPDATE desktop SET shortcut=? WHERE id=1",
            [&settings.shortcut],
        );
        return Err("Could not replace shortcut");
    }
    settings.shortcut = shortcut;
    settings.registered = true;
    Ok(())
}

#[tauri::command]
pub fn save_timeout(window: Window, timeout: u32) -> Reply<()> {
    authorize(&window)?;
    if !(5..=120).contains(&timeout) {
        return Err("Invalid timeout");
    }
    let desktop = window.state::<Desktop>();
    let mut settings = desktop.0.lock().map_err(|_| "Settings unavailable")?;
    window
        .state::<Repository>()
        .db()?
        .execute("UPDATE desktop SET timeout=? WHERE id=1", [timeout])
        .map_err(|_| "Could not save timeout")?;
    settings.timeout = timeout;
    Ok(())
}
pub fn timeout(window: &Window) -> u32 {
    window
        .state::<Desktop>()
        .0
        .lock()
        .map(|s| s.timeout)
        .unwrap_or(15)
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _, event| {
            if event.state == ShortcutState::Pressed {
                open(app)
            }
        })
        .build()
}

pub fn open(app: &AppHandle) {
    if OPENING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    // Construct WebView2 away from synchronous Windows event handlers.
    std::thread::spawn(move || {
        if let Some(popup) = app.get_webview_window("quick") {
            let _ = popup.set_focus();
        } else if matches!(app.state::<Repository>().mode(), Ok("setup")) {
            crate::tray::restore(&app);
        } else {
            let result =
                WebviewWindowBuilder::new(&app, "quick", WebviewUrl::App("index.html".into()))
                    .title("Quick Authenticator")
                    .inner_size(410., 460.)
                    .min_inner_size(360., 350.)
                    .center()
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .minimizable(false)
                    .maximizable(false)
                    .visible(false)
                    .build();
            match result {
                Ok(popup) => {
                    let handle = app.clone();
                    popup.on_window_event(move |event| match event {
                        WindowEvent::Destroyed => vault::session().dismiss_quick(),
                        WindowEvent::Focused(false) => {
                            // WebView2 may transfer focus to its child during creation.
                            // Recheck the native top-level window after focus settles.
                            if let Some(w)=handle.get_webview_window("quick"){
                                std::thread::spawn(move||{
                                    std::thread::sleep(std::time::Duration::from_millis(200));
                                    if let Ok(hwnd)=w.hwnd(){
                                        if unsafe{windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow()}!=hwnd.0{
                                            let _=w.close();
                                        }
                                    }
                                });
                            }
                        }
                        _ => {}
                    });
                    let _ = popup.show();
                    let _ = popup.set_focus();
                }
                Err(_) => crate::tray::restore(&app),
            }
        }
        OPENING.store(false, Ordering::Release);
    });
}

#[tauri::command]
pub fn dismiss_quick(window: Window) -> Reply<()> {
    if window.label() != "quick" {
        return Err("Unavailable");
    }
    window.close().map_err(|_| "Unable to close")
}

#[test]
fn shortcut_allowlist_and_startup_path() {
    assert!(valid(DEFAULT));
    assert!(valid("Ctrl+Alt+K"));
    for s in [
        "Alt+F4",
        "Ctrl+A",
        "Ctrl+Shift+1",
        "Ctrl+Shift+OO",
        "Ctrl+Shift+O --startup",
    ] {
        assert!(!valid(s))
    }
    assert_eq!(
        command(std::path::Path::new(r"C:\My Apps\banua.exe")).unwrap(),
        r#""C:\My Apps\banua.exe" --startup"#
    );
}
