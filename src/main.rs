#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod backup;
mod camera;
mod clipboard;
mod cloud;
mod crypto;
mod database;
mod engine;
mod import;
mod platform;
mod qr;
mod repository;
mod signing;
mod sync;
mod system;
mod telemetry;
mod update;
mod vault;

use accounts::{Card, Change, Reply};
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use repository::Repository;
use secrecy::SecretString;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    time::Duration,
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};
use zeroize::Zeroizing;

slint::include_modules!();

static DATA: OnceLock<PathBuf> = OnceLock::new();
fn repo() -> Repository {
    Repository(DATA.get().expect("data path is set in main").clone())
}

/// State owned by the UI thread.
#[derive(Default)]
struct State {
    main: Option<slint::Weak<MainWindow>>,
    quick: Option<QuickWindow>,
    quick_focused: bool,
    /// Window that already has its icon; hiding and showing can make a new one.
    icon_for: Option<isize>,
    quick_icon_for: Option<isize>,
    unlocked: bool,
    token: String,
    cards: Vec<Card>,
    hotkeys: Option<GlobalHotKeyManager>,
    hotkey: Option<HotKey>,
    tray: Option<TrayIcon>,
    last_input: u32,
    ticks: u32,
    notice_until: u32,
    /// Codes already read into the pending import, so the camera looks past them.
    scanned: Vec<Zeroizing<String>>,
    update: Option<update::Release>,
    /// Accounts chosen for QR codes and the one on screen. Codes are drawn on demand.
    qr: Vec<String>,
    qr_index: usize,
}
thread_local!(static STATE: RefCell<State> = RefCell::default());
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
fn main_window() -> Option<MainWindow> {
    with(|s| s.main.as_ref().and_then(slint::Weak::upgrade))
}

fn with_key<T>(label: &str, f: impl FnOnce(&crypto::Key) -> Reply<T>) -> Reply<T> {
    let state = vault::session();
    let key = &state.for_window(label).ok_or("Locked")?.key;
    f(key)
}

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}
/// Update rows in place so scrolling and focus survive the one second refresh.
fn refresh_model<T: Clone + PartialEq + 'static>(
    current: ModelRc<T>,
    rows: Vec<T>,
) -> Option<ModelRc<T>> {
    if current.row_count() != rows.len() {
        return Some(model(rows));
    }
    for (i, row) in rows.into_iter().enumerate() {
        if current.row_data(i).as_ref() != Some(&row) {
            current.set_row_data(i, row);
        }
    }
    None
}

