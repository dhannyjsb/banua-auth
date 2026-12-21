# Banua Authenticator

Offline-first TOTP and HOTP authenticator for Windows x64, written in Rust with a [Slint](https://slint.dev) interface. Accounts are stored in an encrypted local vault and can be moved with a password protected backup.

User guide with screenshots (Indonesian): [HELP.md](HELP.md).

## Build and run

Install the MSVC C++ build tools with Windows SDK and stable x64 MSVC Rust 1.95 or newer.

```powershell
cargo run                  # development
cargo test                 # tests
.\scripts\release.ps1      # release\: exe, installer and checksums
```

The installer needs Inno Setup 6 (`winget install JRSoftware.InnoSetup`). It installs for the current user only, without administrator rights, and uninstalling keeps the vault.

Debug builds accept BANUA_DATA_DIR to use a throwaway data folder. Release builds always use %LOCALAPPDATA%\app.banua.authenticator\banua.sqlite3.

## Releases and updates

The app checks the latest GitHub release of dhannyjsb/banua-auth when it starts, and from **Settings → Updates**. It installs an update only if `-setup.exe.sig` is a valid Ed25519 signature, from the key built into `src/update.rs`, over that installer and its version.

The private key is `%APPDATA%\Banua\update-signing.key`, made once with `banua-sign keygen`. Back it up somewhere safe and never commit it: without it no further update is accepted, and anyone holding it can push software to every user.

To release: raise `version` in Cargo.toml, run `scripts\release.ps1`, then

```powershell
gh release create v0.3.0 release\BanuaAuthenticator-0.3.0-setup.exe release\BanuaAuthenticator-0.3.0-setup.exe.sig release\SHA256SUMS.txt
```

The repository must be public for the app to see releases.

## Google sync (optional)

The app works offline. With sync on, the vault is encrypted with your sync password (Argon2id, AES-256-GCM) and kept in the hidden app folder of your Google Drive. It syncs after unlocking and after each change.

To enable it in your own build:

1. In [Google Cloud Console](https://console.cloud.google.com/), create a project and enable **Google Drive API**.
2. Under **Google Auth Platform**, set up the consent screen (External), add the scope `drive.appdata`, then publish the app. In testing mode the sign-in expires after 7 days.
3. Under **Clients**, create a client of type **Desktop app** and download its JSON.
4. Save it as `google_client.json` in this folder and build again. It is ignored by git.

Keep a Gmail recovery code outside Banua, or losing access to Gmail also locks you out of the synced copy. Order changes are not synced.

## Telemetry (optional)

Off by default; users turn it on in **Settings → Updates**. It sends a random install id, the app version, the OS, an event at each start, and the file and line of any crash to a self-hosted [Banua Telemetry](https://github.com/dhannyjsb/banua-telemetry) server. It never sends account data. Turning it off deletes the install id.

To enable it in your own build, save `{"url": "https://telemetry.example.com", "key": "PROJECT_KEY"}` as `telemetry.json` in this folder and build again. It is ignored by git. Builds without it have no telemetry and do not show the setting.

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

- Code signing.
- Changing the vault password.
- Manual checks of clipboard cleanup, QR image and clipboard import, HOTP, Windows lock and sleep, idle timeout and sign-in startup.
- Slint royalty-free license attribution, required before distribution.

The earlier Tauri and React version is in the first git commit.
