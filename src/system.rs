//! Windows integration that Tauri used to provide: single instance, startup entry,
//! session notifications, window handles and file dialogs.
use crate::accounts::Reply;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    Win32WindowHandle, WindowHandle,
};
use std::{num::NonZeroIsize, path::Path, ptr::null};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, POINT},
    Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND},
    System::LibraryLoader::GetModuleHandleW,
    System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE},
    UI::{
        HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{GetLastInputInfo, ReleaseCapture, LASTINPUTINFO},
        WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW,
            GetWindowLongPtrW, LoadImageW, PostMessageW, SendMessageW, SetForegroundWindow,
            SetWindowDisplayAffinity, SetWindowLongPtrW, GWL_STYLE, HTCAPTION, ICON_BIG,
            ICON_SMALL, IMAGE_ICON, LR_SHARED, MSG, SM_CXICON, SM_CXSMICON, WDA_EXCLUDEFROMCAPTURE,
            WDA_NONE, WM_NCLBUTTONDOWN, WM_SETICON, WS_MAXIMIZEBOX,
        },
    },
};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_SET_VALUE},
    RegKey,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Banua Authenticator";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Returns false after asking an already running instance to show itself.
pub fn single_instance(name: &str, restore: impl Fn() + Send + 'static) -> bool {
    let name = wide(name);
    // The handle is kept for the lifetime of the process on purpose.
    let event = unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { SetEvent(event) };
        return false;
    }
    let event = event as isize;
    std::thread::spawn(move || {
        while unsafe { WaitForSingleObject(event as _, INFINITE) } == 0 {
            restore();
        }
    });
    true
}

/// Lock on Windows session changes and suspend, using a hidden top-level window so
/// this works even while no application window has been shown.
pub fn watch_session() {
    std::thread::spawn(|| unsafe {
        let class = wide("STATIC");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            null(),
        );
        if hwnd.is_null() || crate::platform::subscribe(hwnd).is_err() {
            crate::platform::fatal("Cannot watch for Windows lock and sleep.");
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    });
}

pub fn hwnd(window: &slint::Window) -> Option<isize> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}
/// Edge length in pixels of a small (title bar, tray) or big (taskbar) icon.
pub fn icon_size(big: bool) -> i32 {
    let metric = if big { SM_CXICON } else { SM_CXSMICON };
    unsafe { GetSystemMetricsForDpi(metric, GetDpiForSystem()) }
}
/// Give a window the exe's icon, using the sizes drawn for it instead of a scaled one.
pub fn set_icon(hwnd: isize) {
    for (kind, big) in [(ICON_SMALL, false), (ICON_BIG, true)] {
        let size = icon_size(big);
        // SAFETY: 1 is the icon's resource ID; a shared icon is owned by Windows.
        unsafe {
            let icon = LoadImageW(
                GetModuleHandleW(null()),
                1 as _,
                IMAGE_ICON,
                size,
                size,
                LR_SHARED,
            );
            if !icon.is_null() {
                SendMessageW(hwnd as HWND, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}
/// The main window has no frame: no maximize (which also blocks Win+Up and a
/// double-click on the header) and the rounded corners of a normal window.
pub fn frameless(hwnd: isize) {
    let hwnd = hwnd as HWND;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_MAXIMIZEBOX as isize));
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const round).cast(),
            size_of_val(&round) as u32,
        );
    }
}
/// Keep the window out of screenshots, recordings and screen sharing (it shows black there).
pub fn hide_from_capture(hwnd: isize, hide: bool) {
    let affinity = if hide {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    unsafe { SetWindowDisplayAffinity(hwnd as HWND, affinity) };
}
/// Move the window by its header, as Windows does for a title bar.
pub fn drag(hwnd: isize) {
    let mut at = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut at);
        ReleaseCapture();
        let point = (at.x as u16 as isize) | ((at.y as u16 as isize) << 16);
        PostMessageW(hwnd as HWND, WM_NCLBUTTONDOWN, HTCAPTION as usize, point);
    }
}
pub fn is_foreground(hwnd: isize) -> bool {
    unsafe { GetForegroundWindow() as isize == hwnd }
}
pub fn activate(hwnd: isize) {
    unsafe { SetForegroundWindow(hwnd as HWND) };
}
pub fn last_input() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe { GetLastInputInfo(&mut info) };
    info.dwTime
}

/// A window handle that can cross threads, used to parent native file dialogs.
#[derive(Clone, Copy)]
pub struct Parent(pub Option<isize>);
impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let hwnd = self
            .0
            .and_then(NonZeroIsize::new)
            .ok_or(HandleError::Unavailable)?;
        // The main window outlives every dialog it parents.
        Ok(unsafe {
            WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd)))
        })
    }
}
impl HasDisplayHandle for Parent {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}
impl Parent {
    pub fn dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        if self.0.is_some() {
            dialog.set_parent(self)
        } else {
            dialog
        }
    }
}

pub fn valid_shortcut(s: &str) -> bool {
    let Some((mods, key)) = s.rsplit_once('+') else {
        return false;
    };
    matches!(mods, "Ctrl+Shift" | "Ctrl+Alt" | "Alt+Shift")
        && key.len() == 1
        && key.as_bytes()[0].is_ascii_uppercase()
}

fn command(path: &Path) -> Reply<String> {
    let path = path.to_str().ok_or("Invalid application path")?;
    let value = format!("\"{path}\" --startup");
    if value.encode_utf16().count() >= 260 {
        return Err("Application path is too long for startup");
    }
    Ok(value)
}
fn current_command() -> Reply<String> {
    command(&std::env::current_exe().map_err(|_| "Missing executable")?)
}
pub fn startup_enabled() -> bool {
    let value: Option<String> = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .ok()
        .and_then(|run| run.get_value(VALUE).ok());
    value.is_some() && value == current_command().ok()
}
pub fn set_startup(enabled: bool) -> Reply<()> {
    let command = current_command()?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let error = "Windows could not update startup";
    if enabled {
        let (run, _) = root.create_subkey(RUN).map_err(|_| error)?;
        run.set_value(VALUE, &command).map_err(|_| error)?;
    } else if startup_enabled() {
        root.open_subkey_with_flags(RUN, KEY_SET_VALUE)
            .and_then(|run| run.delete_value(VALUE))
            .map_err(|_| error)?;
    }
    Ok(())
}

#[test]
fn shortcut_allowlist_and_startup_path() {
    assert!(valid_shortcut("Ctrl+Shift+O"));
    for s in [
        "Alt+F4",
        "Ctrl+A",
        "Ctrl+Shift+1",
        "Ctrl+Shift+OO",
        "Ctrl+Shift+O --startup",
    ] {
        assert!(!valid_shortcut(s))
    }
    assert!(valid_shortcut("Ctrl+Alt+K"));
    assert!("Ctrl+Alt+K"
        .parse::<global_hotkey::hotkey::HotKey>()
        .is_ok());
    assert_eq!(
        command(Path::new(r"C:\My Apps\banua.exe")).unwrap(),
        r#""C:\My Apps\banua.exe" --startup"#
    );
}
