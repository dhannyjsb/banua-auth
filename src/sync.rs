//! Keeps this vault and the copy in Google Drive the same, with a three-way merge
//! against what both sides held after the last successful sync.

use crate::{
    accounts::{self, Account, Reply},
    backup, cloud,
    crypto::{self, Key, Record},
    repository::Repository,
    vault::{self, Session},
};
use prost::Message;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use secrecy::SecretString;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, MutexGuard},
};
use zeroize::Zeroizing;

const LABEL: &str = "cloud";

type Hash = [u8; 32];

/// An account as last synced: who it is and what it looked like.
#[derive(Message)]
struct Seen {
    #[prost(bytes = "vec", tag = "1")]
    who: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    what: Vec<u8>,
}

/// Everything sync remembers. Stored encrypted under the vault key.
#[derive(Message)]
#[prost(skip_debug)]
struct Link {
    #[prost(string, tag = "1")]
    token: String,
    #[prost(string, tag = "2")]
    password: String,
    #[prost(message, repeated, tag = "3")]
    seen: Vec<Seen>,
}
impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Link(redacted)")
    }
}

fn who(a: &Account) -> Hash {
    Sha256::digest(&a.secret).into()
}
fn what(a: &Account) -> Hash {
    Sha256::digest(Zeroizing::new(a.encode_to_vec())).into()
}
fn copy(a: &Account) -> Reply<Account> {
    Account::decode(&Zeroizing::new(a.encode_to_vec())[..]).map_err(|_| "Sync failed")
}

/// Accounts are matched by secret. A side that did not change since `seen` gives way
/// to the other, including deletion. When both changed, the edit beats the deletion
/// and this PC beats the cloud. HOTP counters only move forward.
fn merge(seen: &HashMap<Hash, Hash>, local: &[Account], remote: &[Account]) -> Reply<Vec<Account>> {
    let theirs: HashMap<Hash, &Account> = remote.iter().map(|a| (who(a), a)).collect();
    let mut done = HashSet::new();
    let mut out = Vec::new();
    for mine in local {
        let id = who(mine);
        done.insert(id);
        let unchanged = seen.get(&id) == Some(&what(mine));
        match theirs.get(&id) {
            Some(other) => {
                let mut pick = copy(if unchanged { other } else { mine })?;
                pick.counter = mine.counter.max(other.counter);
                out.push(pick);
            }
            None if !unchanged => out.push(copy(mine)?),
            None => {} // deleted elsewhere
        }
    }
    for other in remote {
        let id = who(other);
        // Skip what this PC deleted, unless the other side edited it since.
        if done.insert(id) && seen.get(&id) != Some(&what(other)) {
            out.push(copy(other)?);
        }
    }
    Ok(out)
}

/// Make the table match `next`, keeping the IDs and order of accounts that stay.
fn apply(db: &mut Connection, key: &Key, next: &[Account]) -> Reply<bool> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(vault::Failure::from)?;
    let mut wanted: HashMap<Hash, &Account> = next.iter().map(|a| (who(a), a)).collect();
    let mut changed = false;
    for (id, old) in accounts::all(&tx, key)? {
        match wanted.remove(&who(&old)) {
            Some(new) if what(new) == what(&old) => {}
            Some(new) => {
                accounts::replace(&tx, key, &id, new)?;
                changed = true;
            }
            None => {
                tx.execute("DELETE FROM entries WHERE id=?", [id])
                    .map_err(vault::Failure::from)?;
                changed = true;
            }
        }
    }
    for account in next {
        if wanted.remove(&who(account)).is_some() {
            accounts::insert(&tx, key, account)?;
            changed = true;
        }
    }
    tx.commit().map_err(vault::Failure::from)?;
    Ok(changed)
}

fn unlocked(generation: Option<u64>) -> Reply<MutexGuard<'static, Session>> {
    let state = vault::session();
    if state.active.is_none() || generation.is_some_and(|g| g != state.generation) {
        return Err("Session expired. Unlock and try again.");
    }
    Ok(state)
}

