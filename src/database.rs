use rusqlite::{Connection, TransactionBehavior};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Database error")]
    Sql(#[from] rusqlite::Error),
    #[error("Unsupported database version {0}")]
    Version(i64),
}

pub fn initialize(path: &Path) -> Result<(), Error> {
    migrate(&mut Connection::open(path)?)
}

pub(crate) fn migrate(db: &mut Connection) -> Result<(), Error> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = tx.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?;
    match version {
        0 => tx.execute_batch(
            "CREATE TABLE accounts (
id TEXT PRIMARY KEY NOT NULL CHECK(length(id)>0),
issuer TEXT NOT NULL,
name TEXT NOT NULL,
nonce BLOB NOT NULL UNIQUE CHECK(length(nonce)=12),
ciphertext BLOB NOT NULL CHECK(length(ciphertext)>16)
) STRICT;
PRAGMA user_version=1;",
        )?,
        1..=4 => {
            tx.prepare("SELECT id,issuer,name,nonce,ciphertext FROM accounts LIMIT 0")?;
        }
        other => return Err(Error::Version(other)),
    }
    if version < 2 {
        tx.execute_batch(
            "CREATE TABLE vault(
id INTEGER PRIMARY KEY CHECK(id=1),
salt BLOB CHECK(salt IS NULL OR length(salt)=16),
wrapped BLOB NOT NULL CHECK(length(wrapped) BETWEEN 32 AND 8192)
) STRICT;
PRAGMA user_version=2;",
        )?;
    }
    tx.prepare("SELECT salt,wrapped FROM vault WHERE id=1")?;
    if version < 3 {
        tx.execute_batch(
            "CREATE TABLE entries(
id TEXT PRIMARY KEY CHECK(length(id)=32),
position INTEGER NOT NULL,
nonce BLOB NOT NULL UNIQUE CHECK(length(nonce)=12),
ciphertext BLOB NOT NULL CHECK(length(ciphertext) BETWEEN 17 AND 8192)
) STRICT;
PRAGMA user_version=3;",
        )?;
    }
    tx.prepare("SELECT id,position,nonce,ciphertext FROM entries LIMIT 0")?;
    if version < 4 {
        tx.execute_batch(
            "CREATE TABLE desktop(
id INTEGER PRIMARY KEY CHECK(id=1),
shortcut TEXT NOT NULL,
timeout INTEGER NOT NULL CHECK(timeout BETWEEN 5 AND 120)
) STRICT;
INSERT INTO desktop VALUES(1,'Ctrl+Shift+O',15);
PRAGMA user_version=4;",
        )?;
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS cloud(
id INTEGER PRIMARY KEY CHECK(id=1),
nonce BLOB NOT NULL CHECK(length(nonce)=12),
ciphertext BLOB NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS telemetry(
id INTEGER PRIMARY KEY CHECK(id=1),
install TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS pin(
id INTEGER PRIMARY KEY CHECK(id=1),
fails INTEGER NOT NULL,
retry_at INTEGER NOT NULL
) STRICT;",
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrades_v2_without_replacing_vault() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&mut db).unwrap();
        db.execute_batch("DROP TABLE desktop; DROP TABLE entries; INSERT INTO vault VALUES(1,NULL,zeroblob(64));PRAGMA user_version=2;").unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(
            db.query_row("SELECT length(wrapped) FROM vault", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            64
        );
    }
    #[test]
    fn upgrades_v1() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&mut db).unwrap();
        db.execute_batch(
            "DROP TABLE desktop; DROP TABLE entries; DROP TABLE vault; PRAGMA user_version=1;",
        )
        .unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            4
        );
        db.prepare("SELECT salt,wrapped FROM vault").unwrap();
    }
    #[test]
    fn migration_is_repeatable() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&mut db).unwrap();
        db.execute(
            "INSERT INTO accounts VALUES ('1','','',zeroblob(12),zeroblob(36))",
            [],
        )
        .unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM accounts", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert!(db
            .execute(
                "INSERT INTO accounts VALUES ('2','','',zeroblob(12),zeroblob(36))",
                []
            )
            .is_err());
        db.execute_batch("PRAGMA user_version=5").unwrap();
        assert!(matches!(migrate(&mut db), Err(Error::Version(5))));
    }
}
