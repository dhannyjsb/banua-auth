//! Updates from the project's GitHub releases. An installer only runs if it carries a
//! signature from the release key, made over its exact bytes and version.

use crate::{accounts::Reply, cloud, signing};
use data_encoding::BASE64;
use ed25519_dalek::{Signature, VerifyingKey};
use std::io::Write;

const LATEST: &str = "https://api.github.com/repos/dhannyjsb/banua-auth/releases/latest";
const PUBLIC_KEY: &str = "aWKgdRYAX55bYbA9W2s8MN+Pn5o61aHTSmX50649S08=";
const MAX: u64 = 64 * 1024 * 1024;
const OFFLINE: &str = "Could not check for updates. Check your internet connection.";
const BAD: &str = "The update failed its signature check and was not installed.";

#[derive(Clone)]
pub struct Release {
    pub version: String,
    installer: String,
    signature: String,
}

fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim_start_matches('v').splitn(3, '.');
    let mut next = || parts.next()?.parse().ok();
    Some((next()?, next()?, next()?))
}
fn newer(candidate: &str, current: &str) -> bool {
    matches!((parse(candidate), parse(current)), (Some(a), Some(b)) if a > b)
}

fn download(url: &str, limit: u64) -> Reply<Vec<u8>> {
    cloud::agent()
        .get(url)
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|_| OFFLINE)?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| OFFLINE)
}

/// The latest release, if it is newer than this build and has a signed installer.
pub fn check() -> Reply<Option<Release>> {
    let bytes = cloud::agent()
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => "No published release found yet.",
            _ => OFFLINE,
        })?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()
        .map_err(|_| OFFLINE)?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| OFFLINE)?;
    let version = json["tag_name"]
        .as_str()
        .unwrap_or_default()
        .trim_start_matches('v');
    if !newer(version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let assets = json["assets"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let url = |suffix: &str| {
        assets
            .iter()
            .find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(suffix)))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(str::to_owned)
    };
    match (url("-setup.exe"), url("-setup.exe.sig")) {
        (Some(installer), Some(signature)) => Ok(Some(Release {
            version: version.into(),
            installer,
            signature,
        })),
        _ => Ok(None),
    }
}

fn verify(version: &str, installer: &[u8], signature: &str) -> Reply<()> {
    let key: [u8; 32] = BASE64
        .decode(PUBLIC_KEY.as_bytes())
        .ok()
        .and_then(|k| k.try_into().ok())
        .ok_or(BAD)?;
    let signature: [u8; 64] = BASE64
        .decode(signature.trim().as_bytes())
        .ok()
        .and_then(|s| s.try_into().ok())
        .ok_or(BAD)?;
    VerifyingKey::from_bytes(&key)
        .map_err(|_| BAD)?
        .verify_strict(
            &signing::message(version, installer),
            &Signature::from_bytes(&signature),
        )
        .map_err(|_| BAD)
}

/// Download, verify and start the installer. The caller should quit right after.
pub fn install(release: &Release) -> Reply<()> {
    let signature = download(&release.signature, 1024)?;
    let installer = download(&release.installer, MAX)?;
    verify(
        &release.version,
        &installer,
        std::str::from_utf8(&signature).map_err(|_| BAD)?,
    )?;
    let mut file = tempfile::Builder::new()
        .prefix("banua-update-")
        .suffix(".exe")
        .tempfile()
        .map_err(|_| "Could not save the update")?;
    file.write_all(&installer)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| "Could not save the update")?;
    // Kept on disk: the installer runs after this process exits. Windows clears %TEMP%.
    let path = file
        .into_temp_path()
        .keep()
        .map_err(|_| "Could not save the update")?;
    std::process::Command::new(path)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .spawn()
        .map_err(|_| "Could not start the update")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn versions_compare_numerically() {
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("v1.0.0", "0.2.0"));
        assert!(!newer("0.2.0", "0.2.0"));
        assert!(!newer("0.1.9", "0.2.0"));
        assert!(!newer("nightly", "0.2.0"));
    }

    #[test]
    fn only_the_release_key_and_exact_version_pass() {
        assert!(verify("0.3.0", b"installer", &BASE64.encode(&[0; 64])).is_err());
        // A different key must fail even with a well-formed signature.
        let other = SigningKey::from_bytes(&[7; 32]);
        let signed = other.sign(&signing::message("0.3.0", b"installer"));
        assert!(verify("0.3.0", b"installer", &BASE64.encode(&signed.to_bytes())).is_err());
        assert_eq!(signing::message("0.3.0", b"x").len(), 16 + 5 + 1 + 32);
        assert_ne!(
            signing::message("0.3.0", b"x"),
            signing::message("0.2.0", b"x")
        );
    }
}