fn load(db: &Connection, key: &Key) -> Reply<Option<Link>> {
    let row = db
        .query_row("SELECT nonce,ciphertext FROM cloud WHERE id=1", [], |r| {
            Ok(Record {
                nonce: r.get(0)?,
                ciphertext: r.get(1)?,
            })
        })
        .optional()
        .map_err(vault::Failure::from)?;
    let Some(record) = row else {
        return Ok(None);
    };
    let bytes = crypto::open(key, LABEL, &record)?;
    Ok(Some(
        Link::decode(&bytes[..]).map_err(|_| "Sync settings are damaged")?,
    ))
}

fn store(db: &Connection, key: &Key, link: &Link) -> Reply<()> {
    let record = crypto::seal(key, LABEL, &Zeroizing::new(link.encode_to_vec()))?;
    db.execute(
        "INSERT OR REPLACE INTO cloud(id,nonce,ciphertext) VALUES(1,?,?)",
        params![record.nonce, record.ciphertext],
    )
    .map_err(vault::Failure::from)?;
    Ok(())
}

pub fn connected(repo: &Repository) -> bool {
    repo.db().is_ok_and(|db| {
        db.query_row("SELECT 1 FROM cloud WHERE id=1", [], |_| Ok(()))
            .is_ok()
    })
}

pub fn disconnect(repo: &Repository) -> Reply<()> {
    let _session = unlocked(None)?;
    repo.db()?
        .execute("DELETE FROM cloud", [])
        .map_err(vault::Failure::from)?;
    Ok(())
}

/// Sign in, then remember the link only if the first sync works with this password.
pub fn connect(repo: &Repository, password: SecretString) -> Reply<bool> {
    use secrecy::ExposeSecret;
    let value = password.expose_secret();
    if value.len() > 1024 || value.chars().count() < 12 {
        return Err("Use 12 or more characters, up to 1024 bytes.");
    }
    let generation = unlocked(None)?.generation;
    let link = Link {
        token: cloud::sign_in()?.to_string(),
        password: value.to_string(),
        seen: vec![],
    };
    exchange(repo, link, generation)
}

/// One sync, if this vault is linked. Returns whether local accounts changed.
pub fn run(repo: &Repository) -> Reply<bool> {
    let (link, generation) = {
        let state = unlocked(None)?;
        let key = &state.active.as_ref().ok_or("Locked")?.key;
        let Some(link) = load(&repo.db()?, key)? else {
            return Ok(false);
        };
        (link, state.generation)
    };
    exchange(repo, link, generation)
}