fn row(card: &Card) -> AccountRow {
    let info = &card.info;
    let title = if info.issuer.is_empty() {
        &info.name
    } else {
        &info.issuer
    };
    let subtitle = [
        if info.issuer.is_empty() {
            ""
        } else {
            &info.name
        },
        &info.category,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let initial = if info.icon.is_empty() {
        title.chars().take(1).collect::<String>().to_uppercase()
    } else {
        info.icon.clone()
    };
    let half = card.code.len() / 2;
    AccountRow {
        id: card.id.as_str().into(),
        title: title.as_str().into(),
        subtitle: if subtitle.is_empty() {
            info.algorithm.into()
        } else {
            subtitle.into()
        },
        initial: initial.into(),
        code: format!("{} {}", &card.code[..half], &card.code[half..]).into(),
        remaining: card.remaining as i32,
        period: info.period as i32,
        hotp: info.counter.is_some(),
        counter: info.counter.clone().unwrap_or_default().into(),
        favorite: info.favorite,
        // A stable colour per service name.
        tint: (title.bytes().map(u32::from).sum::<u32>() % 5) as i32,
    }
}

fn matches(card: &Card, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    [&card.info.issuer, &card.info.name, &card.info.category]
        .iter()
        .any(|v| v.to_lowercase().contains(&query))
}

fn load(label: &str) -> Reply<Vec<Card>> {
    with_key(label, |key| accounts::cards(&repo().db()?, key))
}

/// Re-render the account lists from the cards already loaded.
fn render() {
    if let Some(ui) = main_window() {
        with(|s| {
            let mut categories: Vec<&str> = s
                .cards
                .iter()
                .map(|c| c.info.category.as_str())
                .filter(|c| !c.is_empty())
                .collect();
            categories.sort_unstable();
            categories.dedup();
            let filters: Vec<SharedString> = ["All", "Favorites"]
                .into_iter()
                .chain(categories)
                .map(Into::into)
                .collect();
            if ui.get_filters().iter().ne(filters.iter().cloned()) {
                ui.set_filter_index(0);
                ui.set_filters(model(filters.clone()));
            }
            let filter = ui.get_filter_index().max(0) as usize;
            let query = ui.get_query();
            let rows: Vec<AccountRow> = s
                .cards
                .iter()
                .filter(|c| match filter {
                    0 => true,
                    1 => c.info.favorite,
                    n => filters
                        .get(n)
                        .is_some_and(|f| f.as_str() == c.info.category),
                })
                .filter(|c| matches(c, &query))
                .map(row)
                .collect();
            ui.set_total(s.cards.len() as i32);
            if let Some(new) = refresh_model(ui.get_accounts(), rows) {
                ui.set_accounts(new);
            }
        });
    }
    render_quick();
}

fn quick_rows(query: &str) -> Vec<AccountRow> {
    with(|s| {
        let mut hits: Vec<&Card> = s.cards.iter().filter(|c| matches(c, query)).collect();
        hits.sort_by_key(|c| !c.info.favorite);
        hits.into_iter().map(row).collect()
    })
}
fn render_quick() {
    let Some(quick) = with(|s| s.quick.as_ref().map(ComponentHandle::clone_strong)) else {
        return;
    };
    let unlocked = vault::session().for_window("quick").is_some();
    quick.set_unlocked(unlocked);
    let rows = if unlocked {
        quick_rows(&quick.get_query())
    } else {
        vec![]
    };
    if quick.get_selected() >= rows.len() as i32 {
        quick.set_selected(0);
    }
    if let Some(new) = refresh_model(quick.get_accounts(), rows) {
        quick.set_accounts(new);
    }
}

fn reload() {
    let quick_open = with(|s| s.quick.is_some());
    let label = if vault::session().for_window("main").is_some() {
        "main"
    } else if quick_open && vault::session().for_window("quick").is_some() {
        "quick"
    } else {
        with(|s| s.cards.clear());
        render();
        return;
    };
    match load(label) {
        Ok(cards) => with(|s| s.cards = cards),
        Err(e) => {
            with(|s| s.cards.clear());
            if let Some(ui) = main_window() {
                ui.set_error(e.into());
            }
        }
    }
    render();
}

fn notice(ui: &MainWindow, text: impl Into<SharedString>) {
    ui.set_notice(text.into());
    with(|s| s.notice_until = s.ticks + 10);
}

fn go(ui: &MainWindow, screen: &str) {
    ui.set_error("".into());
    ui.set_notice("".into());
    ui.set_screen(screen.into());
}

/// Follow the vault: show the gate once it locks and the accounts once it opens.
fn sync_lock(ui: &MainWindow) {
    let unlocked = vault::session().for_window("main").is_some();
    if unlocked == with(|s| s.unlocked) {
        return;
    }
    with(|s| s.unlocked = unlocked);
    ui.set_hidden_codes(false);
    ui.set_query("".into());
    ui.set_preview(model(vec![]));
    ui.set_picks(model(vec![]));
    close_qr(ui);
    ui.set_editing(EditForm::default());
    if unlocked {
        go(ui, "accounts");
        load_settings(ui);
        start_sync();
    } else {
        go(ui, "gate");
        ui.set_mode(repo().mode().unwrap_or_default().into());
    }
    reload();
}

fn settings_row() -> (String, u32) {
    repo()
        .db()
        .ok()
        .and_then(|db| {
            db.query_row("SELECT shortcut,timeout FROM desktop WHERE id=1", [], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?))
            })
            .ok()
        })
        .filter(|(s, _)| system::valid_shortcut(s))
        .unwrap_or_else(|| ("Ctrl+Shift+O".into(), 15))
}
fn load_settings(ui: &MainWindow) {
    let (shortcut, timeout) = settings_row();
    if let Some((mods, key)) = shortcut.rsplit_once('+') {
        ui.set_shortcut_mod(match mods {
            "Ctrl+Alt" => 1,
            "Alt+Shift" => 2,
            _ => 0,
        });
        ui.set_shortcut_key(key.bytes().next().map_or(14, |b| i32::from(b - b'A')));
    }
    ui.set_shortcut(shortcut.into());
    ui.set_timeout(timeout as i32);
    ui.set_startup(system::startup_enabled());
    ui.set_registered(with(|s| s.hotkey.is_some()));
    ui.set_cloud_available(cloud::configured());
    ui.set_telemetry_available(telemetry::configured());
    ui.set_telemetry(telemetry::enabled(&repo()));
    ui.set_cloud_connected(sync::connected(&repo()));
    ui.set_mode(repo().mode().unwrap_or_default().into());
}

/// Sync quietly in the background; only linked vaults do anything.
fn start_sync() {
    if !sync::connected(&repo()) {
        return;
    }
    std::thread::spawn(|| {
        let result = sync::run(&repo());
        let _ = slint::invoke_from_event_loop(move || synced(result));
    });
}
fn synced(result: Reply<bool>) {
    let Some(ui) = main_window() else { return };
    match result {
        Ok(true) => {
            reload();
            notice(&ui, "Synced");
        }
        Ok(false) => {}
        Err(e) if vault::session().active.is_some() => ui.set_error(e.into()),
        Err(_) => {}
    }
}

fn register(shortcut: &str) -> Reply<()> {
    const ERROR: &str = "Shortcut unavailable. Try a different combination.";
    let next: HotKey = shortcut.parse().map_err(|_| ERROR)?;
    with(|s| {
        let manager = s.hotkeys.as_ref().ok_or(ERROR)?;
        if s.hotkey == Some(next) {
            return Ok(());
        }
        manager.register(next).map_err(|_| ERROR)?;
        if let Some(old) = s.hotkey.replace(next) {
            let _ = manager.unregister(old);
        }
        Ok(())
    })
}

