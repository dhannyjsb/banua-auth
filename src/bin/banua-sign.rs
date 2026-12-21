//! Release signing for the auto updater.
//!   banua-sign keygen                      create the key and print its public half
//!   banua-sign sign <installer> <version>  write <installer>.sig
//! The private key lives in %APPDATA%\Banua\update-signing.key, outside the project.

#[path = "../signing.rs"]
mod signing;

use aes_gcm::aead::{rand_core::RngCore, OsRng};
use data_encoding::BASE64;
use ed25519_dalek::{Signer, SigningKey};
use std::{fs, path::PathBuf};

fn key_path() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").expect("APPDATA is not set"))
        .join("Banua")
        .join("update-signing.key")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = key_path();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["keygen"] => {
            assert!(!path.exists(), "{} already exists", path.display());
            let mut seed = [0u8; 32];
            OsRng.fill_bytes(&mut seed);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, BASE64.encode(&seed)).unwrap();
            let public = SigningKey::from_bytes(&seed).verifying_key();
            println!(
                "Saved {}. Back it up; losing it ends updates.",
                path.display()
            );
            println!("Public key: {}", BASE64.encode(public.as_bytes()));
        }
        ["sign", installer, version] => {
            let seed: [u8; 32] = BASE64
                .decode(
                    fs::read_to_string(&path)
                        .expect("no signing key")
                        .trim()
                        .as_bytes(),
                )
                .expect("damaged key")
                .try_into()
                .expect("damaged key");
            let bytes = fs::read(installer).unwrap();
            let signature = SigningKey::from_bytes(&seed).sign(&signing::message(version, &bytes));
            fs::write(
                format!("{installer}.sig"),
                BASE64.encode(&signature.to_bytes()),
            )
            .unwrap();
        }
        _ => eprintln!("usage: banua-sign keygen | banua-sign sign <installer> <version>"),
    }
}
