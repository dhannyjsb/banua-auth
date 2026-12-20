use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, WindowEvent,
};

pub fn restore(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn install(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let open = MenuItem::with_id(app, "open", "Open Banua Authenticator", true, None::<&str>)?;
    let quick = MenuItem::with_id(app, "quick", "Quick Authenticator", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quick, &quit])?;
    TrayIconBuilder::with_id("banua")
        .icon(
            app.default_window_icon()
                .ok_or("Missing application icon")?
                .clone(),
        )
        .tooltip("Banua Authenticator")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "quick" => crate::desktop::open(app),
            "open" => restore(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                restore(tray.app_handle());
            }
        })
        .build(app)?;

    let main = app
        .get_webview_window("main")
        .ok_or("Missing main window")?;
    let window = main.clone();
    main.on_window_event(move |event| {
        if matches!(event, WindowEvent::CloseRequested { .. }) {
            window.app_handle().exit(0)
        }
        if matches!(event, WindowEvent::Resized(_)) && window.is_minimized().unwrap_or(false) {
            crate::vault::lock();
            let _ = window.hide();
        }
    });
    Ok(())
}