fn unlock(label: &'static str, setup: bool, password: Option<SecretString>) {
    let ticket = {
        let mut state = vault::session();
        let Ok(ticket) = state.begin() else { return };
        state.quick_pending = label == "quick";
        ticket
    };
    set_busy(true);
    std::thread::spawn(move || {
        let result = repo().access(setup, password.as_ref());
        let ok = vault::session().finish(ticket, result).is_ok();
        let _ = slint::invoke_from_event_loop(move || {
            set_busy(false);
            let message = if ok {
                ""
            } else if setup {
                "Could not create vault. Restart to check its status."
            } else {
                "Could not unlock. Check your password or PIN. After 5 wrong PINs, wait a minute."
            };
            if label == "main" {
                if let Some(ui) = main_window() {
                    ui.set_error(message.into());
                    sync_lock(&ui);
                }
            } else {
                with(|s| {
                    if let Some(quick) = &s.quick {
                        quick.set_error(message.into());
                    }
                });
                reload();
            }
        });
    });
}
fn set_busy(busy: bool) {
    if let Some(ui) = main_window() {
        ui.set_busy(busy);
    }
    with(|s| {
        if let Some(quick) = &s.quick {
            quick.set_busy(busy);
        }
    });
}

fn show_preview(ui: &MainWindow, preview: import::Preview, restoring: bool) {
    let new = preview.rows.iter().filter(|r| !r.duplicate).count();
    let ready = preview.received == preview.total as usize;
    ui.set_preview_summary(
        if restoring {
            format!("{new} new · {} duplicates", preview.rows.len() - new)
        } else {
            format!(
                "{} of {} parts · {new} new",
                preview.received, preview.total
            )
        }
        .into(),
    );
    let rows = preview
        .rows
        .into_iter()
        .map(|r| {
            let info = r.info;
            let kind = match &info.counter {
                Some(counter) => format!("HOTP · counter {counter}"),
                None => format!("TOTP · {}s", info.period),
            };
            PreviewRow {
                title: format!(
                    "{} · {}",
                    if info.issuer.is_empty() {
                        "Account"
                    } else {
                        &info.issuer
                    },
                    info.name
                )
                .into(),
                detail: format!("{kind} · {} · {} digits", info.algorithm, info.digits).into(),
                duplicate: r.duplicate,
            }
        })
        .collect();
    with(|s| s.token = preview.token);
    ui.set_preview(model(rows));
    ui.set_preview_ready(ready);
    ui.set_preview_new(new as i32);
    ui.set_restoring(restoring);
    go(ui, "preview");
}

/// Run a slow step off the UI thread and deliver its result back to the window.
fn background<T: Send + 'static>(
    ui: &MainWindow,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&MainWindow, T) + Send + 'static,
) {
    ui.set_busy(true);
    ui.set_error("".into());
    ui.set_notice("".into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let result = work();
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.set_busy(false);
            done(&ui, result);
        });
    });
}

fn session_stamp() -> Reply<(u64, u64)> {
    let state = vault::session();
    if state.active.is_none() {
        return Err("Locked");
    }
    Ok((state.generation, state.import_generation))
}

fn import_from(ui: &MainWindow, source: &str, input: Zeroizing<String>) {
    let Ok(stamp) = session_stamp() else { return };
    let parent = system::Parent(system::hwnd(ui.window()));
    let source = source.to_owned();
    background(
        ui,
        move || -> Reply<Option<import::Migration>> {
            let text = match source.as_str() {
                "text" => input,
                "clipboard" => qr::clipboard()?,
                _ => {
                    let Some(path) = parent
                        .dialog()
                        .add_filter("QR image", &["png", "jpg", "jpeg"])
                        .pick_file()
                    else {
                        return Ok(None);
                    };
                    qr::file(&path)?
                }
            };
            import::parse(text.trim()).map(Some)
        },
        move |ui, parsed| {
            let result = parsed.and_then(|migration| {
                let Some(migration) = migration else {
                    return Ok(None);
                };
                let mut state = vault::session();
                if stamp != (state.generation, state.import_generation) {
                    return Err("Session expired");
                }
                let key = &state.active.as_ref().ok_or("Locked")?.key;
                let existing = accounts::all(&repo().db()?, key)?;
                let batch = state
                    .import
                    .get_or_insert_with(|| import::Batch::empty(&migration));
                batch.add(migration)?;
                Ok(Some(batch.preview(&existing)))
            });
            match result {
                Ok(Some(preview)) => show_preview(ui, preview, false),
                Ok(None) => {}
                Err(e) => ui.set_error(e.into()),
            }
        },
    );
}

/// Show the camera until it reads a code, then treat it like pasted text.
fn scan(ui: &MainWindow) {
    static PENDING: AtomicBool = AtomicBool::new(false);
    if session_stamp().is_err() {
        return;
    }
    let id = camera::begin();
    let back = ui.get_screen();
    ui.set_scan_frame(slint::Image::default());
    ui.set_scan_return(back.clone());
    go(ui, "scan");
    let skip = with(|s| s.scanned.clone());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let frames = weak.clone();
        let result = camera::scan(id, &skip, |frame| {
            // Drop frames while the window is still drawing the last one.
            if PENDING.swap(true, Ordering::SeqCst) {
                return;
            }
            let sent = frames.upgrade_in_event_loop(move |ui| {
                PENDING.store(false, Ordering::SeqCst);
                if camera::current(id) {
                    ui.set_scan_frame(slint::Image::from_rgb8(
                        slint::SharedPixelBuffer::clone_from_slice(
                            &frame.rgb,
                            frame.width,
                            frame.height,
                        ),
                    ));
                }
            });
            if sent.is_err() {
                PENDING.store(false, Ordering::SeqCst);
            }
        });
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if !camera::current(id) {
                return;
            }
            camera::stop();
            ui.set_scan_frame(slint::Image::default());
            go(&ui, &back);
            match result {
                Ok(Some(text)) => {
                    with(|s| s.scanned.push(text.clone()));
                    import_from(&ui, "text", Zeroizing::new(text.trim().to_owned()));
                }
                Ok(None) => {}
                Err(e) => ui.set_error(e.into()),
            }
        });
    });
}