// Two PCs syncing within the same few seconds can overwrite each other's upload;
// Drive has no compare-and-swap. ponytail: accept it, keep one file per revision if it bites.
fn exchange(repo: &Repository, mut link: Link, generation: u64) -> Reply<bool> {
    static RUNNING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let drive = cloud::Drive::open(&link.token)?;
    let password = SecretString::from(link.password.clone());
    let found = drive.download()?;
    let (file, remote) = match found {
        Some((id, bytes)) => (Some(id), Some(backup::decode_any(bytes, &password)?)),
        None => (None, None),
    };
    // Without a cloud copy there is nothing to have been deleted from.
    let seen: HashMap<Hash, Hash> = match &remote {
        Some(_) => link
            .seen
            .iter()
            .filter_map(|s| {
                Some((
                    s.who.as_slice().try_into().ok()?,
                    s.what.as_slice().try_into().ok()?,
                ))
            })
            .collect(),
        None => HashMap::new(),
    };
    let remote = remote.unwrap_or_default();
    let (merged, changed) = {
        let state = unlocked(Some(generation))?;
        let key = &state.active.as_ref().ok_or("Locked")?.key;
        let mut db = repo.db()?;
        let local: Vec<Account> = accounts::all(&db, key)?
            .into_iter()
            .map(|(_, a)| a)
            .collect();
        let merged = merge(&seen, &local, &remote)?;
        if merged.len() > 1000 {
            return Err("Too many accounts to sync");
        }
        let changed = apply(&mut db, key, &merged)?;
        (merged, changed)
    };
    let same = |a: &[Account], b: &[Account]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| what(a) == what(b))
    };
    link.seen = merged
        .iter()
        .map(|a| Seen {
            who: who(a).to_vec(),
            what: what(a).to_vec(),
        })
        .collect();
    if file.is_none() || !same(&merged, &remote) {
        let rows: Vec<(String, Account)> = merged.into_iter().map(|a| (String::new(), a)).collect();
        drive.upload(file.as_deref(), &backup::encode_any(&rows, &password)?)?;
    }
    // Saved only after the upload, so a failed one is retried instead of read as a deletion.
    let state = unlocked(Some(generation))?;
    let key = &state.active.as_ref().ok_or("Locked")?.key;
    store(&repo.db()?, key, &link)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(n: u8, name: &str, counter: i64) -> Account {
        Account {
            secret: vec![n; 20],
            name: name.into(),
            algorithm: 1,
            digits: 1,
            kind: if counter > 0 { 1 } else { 2 },
            period: 30,
            issuer: String::new(),
            category: String::new(),
            icon: String::new(),
            favorite: false,
            counter,
        }
    }
    fn seen(rows: &[Account]) -> HashMap<Hash, Hash> {
        rows.iter().map(|a| (who(a), what(a))).collect()
    }
    fn names(rows: &[Account]) -> Vec<(&str, i64)> {
        rows.iter().map(|a| (a.name.as_str(), a.counter)).collect()
    }

    #[test]
    fn additions_edits_and_deletions_travel_both_ways() {
        let base = [account(1, "a", 0), account(2, "b", 0), account(3, "c", 0)];
        // Here: renamed a, deleted b, added d. There: deleted c, added e.
        let local = [account(1, "a2", 0), account(3, "c", 0), account(4, "d", 0)];
        let remote = [account(1, "a", 0), account(2, "b", 0), account(5, "e", 0)];
        let out = merge(&seen(&base), &local, &remote).unwrap();
        assert_eq!(names(&out), [("a2", 0), ("d", 0), ("e", 0)]);
    }

    #[test]
    fn edits_survive_deletion_and_counters_never_go_back() {
        let base = [account(1, "a", 0), account(2, "b", 0), account(3, "h", 5)];
        let local = [account(1, "kept", 0), account(3, "renamed", 5)];
        let remote = [account(2, "also kept", 0), account(3, "h", 9)];
        let out = merge(&seen(&base), &local, &remote).unwrap();
        assert_eq!(names(&out), [("kept", 0), ("renamed", 9), ("also kept", 0)]);
    }

    #[test]
    fn first_sync_is_a_union_and_apply_keeps_it() {
        let merged = merge(
            &HashMap::new(),
            &[account(1, "a", 0)],
            &[account(2, "b", 0), account(1, "cloud name", 0)],
        )
        .unwrap();
        assert_eq!(names(&merged), [("a", 0), ("b", 0)]);
        let mut db = Connection::open_in_memory().unwrap();
        crate::database::migrate(&mut db).unwrap();
        let key = Key::new(Box::new([7; 32]));
        assert!(apply(&mut db, &key, &merged).unwrap());
        assert!(!apply(&mut db, &key, &merged).unwrap());
        assert!(apply(&mut db, &key, &[account(2, "b2", 0)]).unwrap());
        let left: Vec<Account> = accounts::all(&db, &key)
            .unwrap()
            .into_iter()
            .map(|(_, a)| a)
            .collect();
        assert_eq!(names(&left), [("b2", 0)]);
        store(&db, &key, &Link::default()).unwrap();
        let password = SecretString::from("synthetic passphrase");
        let empty = backup::encode_any(&[], &password).unwrap();
        assert!(backup::decode_any(empty, &password).unwrap().is_empty());
        assert!(load(&db, &key).unwrap().is_some());
    }
}
