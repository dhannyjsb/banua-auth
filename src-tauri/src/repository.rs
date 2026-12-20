use crate::{
    crypto::{self, Envelope, Record},
    vault::{Failure, Unlocked, SAMPLES},
};
use rusqlite::{params, Connection, OptionalExtension};
use secrecy::SecretString;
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
        access(&mut self.db()?, setup, password)
    }
}

fn mode(db: &Connection) -> Result<&'static str, Failure> {
    let password = db
        .query_row("SELECT salt IS NOT NULL FROM vault WHERE id=1", [], |r| {
            r.get::<_, bool>(0)
        })
        .optional()?;
    match password {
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