/// Draw the QR code of the chosen account at `qr_index`, read fresh from the vault.
fn show_qr(ui: &MainWindow) {
    let Some(id) = with(|s| s.qr.get(s.qr_index).cloned()) else {
        return close_qr(ui);
    };
    let result = with_key("main", |key| {
        let rows = accounts::all(&repo().db()?, key)?;
        let (_, account) = rows
            .iter()
            .find(|(i, _)| *i == id)
            .ok_or("Account not found")?;
        let uri = import::otpauth(account);
        let code = qrcode::QrCode::new(uri.as_bytes()).map_err(|_| "Could not make a QR code")?;
        let size = code.width() as u32;
        let mut pixels = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(size, size);
        for (pixel, color) in pixels.make_mut_slice().iter_mut().zip(code.to_colors()) {
            let v = if color == qrcode::Color::Dark { 0 } else { 255 };
            *pixel = slint::Rgb8Pixel { r: v, g: v, b: v };
        }
        let label = if account.issuer.is_empty() {
            account.name.clone()
        } else {
            format!("{} · {}", account.issuer, account.name)
        };
        Ok((slint::Image::from_rgb8(pixels), label))
    });
    match result {
        Ok((image, label)) => {
            if let Some(hwnd) = system::hwnd(ui.window()) {
                system::hide_from_capture(hwnd, true);
            }
            ui.set_qr_image(image);
            ui.set_qr_label(label.into());
            ui.set_qr_index(with(|s| s.qr_index) as i32);
            ui.set_qr_count(with(|s| s.qr.len()) as i32);
        }
        Err(e) => {
            close_qr(ui);
            ui.set_error(e.into());
        }
    }
}
/// Showing or saving secrets asks for the vault password or PIN again, so an
/// unlocked, unattended PC does not give them away. A Windows-protected vault has none.
fn reauth(vault: &SecretString) -> Reply<()> {
    let repo = repo();
    if repo.mode()? == "windows" {
        return Ok(());
    }
    repo.access(false, Some(vault))
        .map(drop)
        .map_err(|_| "Wrong vault password or PIN. After 5 wrong PINs, wait a minute.")
}
fn close_qr(ui: &MainWindow) {
    with(|s| {
        s.qr.clear();
        s.qr_index = 0;
    });
    ui.set_qr_image(slint::Image::default());
    if let Some(hwnd) = system::hwnd(ui.window()) {
        system::hide_from_capture(hwnd, false);
    }
    ui.set_qr_label("".into());
    ui.set_qr_count(0);
    ui.set_qr_index(0);
}

fn cancel_import() {
    with(|s| s.scanned.clear());
    let mut state = vault::session();
    state.import_generation = state.import_generation.wrapping_add(1);
    state.import = None;
}

fn change(ui: &MainWindow, id: &str, operation: Change) -> bool {
    let result = with_key("main", |key| {
        accounts::modify(&mut repo().db()?, key, id, operation)
    });
    match result {
        Ok(()) => {
            ui.set_error("".into());
            reload();
            start_sync();
            true
        }
        Err(e) => {
            ui.set_error(e.into());
            false
        }
    }
}

fn copy(label: &str, id: &str) -> Reply<u32> {
    let timeout = settings_row().1;
    with_key(label, |key| {
        clipboard::copy(accounts::code(&repo().db()?, key, id)?, timeout)
    })?;
    Ok(timeout)
}

fn show_main() {
    if let Some(ui) = main_window() {
        ui.window().set_minimized(false);
        if ui.show().is_ok() {
            if let Some(hwnd) = system::hwnd(ui.window()) {
                system::activate(hwnd);
            }
        }
    }
}

fn dismiss_quick() {
    if let Some(quick) = with(|s| s.quick.take()) {
        let _ = quick.hide();
        vault::session().dismiss_quick();
        if vault::session().active.is_none() {
            with(|s| s.cards.clear());
        }
    }
}

