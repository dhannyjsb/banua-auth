use crate::{platform::dpapi, vault::Failure};
use aes_gcm::{
    aead::{rand_core::RngCore, Aead, OsRng, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use argon2::{Algorithm, Argon2, Params, Version};
use secrecy::{ExposeSecret, SecretBox, SecretString};
use zeroize::Zeroizing;

pub type Key = SecretBox<[u8; 32]>;
pub struct Envelope {
    pub salt: Option<Vec<u8>>,
    pub wrapped: Vec<u8>,
}
pub struct Record {
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Failure> {
    let mut bytes = [0; N];
    OsRng.try_fill_bytes(&mut bytes).map_err(|_| Failure)?;
    Ok(bytes)
}

// Vault envelope v1 and portable backup v1 share this fixed Argon2id profile.
pub(crate) fn derive_password_key(
    p: &SecretString,
    salt: &[u8],
) -> Result<Zeroizing<[u8; 32]>, Failure> {
    if salt.len() != 16 || p.expose_secret().len() > 1024 || p.expose_secret().chars().count() < 12
    {
        return Err(Failure);
    }
    let mut out = Zeroizing::new([0; 32]);
    let params = Params::new(65536, 3, 4, Some(32)).map_err(|_| Failure)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(p.expose_secret().as_bytes(), salt, &mut *out)
        .map_err(|_| Failure)?;
    Ok(out)
}

fn entropy(
    password: Option<&SecretString>,
    salt: Option<&[u8]>,
) -> Result<Zeroizing<[u8; 32]>, Failure> {
    let mut out = Zeroizing::new([0; 32]);
    match (password, salt) {
        (None, None) => {}
        (Some(p), Some(s)) => {
            out = derive_password_key(p, s)?;
        }
        _ => return Err(Failure),
    }
    Ok(out)
}

pub fn create(password: Option<&SecretString>) -> Result<(Envelope, Key), Failure> {
    let salt = password.map(|_| random::<16>()).transpose()?.map(Vec::from);
    let extra = entropy(password, salt.as_deref())?;
    let mut raw = Box::new([0u8; 32]);
    OsRng.try_fill_bytes(raw.as_mut()).map_err(|_| Failure)?;
    let key = Key::new(raw);
    let wrapped = dpapi(key.expose_secret(), &*extra, true)?.to_vec();
    Ok((Envelope { salt, wrapped }, key))
}

/// Re-protect an open vault's key.
pub fn wrap(key: &Key, password: &SecretString) -> Result<Envelope, Failure> {
    let salt = random::<16>()?.to_vec();
    let extra = entropy(Some(password), Some(&salt))?;
    let wrapped = dpapi(key.expose_secret(), &*extra, true)?.to_vec();
    Ok(Envelope {
        salt: Some(salt),
        wrapped,
    })
}

pub fn unwrap_key(env: &Envelope, password: Option<&SecretString>) -> Result<Key, Failure> {
    let extra = entropy(password, env.salt.as_deref())?;
    let raw = dpapi(&env.wrapped, &*extra, false)?;
    if raw.len() != 32 {
        return Err(Failure);
    }
    let mut key = Box::new([0; 32]);
    key.copy_from_slice(&raw);
    Ok(Key::new(key))
}

pub fn seal(key: &Key, id: &str, secret: &[u8]) -> Result<Record, Failure> {
    let nonce = random()?;
    let ciphertext = Aes256Gcm::new(key.expose_secret().into())
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: secret,
                aad: id.as_bytes(),
            },
        )
        .map_err(|_| Failure)?;
    Ok(Record { nonce, ciphertext })
}

pub fn open(key: &Key, id: &str, record: &Record) -> Result<Zeroizing<Vec<u8>>, Failure> {
    Aes256Gcm::new(key.expose_secret().into())
        .decrypt(
            Nonce::from_slice(&record.nonce),
            Payload {
                msg: &record.ciphertext,
                aad: id.as_bytes(),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| Failure)
}

#[test]
fn authentication() {
    let key = Key::new(Box::new([42; 32]));
    let mut record = seal(&key, "first", b"example").unwrap();
    assert_eq!(&**open(&key, "first", &record).unwrap(), b"example");
    assert_ne!(record.nonce, seal(&key, "first", b"example").unwrap().nonce);
    assert!(open(&key, "second", &record).is_err());
    record.ciphertext[0] ^= 1;
    assert!(open(&key, "first", &record).is_err());
}
