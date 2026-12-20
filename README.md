# Banua Authenticator

Offline TOTP and HOTP authenticator for Windows x64, written in Rust with a [Slint](https://slint.dev) interface. Accounts are stored in an encrypted local vault and can be moved with a password protected backup.

User guide with screenshots (Indonesian): [HELP.md](HELP.md).

## Build and run

Install the MSVC C++ build tools with Windows SDK and stable x64 MSVC Rust 1.95 or newer.

```powershell
cargo run                  # development
cargo test                 # tests
.\scripts\release.ps1      # release\banua-authenticator.exe and its checksum
```

Debug builds accept BANUA_DATA_DIR to use a throwaway data folder. Release builds always use %LOCALAPPDATA%\app.banua.authenticator\banua.sqlite3.

## Layout

| Path | Contents |
| --- | --- |
| src/ | Vault, encryption, OTP engine, import, backup and Windows integration |
| ui/ | Slint screens, controls and icons (Lucide, ISC license) |
| icons/ | Application icon |
| scripts/ | Release build |

## Security

Each account is encrypted with AES-256-GCM under a random vault key, with the record ID as associated data. The vault key is wrapped by Windows DPAPI, and in password mode Argon2id of the master password is required as well. IDs, sort positions and record sizes remain visible. Backups use Argon2id and AES-256-GCM and do not depend on DPAPI.

The vault locks on the lock button, minimize, Windows session changes, sleep and five minutes without input. The password and protection mode cannot be changed or recovered. Without a master password, anyone using your signed-in Windows session can open the vault. Copies in process memory, dumps and a compromised session cannot be ruled out. This is a development build that has not had an independent security audit.

## Not done

- Installer and code signing.
- Changing the vault password.
- Manual checks of clipboard cleanup, QR image and clipboard import, HOTP, Windows lock and sleep, idle timeout and sign-in startup.
- Slint royalty-free license attribution, required before distribution.

The earlier Tauri and React version is in the first git commit.
