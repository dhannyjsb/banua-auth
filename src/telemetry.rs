//! Opt-in usage and crash reports to a self-hosted Banua Telemetry server.
//! Sends a random install id, the app version, the OS and panic locations. Never account data.

use crate::{repository::Repository, vault::Failure};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::sync::{Mutex, Once};

// From telemetry.json at build time; builds without it have no telemetry at all.
const URL: Option<&str> = option_env!("BANUA_TELEMETRY_URL");
const KEY: Option<&str> = option_env!("BANUA_TELEMETRY_KEY");
static INSTALL: Mutex<Option<String>> = Mutex::new(None);
static HOOK: Once = Once::new();

pub(crate) fn configured() -> bool {
    URL.is_some() && KEY.is_some()
}

pub(crate) fn enabled(repo: &Repository) -> bool {
    install_id(repo).is_some()
}

fn install_id(repo: &Repository) -> Option<String> {
    repo.db()
        .ok()?
        .query_row("SELECT install FROM telemetry WHERE id=1", [], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

/// Turning it off deletes the install id, so turning it back on looks like a new install.
pub(crate) fn set_enabled(repo: &Repository, on: bool) -> Result<(), Failure> {
    let db = repo.db()?;
    if on {
        let id: String = crate::crypto::random::<16>()?
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        db.execute("INSERT OR IGNORE INTO telemetry VALUES(1, ?1)", [id])?;
    } else {
        db.execute("DELETE FROM telemetry", [])?;
    }
    start(repo);
    Ok(())
}

/// Call once at startup and after each change of the setting.
pub(crate) fn start(repo: &Repository) {
    let id = if configured() { install_id(repo) } else { None };
    let on = id.is_some();
    *INSTALL.lock().unwrap_or_else(|e| e.into_inner()) = id;
    if !on {
        return;
    }
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let location = info
                .location()
                .map(|l| format!("{}:{}", l.file(), l.line()));
            // Location only: panic messages can quote runtime values. Wait at most
            // 5 s so an unreachable server can't hang the crashing app.
            let (done, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                send("crash", json!({ "location": location }));
                let _ = done.send(());
            });
            let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
            previous(info);
        }));
    });
    std::thread::spawn(|| send("start", json!({})));
}

fn send(name: &str, props: Value) {
    let (Some(url), Some(key)) = (URL, KEY) else {
        return;
    };
    let Some(install) = INSTALL.try_lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    let body = json!({
        "name": name,
        "install": install,
        "version": env!("CARGO_PKG_VERSION"),
        "os": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        "props": props,
    });
    let _ = crate::cloud::agent()
        .post(format!("{}/v1/events", url.trim_end_matches('/')))
        .header("x-telemetry-key", key)
        .header("content-type", "application/json")
        .send(body.to_string());
}