fn open_quick() {
    if let Some(hwnd) = with(|s| s.quick.as_ref().and_then(|q| system::hwnd(q.window()))) {
        system::activate(hwnd);
        return;
    }
    let mode = repo().mode().unwrap_or_default();
    if mode == "setup" {
        show_main();
        return;
    }
    let Ok(quick) = QuickWindow::new() else {
        show_main();
        return;
    };
    quick.set_mode(mode.into());
    quick.on_dismiss(dismiss_quick);
    quick.window().on_close_requested(|| {
        // Defer so the window is not dropped inside its own callback.
        Timer::single_shot(Duration::ZERO, dismiss_quick);
        slint::CloseRequestResponse::KeepWindowShown
    });
    quick.on_unlock(|password| {
        let password = (!password.is_empty()).then(|| SecretString::from(password.to_string()));
        unlock("quick", false, password);
    });
    quick.on_search(render_quick);
    quick.on_copy(|index| {
        let Some(quick) = with(|s| s.quick.as_ref().map(ComponentHandle::clone_strong)) else {
            return;
        };
        let Some(item) = quick.get_accounts().row_data(index.max(0) as usize) else {
            return;
        };
        match copy("quick", &item.id) {
            Ok(_) => Timer::single_shot(Duration::ZERO, dismiss_quick),
            Err(_) => quick.set_error("Copy failed. Try again.".into()),
        }
    });
    if quick.show().is_err() {
        return;
    }
    with(|s| {
        s.quick_focused = false;
        s.quick = Some(quick.clone_strong());
    });
    reload();
    if let Some(hwnd) = system::hwnd(quick.window()) {
        system::activate(hwnd);
    }
    quick.invoke_focus_input();
}

/// Runs four times a second: lock state, minimize, activity, popup focus and codes.
fn tick() {
    let Some(ui) = main_window() else { return };
    let ticks = with(|s| {
        s.ticks = s.ticks.wrapping_add(1);
        s.ticks
    });
    if ui.window().is_minimized() {
        vault::lock();
        ui.window().set_minimized(false);
        let _ = ui.hide();
    }
    let hwnd = system::hwnd(ui.window());
    if hwnd != with(|s| std::mem::replace(&mut s.icon_for, hwnd)) {
        hwnd.into_iter().for_each(|h| {
            system::set_icon(h);
            system::frameless(h);
        });
    }
    // Input only counts as activity while one of our windows has the focus.
    let input = system::last_input();
    let (quick, was_focused) = with(|s| {
        (
            s.quick.as_ref().and_then(|q| system::hwnd(q.window())),
            s.quick_focused,
        )
    });
    // Set after the window is fully created; earlier, Windows' default icon replaces it.
    if quick != with(|s| std::mem::replace(&mut s.quick_icon_for, quick)) {
        quick.into_iter().for_each(system::set_icon);
    }
    let focused = [system::hwnd(ui.window()), quick]
        .into_iter()
        .flatten()
        .any(system::is_foreground);
    if focused && input != with(|s| s.last_input) {
        vault::session().touch();
    }
    with(|s| s.last_input = input);
    if let Some(hwnd) = quick {
        if system::is_foreground(hwnd) {
            with(|s| s.quick_focused = true);
        } else if was_focused {
            dismiss_quick();
        }
    }
    sync_lock(&ui);
    // Leaving the scan screen for any reason, including a lock, releases the camera.
    if ui.get_screen() != "scan" && ui.get_scan_frame().size().width > 0 {
        ui.set_scan_frame(slint::Image::default());
        camera::stop();
    }
    if ticks % 4 == 0 {
        let visible = ui.window().is_visible() && ui.get_screen() == "accounts";
        if visible || with(|s| s.quick.is_some()) {
            reload();
        }
    }
    if with(|s| s.notice_until == ticks) {
        ui.set_notice("".into());
    }
}

