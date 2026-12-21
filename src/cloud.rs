//! Google sign-in (loopback + PKCE) and the one file Banua keeps in Drive's hidden app folder.
//! Only already-encrypted bytes pass through here.

use crate::{accounts::Reply, crypto};
use data_encoding::{BASE64, BASE64URL_NOPAD};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    time::{Duration, Instant},
};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use url::Url;
use zeroize::Zeroizing;

const CLIENT: Option<(&str, &str)> = match (
    option_env!("GOOGLE_CLIENT_ID"),
    option_env!("GOOGLE_CLIENT_SECRET"),
) {
    (Some(id), Some(secret)) => Some((id, secret)),
    _ => None,
};
const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const FILES: &str = "https://www.googleapis.com/drive/v3/files";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files";
const NAME: &str = "banua-sync.banuaauth";
const MAX: u64 = 4 * 1024 * 1024;
const OFFLINE: &str = "Could not reach Google Drive. Check your internet connection.";
const SIGN_IN: &str = "Google sign-in failed. Try again.";

pub fn configured() -> bool {
    CLIENT.is_some()
}

fn client() -> Reply<(&'static str, &'static str)> {
    CLIENT.ok_or("This build has no Google client. Add google_client.json and rebuild.")
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

fn token(form: &[(&str, &str)]) -> Reply<serde_json::Value> {
    let mut response = agent()
        .post(TOKEN)
        .send_form(form.iter().copied())
        .map_err(|e| match e {
            ureq::Error::StatusCode(_) => "Google access expired. Disconnect and sign in again.",
            _ => OFFLINE,
        })?;
    let bytes = response.body_mut().read_to_vec().map_err(|_| OFFLINE)?;
    serde_json::from_slice(&bytes).map_err(|_| SIGN_IN)
}

fn open_browser(url: &str) {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
    let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    // SAFETY: both strings are NUL terminated and outlive the call.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// The code from the browser's redirect, only if it carries our `state`.
fn redirect_code(request_line: &str, state: &str) -> Option<String> {
    let target = request_line.split_whitespace().nth(1)?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(target).ok()?;
    let find = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    (find("state")? == state).then(|| find("code"))?
}

/// What the browser shows after Google sends it back here.
fn page(signed_in: bool) -> String {
    let (title, text) = if signed_in {
        (
            "You're signed in",
            "Return to Banua to finish setting up sync. You can close this tab.",
        )
    } else {
        (
            "Sign-in not completed",
            "Return to Banua and try signing in with Google again.",
        )
    };
    include_str!("signed_in.html")
        .replace("{title}", title)
        .replace("{text}", text)
        .replace("{logo}", &BASE64.encode(include_bytes!("logo.png")))
}

/// Opens the browser and waits for the user to approve. Returns the refresh token.
pub fn sign_in() -> Reply<Zeroizing<String>> {
    let (id, secret) = client()?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| SIGN_IN)?;
    listener.set_nonblocking(true).map_err(|_| SIGN_IN)?;
    let redirect = format!(
        "http://127.0.0.1:{}",
        listener.local_addr().map_err(|_| SIGN_IN)?.port()
    );
    let verifier = BASE64URL_NOPAD.encode(&crypto::random::<32>()?);
    let challenge = BASE64URL_NOPAD.encode(&Sha256::digest(verifier.as_bytes()));
    let state = BASE64URL_NOPAD.encode(&crypto::random::<16>()?);
    let url = Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        [
            ("client_id", id),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ],
    )
    .map_err(|_| SIGN_IN)?;
    open_browser(url.as_str());

    let deadline = Instant::now() + Duration::from_secs(120);
    let code = loop {
        if Instant::now() > deadline {
            return Err("Google sign-in timed out");
        }
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        if BufReader::new(&stream).read_line(&mut line).is_err() {
            continue;
        }
        let code = redirect_code(&line, &state);
        let body = page(code.is_some());
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; img-src data:; style-src 'unsafe-inline'\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        if let Some(code) = code {
            break code;
        }
    };
    let reply = token(&[
        ("client_id", id),
        ("client_secret", secret),
        ("code", &code),
        ("code_verifier", &verifier),
        ("grant_type", "authorization_code"),
        ("redirect_uri", &redirect),
    ])?;
    // The user can untick the Drive permission on Google's screen.
    if !reply["scope"].as_str().is_some_and(|s| s.contains(SCOPE)) {
        return Err("Allow Banua to use its Drive app data, then sign in again.");
    }
    Ok(Zeroizing::new(
        reply["refresh_token"].as_str().ok_or(SIGN_IN)?.into(),
    ))
}

