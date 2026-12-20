use crate::engine::{Algorithm, Digits, Totp};
use data_encoding::BASE32_NOPAD;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(serde::Serialize)]
pub struct Example {
    algorithm: &'static str,
    code: String,
    remaining: u32,
    period: u32,
}

#[tauri::command]
pub fn examples(
    window: tauri::Window,
    digits: u8,
    period: u32,
) -> Result<Vec<Example>, &'static str> {
    if window.label() != "main" {
        return Err("Unavailable");
    }
    let session = vault::session();
    let unlocked = session.active.as_ref().ok_or("Locked")?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Check Windows time")?
        .as_secs();
    generate(unlocked, now, digits, period)
}

fn generate(
    unlocked: &vault::Unlocked,
    now: u64,
    digits: u8,
    period: u32,
) -> Result<Vec<Example>, &'static str> {
    let digits = match digits {
        6 => Digits::Six,
        8 => Digits::Eight,
        _ => return Err("Invalid digits"),
    };
    if !(1..=3600).contains(&period) {
        return Err("Invalid period");
    }

    [
        ("SHA-1", Algorithm::Sha1, 20),
        ("SHA-256", Algorithm::Sha256, 32),
        ("SHA-512", Algorithm::Sha512, 64),
    ]
    .into_iter()
    .zip(&unlocked.records)
    .zip(vault::SAMPLES)
    .map(|(((algorithm, algo, _), record), (id, _))| {
        let secret = crate::crypto::open(&unlocked.key, id, record).map_err(|_| "Unavailable")?;
        let encoded = zeroize::Zeroizing::new(BASE32_NOPAD.encode(&secret));
        let token = Totp::new(&encoded, algo, digits, Some(period))
            .map_err(|_| "Invalid example")?
            .at(now);
        Ok(Example {
            algorithm,
            code: token.code,
            remaining: token.remaining,
            period: token.period,
        })
    })
    .collect()
}

use crate::{repository::Repository, vault};
use tauri::{Manager, State};
#[tauri::command]
pub fn status(window: tauri::Window) -> (bool, u64) {
    let state = vault::session();
    (state.for_window(window.label()).is_some(), state.generation)
}
#[tauri::command]
pub fn mode(repo: State<'_, Repository>) -> Result<&'static str, &'static str> {
    repo.mode().map_err(|_| "Vault unavailable")
}
#[tauri::command]
pub fn lock() {
    vault::lock()
}
#[tauri::command]
pub fn activity() {
    vault::session().touch()
}

#[tauri::command]
pub async fn unlock(
    window: tauri::Window,
    generation: u64,
    setup: bool,
    password: Option<String>,
) -> Result<(), &'static str> {
    let password = password.map(secrecy::SecretString::from);
    let quick = window.label() == "quick";
    if (window.label() != "main" && !quick)
        || (quick && setup)
        || !window.is_visible().unwrap_or(false)
        || window.is_minimized().unwrap_or(true)
    {
        return Err("Unavailable");
    }
    let ticket = {
        let mut state = vault::session();
        if state.generation != generation {
            return Err("Locked");
        }
        let ticket = state.begin().map_err(|_| "Busy")?;
        state.quick_pending = quick;
        ticket
    };
    let app = window.app_handle().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        app.state::<Repository>().access(setup, password.as_ref())
    })
    .await
    .unwrap_or(Err(vault::Failure));
    vault::session()
        .finish(ticket, result)
        .map_err(|_| "Unable to unlock")
}
#[test]
fn example_boundary() {
    let key = crate::crypto::Key::new(Box::new([1; 32]));
    let records = vault::SAMPLES
        .iter()
        .map(|(id, len)| {
            crate::crypto::seal(&key, id, &"1234567890".repeat(7).as_bytes()[..*len]).unwrap()
        })
        .collect();
    let u = vault::Unlocked { key, records };
    assert!(generate(&u, 59, 7, 30).is_err());
    assert!(generate(&u, 59, 6, 0).is_err());
    let examples = generate(&u, 59, 6, 30).unwrap();
    assert_eq!(examples[0].code, "287082");
    assert_eq!(examples[2].remaining, 1);
    assert_eq!(generate(&u, 60, 6, 30).unwrap()[0].code, "359152");
}