fn wire(ui: &MainWindow) {
    macro_rules! on {
        ($setter:ident, |$ui:ident $(, $arg:ident)*| $body:block) => {{
            let weak = ui.as_weak();
            ui.$setter(move |$($arg),*| {
                if let Some($ui) = weak.upgrade() {
                    $body
                }
            });
        }};
    }
    on!(on_unlock, |ui, first, second, protect| {
        let setup = ui.get_mode() == "setup";
        if ui.get_mode() == "pin" {
            ui.set_error("".into());
            unlock("main", false, Some(SecretString::from(first.to_string())));
            return;
        }
        let needed = ui.get_mode() == "password" || (setup && protect);
        let value = Zeroizing::new(first.to_string());
        if needed && (value.chars().count() < 12 || value.len() > 1024) {
            ui.set_error("Use at least 12 characters and at most 1,024 bytes.".into());
        } else if setup && needed && first != second {
            ui.set_error("Passwords do not match.".into());
        } else {
            ui.set_error("".into());
            unlock(
                "main",
                setup,
                needed.then(|| SecretString::from(value.to_string())),
            );
        }
    });
    on!(on_lock, |ui| {
        vault::lock();
        sync_lock(&ui);
    });
    ui.on_search(render);
    on!(on_copy, |ui, id| {
        match copy("main", &id) {
            Ok(timeout) => notice(&ui, format!("Copied · clears in {timeout}s")),
            Err(e) => ui.set_error(e.into()),
        }
    });
    on!(on_favorite, |ui, id| {
        change(&ui, &id, Change::Favorite);
    });
    on!(on_advance, |ui, id, counter| {
        change(
            &ui,
            &id,
            Change::Advance {
                counter: counter.to_string(),
            },
        );
    });
    on!(on_open_edit, |ui, id| {
        let form = with(|s| {
            s.cards.iter().find(|c| c.id == id.as_str()).map(|c| {
                let i = &c.info;
                EditForm {
                    id: id.clone(),
                    issuer: i.issuer.as_str().into(),
                    name: i.name.as_str().into(),
                    category: i.category.as_str().into(),
                    icon: i.icon.as_str().into(),
                    detail: match &i.counter {
                        Some(n) => format!("{} · {} digits · counter {n}", i.algorithm, i.digits),
                        None => {
                            format!("{} · {} digits · {}s", i.algorithm, i.digits, i.period)
                        }
                    }
                    .into(),
                }
            })
        });
        if let Some(form) = form {
            ui.set_editing(form);
            go(&ui, "edit");
        }
    });
    on!(on_save_edit, |ui, issuer, name, category, icon| {
        let id = ui.get_editing().id;
        let operation = Change::Edit {
            name: name.into(),
            issuer: issuer.into(),
            category: category.into(),
            icon: icon.into(),
        };
        if change(&ui, &id, operation) {
            go(&ui, "accounts");
        }
    });
    on!(on_move_account, |ui, direction| {
        let operation = if direction == "up" {
            Change::Up
        } else {
            Change::Down
        };
        if change(&ui, &ui.get_editing().id, operation) {
            notice(&ui, format!("Moved {direction}"));
        }
    });
    on!(on_delete_account, |ui| {
        if change(&ui, &ui.get_editing().id, Change::Delete) {
            go(&ui, "accounts");
        }
    });
    on!(on_navigate, |ui, screen| {
        cancel_import();
        close_qr(&ui);
        go(&ui, &screen);
        if screen == "backup" {
            let picks = with(|s| {
                s.cards
                    .iter()
                    .map(|c| Pick {
                        id: c.id.as_str().into(),
                        title: if c.info.issuer.is_empty() {
                            c.info.name.as_str().into()
                        } else {
                            format!("{} · {}", c.info.issuer, c.info.name).into()
                        },
                        chosen: true,
                    })
                    .collect()
            });
            ui.set_picks(model(picks));
        }
        if screen == "settings" {
            load_settings(&ui);
        }
        if screen == "accounts" {
            reload();
        }
    });
    on!(on_cancel_preview, |ui| {
        cancel_import();
        ui.set_preview(model(vec![]));
        go(&ui, "accounts");
        reload();
    });
    on!(on_confirm_preview, |ui| {
        let token = with(|s| s.token.clone());
        let result = (|| -> Reply<usize> {
            let mut state = vault::session();
            let key = &state.active.as_ref().ok_or("Locked")?.key;
            let count = state.import.as_ref().ok_or("Preview expired")?.save(
                &mut repo().db()?,
                key,
                &token,
            )?;
            state.import = None;
            Ok(count)
        })();
        match result {
            Ok(count) => {
                let verb = if ui.get_restoring() {
                    "Restored"
                } else {
                    "Imported"
                };
                ui.set_preview(model(vec![]));
                go(&ui, "accounts");
                reload();
                notice(&ui, format!("{verb} {count}"));
                start_sync();
            }
            Err(e) => ui.set_error(e.into()),
        }
    });
    on!(on_import_source, |ui, source, input| {
        import_from(&ui, &source, Zeroizing::new(input.to_string()));
    });
    on!(on_scan_start, |ui| {
        scan(&ui);
    });
    on!(on_scan_stop, |ui| {
        camera::stop();
        ui.set_scan_frame(slint::Image::default());
        go(&ui, &ui.get_scan_return());
    });
    on!(on_import_manual, |ui,
                           issuer,
                           name,
                           secret,
                           kind,
                           algorithm,
                           digits,
                           number| {
        let secret = Zeroizing::new(secret.split_whitespace().collect::<String>());
        let kind = if kind == 0 { "totp" } else { "hotp" };
        let mut url =
            url::Url::parse(&format!("otpauth://{kind}/")).expect("constant URL is valid");
        url.set_path(name.trim());
        url.query_pairs_mut()
            .append_pair("secret", &secret)
            .append_pair("issuer", issuer.trim())
            .append_pair(
                "algorithm",
                ["SHA1", "SHA256", "SHA512"][algorithm.clamp(0, 2) as usize],
            )
            .append_pair("digits", if digits == 0 { "6" } else { "8" })
            .append_pair(
                if kind == "totp" { "period" } else { "counter" },
                number.trim(),
            );
        import_from(&ui, "text", Zeroizing::new(url.into()));
    });
    on!(on_pick, |ui, index, chosen| {
        let picks = ui.get_picks();
        if let Some(mut pick) = picks.row_data(index as usize) {
            pick.chosen = chosen;
            picks.set_row_data(index as usize, pick);
        }
    });
    on!(on_pick_all, |ui, chosen| {
        // A new model rebuilds the toggles; a clicked toggle no longer follows its row.
        let picks: Vec<Pick> = ui
            .get_picks()
            .iter()
            .map(|p| Pick { chosen, ..p })
            .collect();
        ui.set_picks(model(picks));
    });
    on!(on_qr_show, |ui, vault| {
        ui.set_error("".into());
        ui.set_notice("".into());
        let ids: Vec<String> = ui
            .get_picks()
            .iter()
            .filter(|p| p.chosen)
            .map(|p| p.id.into())
            .collect();
        if ids.is_empty() {
            ui.set_error("Choose at least one account.".into());
            return;
        }
        let vault = SecretString::from(vault.to_string());
        background(
            &ui,
            move || reauth(&vault),
            move |ui, result| match result {
                Ok(()) => {
                    with(|s| {
                        s.qr = ids;
                        s.qr_index = 0;
                    });
                    show_qr(ui);
                }
                Err(e) => ui.set_error(e.into()),
            },
        );
    });
    on!(on_qr_step, |ui, step| {
        with(|s| {
            s.qr_index = s
                .qr_index
                .saturating_add_signed(step as isize)
                .min(s.qr.len().saturating_sub(1))
        });
        show_qr(&ui);
    });
    on!(on_qr_close, |ui| {
        close_qr(&ui);
    });
    on!(on_export_backup, |ui, vault, password, confirm| {
        ui.set_notice("".into());
        if password != confirm {
            ui.set_error("Passwords do not match.".into());
            return;
        }
        let ids: Vec<String> = ui
            .get_picks()
            .iter()
            .filter(|p| p.chosen)
            .map(|p| p.id.into())
            .collect();
        if ids.is_empty() {
            ui.set_error("Choose at least one account.".into());
            return;
        }
        let password = SecretString::from(password.to_string());
        let ticket = match backup::Ticket::start(&password) {
            Ok(ticket) => ticket,
            Err(e) => return ui.set_error(e.into()),
        };
        let vault = SecretString::from(vault.to_string());
        let parent = system::Parent(system::hwnd(ui.window()));
        background(
            &ui,
            move || {
                reauth(&vault)?;
                let Some(path) = parent
                    .dialog()
                    .add_filter("Banua encrypted backup", &["banuaauth"])
                    .set_title("Save encrypted backup")
                    .set_file_name("Banua.banuaauth")
                    .save_file()
                else {
                    return Ok(None);
                };
                backup::export(ticket, &repo(), path, password, &ids).map(Some)
            },
            |ui, result| match result {
                Ok(Some(n)) => {
                    ui.set_notice(format!("Encrypted backup saved · {n} accounts").into())
                }
                Ok(None) => {}
                Err(e) => ui.set_error(e.into()),
            },
        );
    });
    on!(on_restore_backup, |ui, password| {
        ui.set_notice("".into());
        let password = SecretString::from(password.to_string());
        let ticket = match backup::Ticket::start(&password) {
            Ok(ticket) => ticket,
            Err(e) => return ui.set_error(e.into()),
        };
        let parent = system::Parent(system::hwnd(ui.window()));
        background(
            &ui,
            move || {
                let Some(path) = parent
                    .dialog()
                    .add_filter("Banua encrypted backup", &["banuaauth"])
                    .set_title("Open encrypted backup")
                    .pick_file()
                else {
                    return Ok(None);
                };
                backup::restore(ticket, &repo(), &path, password).map(Some)
            },
            |ui, result| match result {
                Ok(Some(preview)) => show_preview(ui, preview, true),
                Ok(None) => {}
                Err(e) => ui.set_error(e.into()),
            },
        );
    });
    on!(on_set_timeout, |ui, timeout| {
        let saved = (5..=120).contains(&timeout)
            && repo().db().is_ok_and(|db| {
                db.execute("UPDATE desktop SET timeout=? WHERE id=1", [timeout])
                    .is_ok()
            });
        if saved {
            ui.set_timeout(timeout);
            notice(&ui, "Saved");
        } else {
            ui.set_error("Could not save timeout".into());
        }
    });
    on!(on_set_startup, |ui, enabled| {
        match system::set_startup(enabled) {
            Ok(()) => notice(&ui, "Saved"),
            Err(e) => ui.set_error(e.into()),
        }
        ui.set_startup(system::startup_enabled());
    });
    on!(on_set_telemetry, |ui, enabled| {
        match telemetry::set_enabled(&repo(), enabled) {
            Ok(()) => notice(&ui, "Saved"),
            Err(e) => ui.set_error(<&str>::from(e).into()),
        }
        ui.set_telemetry(telemetry::enabled(&repo()));
    });
    on!(on_set_shortcut, |ui, shortcut| {
        let result = register(&shortcut).and_then(|()| {
            repo()
                .db()?
                .execute(
                    "UPDATE desktop SET shortcut=? WHERE id=1",
                    [shortcut.as_str()],
                )
                .map(|_| ())
                .map_err(|_| "Could not save shortcut")
        });
        match result {
            Ok(()) => {
                ui.set_error("".into());
                load_settings(&ui);
                notice(&ui, "Saved");
            }
            Err(e) => ui.set_error(e.into()),
        }
    });
    on!(on_cloud_connect, |ui, password, confirm| {
        if password != confirm {
            ui.set_error("Passwords do not match.".into());
            return;
        }
        let password = SecretString::from(password.to_string());
        background(
            &ui,
            move || sync::connect(&repo(), password),
            |ui, result| match result {
                Ok(_) => {
                    load_settings(ui);
                    reload();
                    notice(ui, "Google sync is on");
                }
                Err(e) => ui.set_error(e.into()),
            },
        );
    });
    on!(on_cloud_sync, |ui| {
        background(
            &ui,
            || sync::run(&repo()),
            |ui, result| match result {
                Ok(_) => {
                    reload();
                    notice(ui, "Synced");
                }
                Err(e) => ui.set_error(e.into()),
            },
        );
    });
    on!(on_cloud_disconnect, |ui| {
        match sync::disconnect(&repo()) {
            Ok(()) => load_settings(&ui),
            Err(e) => ui.set_error(e.into()),
        }
    });
    on!(on_set_pin, |ui, pin, confirm| {
        if pin != confirm || !repository::valid_pin(&pin) {
            ui.set_error("Enter the same 6 to 12 digits twice.".into());
            return;
        }
        let result = with_key("main", |key| Ok(repo().set_pin(key, &pin)?));
        match result {
            Ok(()) => {
                load_settings(&ui);
                ui.set_error("".into());
                notice(&ui, "PIN set");
            }
            Err(e) => ui.set_error(e.into()),
        }
    });
    on!(on_check_update, |ui| {
        background(&ui, update::check, |ui, result| match result {
            Ok(found) => offer_update(ui, found, true),
            Err(e) => ui.set_error(e.into()),
        });
    });
    on!(on_install_update, |ui| {
        let Some(release) = with(|s| s.update.clone()) else {
            return;
        };
        background(
            &ui,
            move || update::install(&release),
            |ui, result| match result {
                Ok(()) => {
                    let _ = slint::quit_event_loop();
                }
                Err(e) => ui.set_error(e.into()),
            },
        );
    });
    on!(on_drag, |ui| {
        let Some(hwnd) = system::hwnd(ui.window()) else {
            return;
        };
        // Windows keeps the button release while it moves the window, so Slint would
        // keep the header pressed and send every later click to it. Release it here.
        let weak = ui.as_weak();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(ui) = weak.upgrade() {
                ui.window()
                    .dispatch_event(slint::platform::WindowEvent::PointerReleased {
                        position: slint::LogicalPosition::new(0.0, 0.0),
                        button: slint::platform::PointerEventButton::Left,
                    });
            }
        });
        system::drag(hwnd);
    });
    on!(on_minimize, |ui| {
        ui.window().set_minimized(true);
    });
    // Close (and Alt+F4) only minimize, which locks and hides to the tray; Exit is in the tray menu.
    on!(on_close_window, |ui| {
        ui.window().set_minimized(true);
    });
    on!(on_set_theme, |ui, index| {
        ui.invoke_apply_theme(index);
    });
}

