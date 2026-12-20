use crate::vault::Failure;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{LocalFree, HWND},
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
    System::RemoteDesktop::{
        WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
    },
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            MessageBoxW, MB_ICONERROR, MB_OK, PBT_APMSUSPEND, WM_NCDESTROY, WM_POWERBROADCAST,
            WM_WTSSESSION_CHANGE,
        },
    },
};
use zeroize::{Zeroize, Zeroizing};

pub fn dpapi(input: &[u8], entropy: &[u8], protect: bool) -> Result<Zeroizing<Vec<u8>>, Failure> {
    fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB, Failure> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: bytes.len().try_into().map_err(|_| Failure)?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }
    let data = blob(input)?;
    let extra = blob(entropy)?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI treats both input buffers as read-only. Never use LOCAL_MACHINE.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &data,
                null(),
                &extra,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                &extra,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(Failure);
        }
        // Windows owns the allocation until success, then the caller must use LocalFree.
        let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

pub fn fatal(message: &str) -> ! {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(message), wide("Banua Authenticator"));
    // Both buffers are nul-terminated and outlive the call.
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
    std::process::exit(1)
}

unsafe extern "system" fn session_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    if msg == WM_WTSSESSION_CHANGE || (msg == WM_POWERBROADCAST && w == PBT_APMSUSPEND as usize) {
        crate::vault::lock();
    }
    if msg == WM_NCDESTROY {
        WTSUnRegisterSessionNotification(hwnd);
        RemoveWindowSubclass(hwnd, Some(session_proc), id);
    }
    DefSubclassProc(hwnd, msg, w, l)
}

// Called on the window's owning thread during Tauri setup.
pub fn subscribe(hwnd: HWND) -> std::io::Result<()> {
    unsafe {
        if SetWindowSubclass(hwnd, Some(session_proc), 1, 0) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
            let error = std::io::Error::last_os_error();
            RemoveWindowSubclass(hwnd, Some(session_proc), 1);
            return Err(error);
        }
    }
    Ok(())
}
