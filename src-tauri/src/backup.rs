use crate::{
    accounts::{self, Account, Reply},
    crypto,
    import::{Batch, Preview},
    repository::Repository,
    vault::{self, Session},
};
use aes_gcm::{aead::AeadInPlace, Aes256Gcm, KeyInit, Nonce};
use prost::Message;
use secrecy::{ExposeSecret, SecretString};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::{Mutex, MutexGuard},
};
use tauri::{Manager, Window};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;

const MAGIC: &[u8; 8] = b"BANUAAUT";
const VERSION: u16 = 1;
const HEADER: usize = 8 + 2 + 16 + 12;
const MAX_FILE: usize = 4 * 1024 * 1024;
const INVALID: &str = "Invalid or incomplete backup";
const AUTH: &str = "Wrong backup password or damaged file";
const EXPIRED: &str = "Session expired. Unlock and try again.";
const WRITE: &str = "Unable to save backup. Check disk space and permissions.";
static OPERATION: Mutex<()> = Mutex::new(());

// V1 authenticates the entire fixed header. No KDF costs come from the file.
fn encode(rows: &[(String, Account)], password: &SecretString) -> Reply<Vec<u8>> {
    if rows.is_empty() {
        return Err("Add an account before creating a backup");
    }
    if rows.len() > 1000 {
        return Err(INVALID);
    }
    let salt = crypto::random::<16>()?;
    let nonce = crypto::random::<12>()?;
    let key = crypto::derive_password_key(password, &salt)?;
    let mut bytes = Vec::with_capacity(HEADER);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&VERSION.to_be_bytes());
    bytes.extend_from_slice(&salt);
    bytes.extend_from_slice(&nonce);
    let capacity = 2 + 16 + rows.iter().map(|(_, a)| a.encoded_len() + 2).sum::<usize>();
    if capacity + HEADER > MAX_FILE {
        return Err(INVALID);
    }
    let mut body = Zeroizing::new(Vec::with_capacity(capacity));
    body.extend_from_slice(&(rows.len() as u16).to_be_bytes());
    for (_, a) in rows {
        a.validate()?;
        let len = u16::try_from(a.encoded_len()).map_err(|_| INVALID)?;
        body.extend_from_slice(&len.to_be_bytes());
        a.encode(&mut *body).map_err(|_| INVALID)?;
    }
    Aes256Gcm::new((&*key).into())
        .encrypt_in_place(Nonce::from_slice(&nonce), &bytes, &mut *body)
        .map_err(|_| WRITE)?;
    bytes.extend_from_slice(&body);
    Ok(bytes)
}

fn take_number(data: &mut &[u8]) -> Reply<usize> {
    let (head, rest) = data.split_at_checked(2).ok_or(INVALID)?;
    *data = rest;
    Ok(u16::from_be_bytes([head[0], head[1]]) as usize)
}

fn parse_rows(mut data: &[u8]) -> Reply<Vec<Account>> {
    let n = take_number(&mut data)?;
    if !(1..=1000).contains(&n) {
        return Err(INVALID);
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let len = take_number(&mut data)?;
        if !(1..=4096).contains(&len) {
            return Err(INVALID);
        }
        let (row, rest) = data.split_at_checked(len).ok_or(INVALID)?;
        let account = Account::decode(row).map_err(|_| INVALID)?;
        account.validate().map_err(|_| INVALID)?;
        out.push(account);
        data = rest;
    }
    if !data.is_empty() {
        return Err(INVALID);
    }
    Ok(out)
}

fn decode(mut file: Vec<u8>, password: &SecretString) -> Reply<Vec<Account>> {
    if !(HEADER + 18..=MAX_FILE).contains(&file.len()) || !file.starts_with(MAGIC) {
        return Err(INVALID);
    }
    if file[8..10] != VERSION.to_be_bytes() {
        return Err("Unsupported backup version");
    }
    let mut body = Zeroizing::new(file.split_off(HEADER));
    let key = crypto::derive_password_key(password, &file[10..26])?;
    Aes256Gcm::new((&*key).into())
        .decrypt_in_place(Nonce::from_slice(&file[26..HEADER]), &file, &mut *body)
        .map_err(|_| AUTH)?;
    parse_rows(&body)
}

