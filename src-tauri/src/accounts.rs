use crate::{
    crypto::{self, Key, Record},
    engine::{Algorithm, Digits, Totp},
    repository::Repository,
    vault::{self, Failure},
};
use prost::Message;
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;
use zeroize::{Zeroize, Zeroizing};

pub type Reply<T> = Result<T, &'static str>;
impl From<Failure> for &'static str {
    fn from(_: Failure) -> Self {
        "Vault unavailable or data damaged"
    }
}

// Fields 1–7 use Google's OtpParameters tags. Only the local database uses 8–11.
#[derive(Message)]
#[prost(skip_debug)]
pub struct Account {
    #[prost(bytes = "vec", tag = "1")]
    pub secret: Vec<u8>,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(string, tag = "3")]
    pub issuer: String,
    #[prost(int32, tag = "4")]
    pub algorithm: i32,
    #[prost(int32, tag = "5")]
    pub digits: i32,
    #[prost(int32, tag = "6")]
    pub kind: i32,
    #[prost(int64, tag = "7")]
    pub counter: i64,
    #[prost(uint32, tag = "8")]
    pub period: u32,
    #[prost(string, tag = "9")]
    pub category: String,
    #[prost(bool, tag = "10")]
    pub favorite: bool,
    #[prost(string, tag = "11")]
    pub icon: String,
}
impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Account(redacted)")
    }
}
impl Drop for Account {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

#[derive(Serialize)]
pub struct Info {
    name: String,
    issuer: String,
    category: String,
    icon: String,
    favorite: bool,
    algorithm: &'static str,
    digits: u8,
    period: u32,
    counter: Option<String>,
}
impl Account {
    pub fn validate(&self) -> Reply<()> {
        if !(10..=512).contains(&self.secret.len()) {
            return Err("Secret must contain 10–512 decoded bytes");
        }
        if self.name.trim().is_empty()
            || [&self.name, &self.issuer, &self.category, &self.icon]
                .iter()
                .any(|v| {
                    v.len() > 256
                        || v.chars().any(|c| {
                            c.is_control()
                                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                        })
                })
            || self.icon.chars().count() > 4
        {
            return Err("Invalid account label or icon");
        }
        if !(1..=3).contains(&self.algorithm)
            || !matches!(self.digits, 1 | 2)
            || !matches!(self.kind, 1 | 2)
            || !(1..=3600).contains(&self.period)
            || self.counter < 0
            || (self.kind == 2 && self.counter != 0)
        {
            return Err("Unsupported OTP parameters");
        }
        Ok(())
    }
    pub fn info(&self) -> Info {
        Info {
            name: self.name.clone(),
            issuer: self.issuer.clone(),
            category: self.category.clone(),
            icon: self.icon.clone(),
            favorite: self.favorite,
            algorithm: match self.algorithm {
                1 => "SHA1",
                2 => "SHA256",
                _ => "SHA512",
            },
            digits: if self.digits == 1 { 6 } else { 8 },
            period: self.period,
            counter: (self.kind == 1).then(|| self.counter.to_string()),
        }
    }
    pub fn duplicate(&self, other: &Self) -> bool {
        self.secret == other.secret
    }
    fn token(&self, now: u64) -> Result<(String, u32), Failure> {
        let encoded = Zeroizing::new(data_encoding::BASE32_NOPAD.encode(&self.secret));
        let engine = Totp::new(
            &encoded,
            match self.algorithm {
                1 => Algorithm::Sha1,
                2 => Algorithm::Sha256,
                _ => Algorithm::Sha512,
            },
            if self.digits == 1 {
                Digits::Six
            } else {
                Digits::Eight
            },
            Some(self.period),
        )
        .map_err(|_| Failure)?;
        if self.kind == 1 {
            return Ok((engine.hotp(self.counter as u64), 0));
        }
        let t = engine.at(now);
        Ok((t.code, t.remaining))
    }
    fn seal(&self, key: &Key, id: &str) -> Result<Record, Failure> {
        self.validate().map_err(|_| Failure)?;
        crypto::seal(key, id, &Zeroizing::new(self.encode_to_vec()))
    }
}

pub fn all(db: &Connection, key: &Key) -> Result<Vec<(String, Account)>, Failure> {
    let mut stmt =
        db.prepare("SELECT id,nonce,ciphertext FROM entries ORDER BY position,id LIMIT 1001")?;
    let mut rows = stmt.query([])?;
    let mut out = vec![];
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let record = Record {
            nonce: row.get(1)?,
            ciphertext: row.get(2)?,
        };
        let bytes = crypto::open(key, &id, &record)?;
        let account = Account::decode(&bytes[..]).map_err(|_| Failure)?;
        account.validate().map_err(|_| Failure)?;
        out.push((id, account));
        if out.len() > 1000 {
            return Err(Failure);
        }
    }
    Ok(out)
}
pub fn insert(db: &Connection, key: &Key, account: &Account) -> Result<(), Failure> {
    let id = data_encoding::HEXLOWER.encode(&crypto::random::<16>()?);
    let r = account.seal(key, &id)?;
    db.execute("INSERT INTO entries(id,position,nonce,ciphertext) SELECT ?,coalesce(max(position),0)+1,?,? FROM entries",params![id,r.nonce,r.ciphertext])?;
    Ok(())
}
fn now() -> Result<u64, Failure> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Failure)?
        .as_secs())
}

