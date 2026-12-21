//! What a release signature covers. Shared by the app and the `banua-sign` tool.

use sha2::{Digest, Sha256};

/// The version is signed too, so an old signed installer cannot be offered as new.
pub fn message(version: &str, installer: &[u8]) -> Vec<u8> {
    let mut out = b"banua-update-v1\0".to_vec();
    out.extend_from_slice(version.as_bytes());
    out.push(0);
    out.extend_from_slice(&Sha256::digest(installer));
    out
}
