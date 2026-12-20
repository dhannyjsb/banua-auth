use crate::{
    crypto::{self, Envelope, Key, Record},
    vault::{Failure, Unlocked, SAMPLES},
};
use rusqlite::{params, Connection, OptionalExtension};
use secrecy::{ExposeSecret, SecretString};
use std::path::PathBuf;

pub struct Repository(pub PathBuf);
impl Repository {
    pub(crate) fn db(&self) -> Result<Connection, Failure> {
        Ok(Connection::open_with_flags(
            &self.0,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )?)
    }
    pub fn mode(&self) -> Result<&'static str, Failure> {
        mode(&self.db()?)
    }
    pub fn access(
        &self,
        setup: bool,
        password: Option<&SecretString>,
    ) -> Result<Unlocked, Failure> {
        let mut db = self.db()?;
        if setup || mode(&db)? != "pin" {
            return access(&mut db, setup, password);
        }
        unlock_pin(&mut db, password.ok_or(Failure)?, now()?)
    }
    pub fn set_pin(&self, key: &Key, pin: &str) -> Result<(), Failure> {
        set_pin(&mut self.db()?, key, pin)
    }
}

pub fn valid_pin(pin: &str) -> bool {
    (6..=12).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}
fn pin_password(pin: &str) -> SecretString {
    SecretString::from(format!("banua-pin:{pin}"))
}
fn now() -> Result<i64, Failure> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|t| t.as_secs() as i64)
        .map_err(|_| Failure)
}

fn set_pin(db: &mut Connection, key: &Key, pin: &str) -> Result<(), Failure> {
    if !valid_pin(pin) {
        return Err(Failure);
    }
    let envelope = crypto::wrap(key, &pin_password(pin))?;
    let tx = db.transaction()?;
    tx.execute(
        "UPDATE vault SET salt=?,wrapped=? WHERE id=1",
        params![envelope.salt, envelope.wrapped],
    )?;
    tx.execute("INSERT OR REPLACE INTO pin VALUES(1,0,0)", [])?;
    tx.commit()?;
    Ok(())
}

/// Five wrong PINs, then one try per minute. This slows guessing in the app only;
/// someone with the Windows session and the database can still try PINs offline.
fn unlock_pin(db: &mut Connection, pin: &SecretString, time: i64) -> Result<Unlocked, Failure> {
    let (fails, retry_at) = db.query_row("SELECT fails,retry_at FROM pin WHERE id=1", [], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
    })?;
    if time < retry_at {
        return Err(Failure);
    }
    // Counted before checking, so killing the app does not reset it.
    let wait = if fails >= 4 { time + 60 } else { 0 };
    db.execute("UPDATE pin SET fails=?,retry_at=?", [fails + 1, wait])?;
    let unlocked = access(db, false, Some(&pin_password(pin.expose_secret())))?;
    db.execute("UPDATE pin SET fails=0,retry_at=0", [])?;
    Ok(unlocked)
}

fn mode(db: &Connection) -> Result<&'static str, Failure> {
    let password = db
        .query_row("SELECT salt IS NOT NULL FROM vault WHERE id=1", [], |r| {
            r.get::<_, bool>(0)
        })
        .optional()?;
    match password {
        Some(true) if db.query_row("SELECT EXISTS(SELECT 1 FROM pin)", [], |r| r.get(0))? => {
            Ok("pin")
        }
        Some(true) => Ok("password"),
        Some(false) => Ok("windows"),
        None if db.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM accounts) AND NOT EXISTS(SELECT 1 FROM entries)",
            [],
            |r| r.get::<_, bool>(0),
        )? =>
        {
            Ok("setup")
        }
        _ => Err(Failure),
    }
}

fn access(
    db: &mut Connection,
    setup: bool,
    password: Option<&SecretString>,
) -> Result<Unlocked, Failure> {
    let tx = db.transaction()?;
    if setup != (mode(&tx)? == "setup") {
        return Err(Failure);
    }
    let key = if setup {
        let (envelope, key) = crypto::create(password)?;
        tx.execute(
            "INSERT INTO vault(id,salt,wrapped) VALUES(1,?,?)",
            params![envelope.salt, envelope.wrapped],
        )?;
        let sample = "1234567890".repeat(7);
        for (id, len) in SAMPLES {
            let record = crypto::seal(&key, id, &sample.as_bytes()[..len])?;
            tx.execute(
                "INSERT INTO accounts(id,issuer,name,nonce,ciphertext) VALUES(?,'RFC 6238',?,?,?)",
                params![id, id, record.nonce, record.ciphertext],
            )?;
        }
        key
    } else {
        let env = tx.query_row("SELECT salt,wrapped FROM vault WHERE id=1", [], |r| {
            Ok(Envelope {
                salt: r.get(0)?,
                wrapped: r.get(1)?,
            })
        })?;
        crypto::unwrap_key(&env, password)?
    };
    let mut records = Vec::new();
    for (id, _) in SAMPLES {
        records.push(tx.query_row(
            "SELECT nonce,ciphertext FROM accounts WHERE id=?",
            [id],
            |r| {
                Ok(Record {
                    nonce: r.get(0)?,
                    ciphertext: r.get(1)?,
                })
            },
        )?);
    }
    let unlocked = Unlocked { key, records };
    unlocked.verify()?;
    tx.commit()?;
    Ok(unlocked)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fresh() -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        crate::database::migrate(&mut db).unwrap();
        db
    }
    #[test]
    fn windows_reopen_and_tamper() {
        let mut db = fresh();
        drop(access(&mut db, true, None).unwrap());
        assert!(access(&mut db, true, None).is_err());
        assert_eq!(mode(&db).unwrap(), "windows");
        drop(access(&mut db, false, None).unwrap());
        db.execute(
            "UPDATE accounts SET ciphertext=zeroblob(36) WHERE id=?",
            [SAMPLES[0].0],
        )
        .unwrap();
        assert!(access(&mut db, false, None).is_err());
        db.execute("DELETE FROM vault", []).unwrap();
        assert!(mode(&db).is_err());
    }
    #[test]
    fn pin_replaces_protection_and_limits_attempts() {
        let mut db = fresh();
        let key = access(&mut db, true, None).unwrap().key;
        assert!(set_pin(&mut db, &key, "12345").is_err());
        set_pin(&mut db, &key, "123456").unwrap();
        assert_eq!(mode(&db).unwrap(), "pin");
        assert!(access(&mut db, false, None).is_err());
        drop(unlock_pin(&mut db, &"123456".into(), 100).unwrap());
        for _ in 0..5 {
            assert!(unlock_pin(&mut db, &"000000".into(), 100).is_err());
        }
        assert!(unlock_pin(&mut db, &"123456".into(), 159).is_err());
        drop(unlock_pin(&mut db, &"123456".into(), 160).unwrap());
    }
    #[test]
    fn password_required_after_reopening() {
        let mut db = fresh();
        let p = SecretString::from("synthetic passphrase");
        assert!(access(&mut db, true, Some(&"short".into())).is_err());
        assert_eq!(mode(&db).unwrap(), "setup");
        drop(access(&mut db, true, Some(&p)).unwrap());
        assert_eq!(mode(&db).unwrap(), "password");
        assert!(access(&mut db, false, None).is_err());
        assert!(access(&mut db, false, Some(&"wrong passphrase".into())).is_err());
        drop(access(&mut db, false, Some(&p)).unwrap());
        db.execute("UPDATE vault SET salt=NULL", []).unwrap();
        assert!(access(&mut db, false, None).is_err());
    }
}
