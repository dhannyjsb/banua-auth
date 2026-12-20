#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use tauri::Manager;

fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let dir = app.path().app_local_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("banua.sqlite3");
    database::initialize(&path)?;
    app.manage(repository::Repository(path));
    platform::subscribe(
        app.get_webview_window("main")
            .ok_or("Missing window")?
            .hwnd()?
            .0,
    )?;
    vault::start_timer();
    tray::install(app)?;
    desktop::install(app)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            tray::restore(app)
        }))
        .plugin(desktop::plugin())
        .setup(|app| {
            if let Err(error) = start(app) {
                platform::fatal(&format!(
                    "Banua Authenticator could not start.\n\n{error}\n\nData folder: %LOCALAPPDATA%\\{}",
                    app.config().identifier
                ));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop::desktop_settings,
            desktop::save_shortcut,
            desktop::set_startup_enabled,
            desktop::save_timeout,
            desktop::dismiss_quick,
            backup::export_backup,
            backup::restore_backup,
            commands::examples,
            accounts::list,
            accounts::change,
            accounts::copy_code,
            import::preview,
            import::confirm,
            import::cancel,
            commands::status,
            commands::mode,
            commands::unlock,
            commands::lock,
            commands::activity
        ])
        .build(tauri::generate_context!())
        .expect("Cannot start Banua Authenticator")
        .run(|_, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                vault::lock();
                clipboard::clear_retry(None);
            }
        });
}
mod accounts;
mod backup;
mod clipboard;
mod commands;
mod crypto;
mod database;
mod desktop;
mod engine;
mod import;
mod platform;
mod qr;
mod repository;
mod tray;
mod vault;