fn offer_update(ui: &MainWindow, found: Option<update::Release>, asked: bool) {
    match found {
        Some(release) => {
            ui.set_update_version(release.version.as_str().into());
            with(|s| s.update = Some(release));
        }
        None if asked => notice(ui, "You have the latest version"),
        None => {}
    }
}

fn tray() -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let size = system::icon_size(false) as u32;
    let menu = Menu::new();
    menu.append_items(&[
        &MenuItem::with_id("open", "Open Banua Authenticator", true, None),
        &MenuItem::with_id("quick", "Quick Authenticator", true, None),
        &MenuItem::with_id("quit", "Exit", true, None),
    ])?;
    // Handlers run on the UI thread's message loop; defer the work to Slint.
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(|event: MenuEvent| {
        let _ = slint::invoke_from_event_loop(move || match event.id.as_ref() {
            "open" => show_main(),
            "quick" => open_quick(),
            "quit" => {
                let _ = slint::quit_event_loop();
            }
            _ => {}
        });
    })));
    TrayIconEvent::set_event_handler(Some(|event| {
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = slint::invoke_from_event_loop(show_main);
        }
    }));
    Ok(TrayIconBuilder::new()
        .with_icon(tray_icon::Icon::from_resource(1, Some((size, size)))?)
        .with_tooltip("Banua Authenticator")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?)
}

