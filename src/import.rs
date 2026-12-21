use crate::{
    accounts::{self, Account, Info, Reply},
    crypto::{self, Key},
    vault::Failure,
};
use data_encoding::{BASE32, BASE32_NOPAD, BASE64, BASE64_NOPAD, HEXLOWER};
use prost::Message;
use rusqlite::{Connection, TransactionBehavior};
use std::collections::{BTreeMap, HashMap};
use url::Url;
use zeroize::Zeroizing;

#[derive(Message)]
pub(crate) struct Migration {
    #[prost(message, repeated, tag = "1")]
    entries: Vec<Account>,
    #[prost(int32, tag = "2")]
    version: i32,
    #[prost(int32, tag = "3")]
    size: i32,
    #[prost(int32, tag = "4")]
    index: i32,
    #[prost(int32, tag = "5")]
    id: i32,
}

/// Google's side of the format. Its newer exports use tag 8 for an ID, where `Account`
/// keeps our own period, so their entries must not be decoded as `Account`.
#[derive(Message)]
#[prost(skip_debug)]
struct GoogleAccount {
    #[prost(bytes = "vec", tag = "1")]
    secret: Vec<u8>,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    issuer: String,
    #[prost(int32, tag = "4")]
    algorithm: i32,
    #[prost(int32, tag = "5")]
    digits: i32,
    #[prost(int32, tag = "6")]
    kind: i32,
    #[prost(int64, tag = "7")]
    counter: i64,
}
impl std::fmt::Debug for GoogleAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("GoogleAccount(redacted)")
    }
}
#[derive(Message)]
struct GoogleMigration {
    #[prost(message, repeated, tag = "1")]
    entries: Vec<GoogleAccount>,
    #[prost(int32, tag = "2")]
    version: i32,
    #[prost(int32, tag = "3")]
    size: i32,
    #[prost(int32, tag = "4")]
    index: i32,
    #[prost(int32, tag = "5")]
    id: i32,
}
impl From<GoogleMigration> for Migration {
    fn from(m: GoogleMigration) -> Self {
        Self {
            entries: m
                .entries
                .into_iter()
                .map(|a| Account {
                    secret: a.secret,
                    name: a.name,
                    issuer: a.issuer,
                    algorithm: a.algorithm,
                    digits: a.digits,
                    kind: a.kind,
                    counter: a.counter,
                    period: 30,
                    category: String::new(),
                    favorite: false,
                    icon: String::new(),
                })
                .collect(),
            version: m.version,
            size: m.size,
            index: m.index,
            id: m.id,
        }
    }
}

/// The standard `otpauth://` link for one account, which any authenticator app can scan.
pub(crate) fn otpauth(a: &Account) -> Zeroizing<String> {
    let hotp = a.kind == 1;
    let mut url = Url::parse(if hotp {
        "otpauth://hotp/"
    } else {
        "otpauth://totp/"
    })
    .expect("constant URL is valid");
    if a.issuer.is_empty() {
        url.set_path(&a.name);
    } else {
        url.set_path(&format!("{}:{}", a.issuer, a.name));
    }
    let secret = Zeroizing::new(BASE32_NOPAD.encode(&a.secret));
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("secret", &secret);
        if !a.issuer.is_empty() {
            query.append_pair("issuer", &a.issuer);
        }
        query.append_pair(
            "algorithm",
            match a.algorithm {
                2 => "SHA256",
                3 => "SHA512",
                _ => "SHA1",
            },
        );
        query.append_pair("digits", if a.digits == 2 { "8" } else { "6" });
        if hotp {
            query.append_pair("counter", &a.counter.to_string());
        } else {
            query.append_pair("period", &a.period.to_string());
        }
    }
    Zeroizing::new(url.into())
}