pub struct Drive {
    agent: ureq::Agent,
    auth: Zeroizing<String>,
}
impl Drive {
    pub fn open(refresh_token: &str) -> Reply<Self> {
        let (id, secret) = client()?;
        let reply = token(&[
            ("client_id", id),
            ("client_secret", secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ])?;
        let access = reply["access_token"].as_str().ok_or(SIGN_IN)?;
        Ok(Self {
            agent: agent(),
            auth: Zeroizing::new(format!("Bearer {access}")),
        })
    }

    fn get(&self, url: &str) -> Reply<Vec<u8>> {
        self.agent
            .get(url)
            .header("Authorization", self.auth.as_str())
            .call()
            .map_err(|_| OFFLINE)?
            .body_mut()
            .with_config()
            .limit(MAX)
            .read_to_vec()
            .map_err(|_| OFFLINE)
    }

    /// The stored file's ID and bytes, if there is one.
    pub fn download(&self) -> Reply<Option<(String, Vec<u8>)>> {
        let list = Url::parse_with_params(
            FILES,
            [
                ("spaces", "appDataFolder"),
                ("q", &format!("name='{NAME}'")),
                ("orderBy", "modifiedTime desc"),
                ("fields", "files(id)"),
            ],
        )
        .map_err(|_| OFFLINE)?;
        let list: serde_json::Value =
            serde_json::from_slice(&self.get(list.as_str())?).map_err(|_| OFFLINE)?;
        let Some(id) = list["files"][0]["id"].as_str() else {
            return Ok(None);
        };
        let bytes = self.get(&format!("{FILES}/{id}?alt=media"))?;
        Ok(Some((id.into(), bytes)))
    }

    pub fn upload(&self, id: Option<&str>, bytes: &[u8]) -> Reply<()> {
        let sent = match id {
            Some(id) => self
                .agent
                .patch(format!("{UPLOAD}/{id}?uploadType=media"))
                .header("Authorization", self.auth.as_str())
                .header("Content-Type", "application/octet-stream")
                .send(bytes),
            None => {
                let edge = format!(
                    "banua{}",
                    data_encoding::HEXLOWER.encode(&crypto::random::<16>()?)
                );
                let mut body = format!(
                    "--{edge}\r\nContent-Type: application/json\r\n\r\n{{\"name\":\"{NAME}\",\"parents\":[\"appDataFolder\"]}}\r\n--{edge}\r\nContent-Type: application/octet-stream\r\n\r\n"
                )
                .into_bytes();
                body.extend_from_slice(bytes);
                body.extend_from_slice(format!("\r\n--{edge}--").as_bytes());
                self.agent
                    .post(format!("{UPLOAD}?uploadType=multipart"))
                    .header("Authorization", self.auth.as_str())
                    .header(
                        "Content-Type",
                        format!("multipart/related; boundary={edge}"),
                    )
                    .send(&body[..])
            }
        };
        sent.map(|_| ()).map_err(|_| OFFLINE)
    }
}

#[test]
fn redirect_needs_matching_state() {
    assert_eq!(
        redirect_code("GET /?state=abc&code=4%2Fxy HTTP/1.1", "abc").as_deref(),
        Some("4/xy")
    );
    assert!(redirect_code("GET /?state=zzz&code=1 HTTP/1.1", "abc").is_none());
    assert!(redirect_code("GET /favicon.ico HTTP/1.1", "abc").is_none());
}