fn data_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    // Test builds can point somewhere else; release builds cannot be redirected.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("BANUA_DATA_DIR") {
        return Ok(dir.into());
    }
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local).join("app.banua.authenticator"))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let dir = data_dir()?;
    let name = format!(
        "Local\\BanuaNative-{:x}",
        <sha2::Sha256 as sha2::Digest>::digest(dir.to_string_lossy().as_bytes())
    );
    if !system::single_instance(&name, || {
        let _ = slint::invoke_from_event_loop(show_main);
    }) {
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("banua.sqlite3");
    database::initialize(&path)?;
    let _ = DATA.set(path);

    let ui = MainWindow::new()?;
    with(|s| s.main = Some(ui.as_weak()));
    wire(&ui);
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_mode(repo().mode()?.into());
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_minimized(true);
        }
        slint::CloseRequestResponse::KeepWindowShown
    });
    system::watch_session();
    vault::start_timer();

    with(|s| s.hotkeys = GlobalHotKeyManager::new().ok());
    GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            let _ = slint::invoke_from_event_loop(open_quick);
        }
    }));
    let _ = register(&settings_row().0);
    load_settings(&ui);
    let icon = tray()?;
    with(|s| s.tray = Some(icon));

    telemetry::start(&repo());

    // One quiet check per start; failures only show when checking by hand.
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        if let Ok(found) = update::check() {
            let _ = weak.upgrade_in_event_loop(move |ui| offer_update(&ui, found, false));
        }
    });

    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(250), tick);
    if !std::env::args_os().any(|arg| arg == "--startup") {
        ui.show()?;
    }
    slint::run_event_loop_until_quit()?;

    vault::lock();
    clipboard::clear_retry(None);
    // Drop windows, tray and hotkeys while the UI thread is still alive.
    drop(with(std::mem::take));
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        platform::fatal(&format!(
            "Banua Authenticator could not start.\n\n{error}\n\nData folder: %LOCALAPPDATA%\\app.banua.authenticator"
        ));
    }
}