#[derive(Serialize)]
pub struct Card {
    id: String,
    #[serde(flatten)]
    info: Info,
    code: String,
    remaining: u32,
}
#[tauri::command]
pub fn list(window: tauri::Window, repo: State<Repository>) -> Reply<Vec<Card>> {
    let state = vault::session();
    let key = &state.for_window(window.label()).ok_or("Locked")?.key;
    let time = now()?;
    all(&repo.db()?, key)?
        .into_iter()
        .map(|(id, a)| {
            let (code, remaining) = a.token(time)?;
            Ok(Card {
                id,
                info: a.info(),
                code,
                remaining,
            })
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Change {
    Edit {
        name: String,
        issuer: String,
        category: String,
        icon: String,
    },
    Favorite,
    Delete,
    Up,
    Down,
    Advance {
        counter: String,
    },
}
#[tauri::command]
pub fn change(
    window: tauri::Window,
    repo: State<Repository>,
    id: String,
    operation: Change,
) -> Reply<()> {
    if window.label() != "main" {
        return Err("Unavailable");
    }
    let state = vault::session();
    let key = &state.active.as_ref().ok_or("Locked")?.key;
    modify(&mut repo.db()?, key, &id, operation)
}
fn modify(db: &mut Connection, key: &Key, id: &str, operation: Change) -> Reply<()> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(Failure::from)?;
    let mut rows = all(&tx, key)?;
    let i = rows
        .iter()
        .position(|(k, _)| k == id)
        .ok_or("Missing account")?;
    let a = &mut rows[i].1;
    match operation {
        Change::Delete => {
            tx.execute("DELETE FROM entries WHERE id=?", [id])
                .map_err(Failure::from)?;
        }
        Change::Up | Change::Down => {
            let j = if matches!(operation, Change::Up) {
                i.saturating_sub(1)
            } else {
                (i + 1).min(rows.len() - 1)
            };
            rows.swap(i, j);
            for (pos, (k, _)) in rows.iter().enumerate() {
                tx.execute(
                    "UPDATE entries SET position=? WHERE id=?",
                    params![pos as i64, k],
                )
                .map_err(Failure::from)?;
            }
        }
        other => {
            match other {
                Change::Edit {
                    name,
                    issuer,
                    category,
                    icon,
                } => {
                    a.name = name.trim().into();
                    a.issuer = issuer.trim().into();
                    a.category = category.trim().into();
                    a.icon = icon.trim().into();
                }
                Change::Favorite => a.favorite = !a.favorite,
                Change::Advance { counter } if a.kind == 1 && counter == a.counter.to_string() => {
                    a.counter = a.counter.checked_add(1).ok_or("Counter exhausted")?;
                }
                _ => return Err("Refresh the account and try again"),
            }
            a.validate()?;
            let r = a.seal(key, id)?;
            tx.execute(
                "UPDATE entries SET nonce=?,ciphertext=? WHERE id=?",
                params![r.nonce, r.ciphertext, id],
            )
            .map_err(Failure::from)?;
        }
    }
    tx.commit().map_err(Failure::from)?;
    Ok(())
}

#[tauri::command]
pub fn copy_code(window: tauri::Window, repo: State<Repository>, id: String) -> Reply<()> {
    let timeout = crate::desktop::timeout(&window);
    let state = vault::session();
    let key = &state.for_window(window.label()).ok_or("Locked")?.key;
    let (_, a) = all(&repo.db()?, key)?
        .into_iter()
        .find(|(k, _)| k == &id)
        .ok_or("Missing account")?;
    let (code, _) = a.token(now()?)?;
    crate::clipboard::copy(Zeroizing::new(code), timeout)
}

#[test]
fn persistent_hotp_and_edits() {
    let mut db = Connection::open_in_memory().unwrap();
    crate::database::migrate(&mut db).unwrap();
    let key = Key::new(Box::new([1; 32]));
    let a = Account {
        secret: b"12345678901234567890".to_vec(),
        name: "Demo".into(),
        algorithm: 1,
        digits: 1,
        kind: 1,
        period: 30,
        issuer: String::new(),
        category: String::new(),
        icon: String::new(),
        favorite: false,
        counter: 0,
    };
    insert(&db, &key, &a).unwrap();
    let (id, a) = all(&db, &key).unwrap().pop().unwrap();
    assert_eq!(a.token(0).unwrap().0, "755224");
    let advance = || Change::Advance {
        counter: "0".into(),
    };
    modify(&mut db, &key, &id, advance()).unwrap();
    assert!(modify(&mut db, &key, &id, advance()).is_err());
    modify(&mut db, &key, &id, Change::Favorite).unwrap();
    let (_, a) = all(&db, &key).unwrap().pop().unwrap();
    assert!(a.favorite);
    assert_eq!(a.token(0).unwrap().0, "287082");
    modify(&mut db, &key, &id, Change::Delete).unwrap();
    assert!(all(&db, &key).unwrap().is_empty());
}