fn labels(a: &mut Account, strict: bool) -> Reply<()> {
    if let Some((prefix, name)) = a.name.split_once(':') {
        if strict && !a.issuer.is_empty() && a.issuer != prefix.trim() {
            return Err("Conflicting issuer");
        }
        if a.issuer.is_empty() {
            a.issuer = prefix.trim().into()
        }
        if a.issuer == prefix.trim() {
            a.name = name.trim().into()
        }
    }
    a.name = a.name.trim().into();
    a.issuer = a.issuer.trim().into();
    a.validate()
}
pub(crate) fn parse(input: &str) -> Reply<Migration> {
    const INVALID: &str = "Invalid authenticator URI";
    if input.len() > 65536 || input.chars().any(char::is_control) {
        return Err(INVALID);
    }
    let url = Url::parse(input).map_err(|_| INVALID)?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err(INVALID);
    }
    let mut q = HashMap::new();
    for (k, v) in url.query_pairs() {
        if q.insert(k.into_owned(), Zeroizing::new(v.into_owned()))
            .is_some()
        {
            return Err("Repeated URI parameter");
        }
    }
    let get = |key: &str| q.get(key).map(|s| s.as_str());
    if url.scheme() == "otpauth-migration"
        && url.host_str() == Some("offline")
        && matches!(url.path(), "" | "/")
    {
        let encoded = Zeroizing::new(get("data").ok_or(INVALID)?.replace(' ', "+"));
        let bytes = Zeroizing::new(
            BASE64
                .decode(encoded.as_bytes())
                .or_else(|_| BASE64_NOPAD.decode(encoded.as_bytes()))
                .map_err(|_| INVALID)?,
        );
        let mut m = Migration::from(GoogleMigration::decode(&bytes[..]).map_err(|_| INVALID)?);
        if !matches!(m.version, 1 | 2)
            || !(1..=64).contains(&m.size)
            || !(0..m.size).contains(&m.index)
            || m.entries.is_empty()
            || m.entries.len() > 100
        {
            return Err("Invalid migration version or batch");
        }
        for a in &mut m.entries {
            labels(a, false)?;
        }
        return Ok(m);
    }
    if url.scheme() != "otpauth" {
        return Err(INVALID);
    }
    let kind = match url.host_str() {
        Some("totp") => 2,
        Some("hotp") => 1,
        _ => return Err(INVALID),
    };
    let encoded = Zeroizing::new(get("secret").ok_or(INVALID)?.to_ascii_uppercase());
    let encoding = if encoded.ends_with('=') {
        &BASE32
    } else {
        &BASE32_NOPAD
    };
    let secret = encoding
        .decode(encoded.as_bytes())
        .map_err(|_| "Invalid Base32 secret")?;
    let mut a = Account::default();
    a.secret = secret;
    a.name = percent_encoding::percent_decode_str(url.path().strip_prefix('/').ok_or(INVALID)?)
        .decode_utf8()
        .map_err(|_| INVALID)?
        .into_owned();
    a.issuer = get("issuer").unwrap_or("").into();
    a.algorithm = match get("algorithm")
        .unwrap_or("SHA1")
        .to_ascii_uppercase()
        .as_str()
    {
        "SHA1" => 1,
        "SHA256" => 2,
        "SHA512" => 3,
        _ => return Err("Unsupported algorithm"),
    };
    a.digits = match get("digits").unwrap_or("6") {
        "6" => 1,
        "8" => 2,
        _ => return Err("Unsupported digits"),
    };
    a.kind = kind;
    if kind == 1 {
        a.counter = get("counter")
            .ok_or("Missing HOTP counter")?
            .parse()
            .map_err(|_| INVALID)?;
    } else if get("counter").is_some() {
        return Err(INVALID);
    }
    a.period = get("period").unwrap_or("30").parse().map_err(|_| INVALID)?;
    labels(&mut a, true)?;
    Ok(Migration {
        entries: vec![a],
        size: 1,
        ..Default::default()
    })
}

pub struct Batch {
    id: i32,
    size: i32,
    parts: BTreeMap<i32, Vec<Account>>,
    token: String,
    duplicates: Vec<bool>,
}
pub struct Preview {
    pub(crate) token: String,
    pub received: usize,
    pub total: i32,
    pub rows: Vec<Row>,
}
pub struct Row {
    pub info: Info,
    pub duplicate: bool,
}
impl Batch {
    pub(crate) fn backup(
        entries: Vec<Account>,
        existing: &[(String, Account)],
    ) -> Reply<(Self, Preview)> {
        let part = Migration {
            entries,
            size: 1,
            ..Default::default()
        };
        let mut batch = Self::empty(&part);
        batch.add(part)?;
        let preview = batch.preview(existing);
        Ok((batch, preview))
    }
    pub(crate) fn empty(m: &Migration) -> Self {
        Self {
            id: m.id,
            size: m.size,
            parts: BTreeMap::new(),
            token: String::new(),
            duplicates: vec![],
        }
    }
    pub(crate) fn add(&mut self, m: Migration) -> Reply<()> {
        if m.id != self.id || m.size != self.size {
            return Err("Different migration batch. Cancel to start again.");
        }
        if self.parts.contains_key(&m.index) {
            return Err("This part was already scanned");
        }
        if self.parts.values().map(Vec::len).sum::<usize>() + m.entries.len() > 1000 {
            return Err("Too many accounts");
        }
        self.token = HEXLOWER.encode(&crypto::random::<16>()?);
        self.parts.insert(m.index, m.entries);
        Ok(())
    }
    fn rows(&self, existing: &[(String, Account)]) -> Vec<(&Account, bool)> {
        let mut seen: Vec<&Account> = Vec::new();
        self.parts
            .values()
            .flatten()
            .map(|a| {
                let duplicate = existing.iter().any(|(_, b)| a.duplicate(b))
                    || seen.iter().any(|b| a.duplicate(b));
                seen.push(a);
                (a, duplicate)
            })
            .collect()
    }
    pub(crate) fn preview(&mut self, existing: &[(String, Account)]) -> Preview {
        self.duplicates = self
            .rows(existing)
            .into_iter()
            .map(|(_, dup)| dup)
            .collect();
        Preview {
            token: self.token.clone(),
            received: self.parts.len(),
            total: self.size,
            rows: self
                .rows(existing)
                .into_iter()
                .map(|(a, duplicate)| Row {
                    info: a.info(),
                    duplicate,
                })
                .collect(),
        }
    }
    pub(crate) fn save(&self, db: &mut Connection, key: &Key, token: &str) -> Reply<usize> {
        if self.token != token || self.parts.len() != self.size as usize {
            return Err("Incomplete or expired preview");
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Failure::from)?;
        let existing = accounts::all(&tx, key)?;
        let rows = self.rows(&existing);
        if rows
            .iter()
            .map(|(_, dup)| *dup)
            .ne(self.duplicates.iter().copied())
        {
            return Err("Accounts changed. Cancel and preview the import again.");
        }
        let mut count = 0;
        for (a, duplicate) in rows {
            if !duplicate {
                accounts::insert(&tx, key, a)?;
                count += 1;
            }
        }
        if existing.len() + count > 1000 {
            return Err("Vault limit is 1,000 accounts");
        }
        tx.commit().map_err(Failure::from)?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests;
