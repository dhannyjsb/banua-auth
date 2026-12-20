use crate::accounts::Reply;
use arboard::{Clipboard, SetExtWindows};
use std::{sync::Mutex, time::Duration};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
};
use zeroize::Zeroizing;

static COPIED: Mutex<Option<(u32, Zeroizing<String>)>> = Mutex::new(None);

pub fn copy(code: Zeroizing<String>, timeout: u32) -> Reply<()> {
    let mut slot = COPIED.lock().map_err(|_| "Clipboard unavailable")?;
    let mut clip = Clipboard::new().map_err(|_| "Clipboard busy")?;
    clip.set()
        .exclude_from_monitoring()
        .text(code.as_str())
        .map_err(|_| "Clipboard busy")?;
    let sequence = unsafe { GetClipboardSequenceNumber() };
    *slot = Some((sequence, code));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(timeout.into()));
        clear_retry(Some(sequence));
    });
    Ok(())
}
/// Other programs can hold the clipboard briefly, so try for about a second.
pub fn clear_retry(timer: Option<u32>) {
    for _ in 0..10 {
        if clear(timer) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn matches(old: u32, current: u32, expected: &str, actual: &str) -> bool {
    old == current && expected == actual
}
pub fn clear(timer: Option<u32>) -> bool {
    let Ok(mut slot) = COPIED.lock() else {
        return false;
    };
    let Some((seq, code)) = slot.as_ref() else {
        return true;
    };
    if timer.is_some_and(|t| t != *seq) {
        return true;
    }
    // Check the sequence again while holding the native clipboard lock.
    unsafe {
        if GetClipboardSequenceNumber() != *seq {
            *slot = None;
            return true;
        }
        let Ok(text) = Clipboard::new().and_then(|mut c| c.get_text()) else {
            return false;
        };
        let text = Zeroizing::new(text);
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let done =
            !matches(*seq, GetClipboardSequenceNumber(), code, &text) || EmptyClipboard() != 0;
        CloseClipboard();
        if done {
            *slot = None
        }
        done
    }
}
#[test]
fn cleanup_only_own_copy() {
    assert!(matches(5, 5, "123456", "123456"));
    assert!(!matches(5, 6, "123456", "123456"));
    assert!(!matches(5, 5, "123456", "other"));
}