fn valid_path(path: &Path) -> Reply<()> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("banuaauth"))
        || path.to_string_lossy().starts_with(r"\\")
        || path
            .file_name()
            .is_none_or(|s| s.to_string_lossy().contains(':'))
    {
        return Err("Choose a local .banuaauth file");
    }
    Ok(())
}
fn read(path: &Path) -> Reply<Vec<u8>> {
    valid_path(path)?;
    let file = File::open(path).map_err(|_| "Cannot open backup")?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > MAX_FILE {
        return Err(INVALID);
    }
    Ok(bytes)
}
fn prepare(path: &Path, bytes: &[u8]) -> Reply<NamedTempFile> {
    valid_path(path)?;
    let mut temp = NamedTempFile::new_in(path.parent().ok_or(WRITE)?).map_err(|_| WRITE)?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| WRITE)?;
    Ok(temp)
}
fn publish(temp: NamedTempFile, path: &Path) -> Reply<()> {
    temp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "File already exists. Choose a new name."
        } else {
            WRITE
        }
    })?;
    Ok(())
}

#[derive(Clone, Copy)]
struct Ticket(u64, u64);
impl Ticket {
    fn start(window: &Window, password: &SecretString) -> Reply<Self> {
        if window.label() != "main" {
            return Err("Use the main window");
        }
        let state = vault::session();
        if state.active.is_none() {
            return Err(EXPIRED);
        }
        if state.import.is_some() {
            return Err("Finish or cancel the current import first");
        }
        if password.expose_secret().len() > 1024 || password.expose_secret().chars().count() < 12 {
            return Err("Use 12 or more characters, up to 1024 bytes.");
        }
        Ok(Self(state.generation, state.import_generation))
    }
    fn check(self) -> Reply<MutexGuard<'static, Session>> {
        let state = vault::session();
        if state.active.is_none()
            || state.import.is_some()
            || self.0 != state.generation
            || self.1 != state.import_generation
        {
            return Err(EXPIRED);
        }
        Ok(state)
    }
}

fn dialog(window: &Window) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .set_parent(window)
        .add_filter("Banua encrypted backup", &["banuaauth"])
}

#[tauri::command]
pub async fn export_backup(window: Window, password: String) -> Reply<Option<usize>> {
    let password = SecretString::from(password);
    let ticket = Ticket::start(&window, &password)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = OPERATION.try_lock().map_err(|_| "Backup in progress")?;
        let Some(mut path) = dialog(&window)
            .set_title("Save encrypted backup")
            .set_file_name("Banua.banuaauth")
            .save_file()
        else {
            return Ok(None);
        };
        if path.extension().is_none() {
            path.set_extension("banuaauth");
        }
        valid_path(&path)?;
        let rows = {
            let state = ticket.check()?;
            let key = &state.active.as_ref().ok_or(EXPIRED)?.key;
            accounts::all(&window.state::<Repository>().db()?, key)?
        };
        let count = rows.len();
        let encrypted = encode(&rows, &password)?;
        drop(rows);
        drop(password);
        let temp = prepare(&path, &encrypted)?;
        let _session = ticket.check()?;
        publish(temp, &path)?;
        Ok(Some(count))
    })
    .await
    .map_err(|_| WRITE)?
}

#[tauri::command]
pub async fn restore_backup(window: Window, password: String) -> Reply<Option<Preview>> {
    let password = SecretString::from(password);
    let ticket = Ticket::start(&window, &password)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = OPERATION.try_lock().map_err(|_| "Backup in progress")?;
        let Some(path) = dialog(&window)
            .set_title("Open encrypted backup")
            .pick_file()
        else {
            return Ok(None);
        };
        drop(ticket.check()?);
        let accounts = decode(read(&path)?, &password)?;
        drop(password);
        let mut state = ticket.check()?;
        let key = &state.active.as_ref().ok_or(EXPIRED)?.key;
        let existing = accounts::all(&window.state::<Repository>().db()?, key)?;
        let (batch, preview) = Batch::backup(accounts, &existing)?;
        state.import = Some(batch);
        Ok(Some(preview))
    })
    .await
    .map_err(|_| INVALID)?
}

#[cfg(test)]
mod tests;
