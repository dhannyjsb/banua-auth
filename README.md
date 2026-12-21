# Banua Authenticator

Offline-first two-factor authenticator (TOTP and HOTP) for Windows, written in Rust with a [Slint](https://slint.dev) interface. Your accounts stay in an encrypted vault on your PC. Cloud sync, telemetry and update checks are optional.

<img src="docs/help/accounts.png" width="320" alt="Account list">

User guide with screenshots (Indonesian): [HELP.md](HELP.md).

## Features

- TOTP and HOTP with SHA1, SHA256 and SHA512, 6 or 8 digits.
- Import from `otpauth://` links, Google Authenticator export QR codes, QR images, the clipboard or the webcam.
- Quick Authenticator popup on a global shortcut (Ctrl+Shift+O by default).
- Master password or Windows-only protection, with optional PIN unlock.
- Encrypted `.banuaauth` backups.
- Optional Google Drive sync, end-to-end encrypted.
- Tray icon, start at sign-in, light and dark themes.
- Signed automatic updates from GitHub releases.

## Install

Download `BanuaAuthenticator-<version>-setup.exe` from [Releases](https://github.com/dhannyjsb/banua-auth/releases). It installs for the current user without administrator rights. Uninstalling keeps the vault in `%LOCALAPPDATA%\app.banua.authenticator`.

The installer is not code signed yet, so Windows SmartScreen may warn on first run.

## Build

Requires Windows x64, the MSVC C++ build tools with the Windows SDK, and Rust 1.95 or newer.

```powershell
cargo run                  # development build
cargo test                 # tests
.\scripts\release.ps1      # release\: exe, installer and checksums
```

The installer needs Inno Setup 6 (`winget install JRSoftware.InnoSetup`). Debug builds accept `BANUA_DATA_DIR` to use a throwaway data folder.

## Security

- Each account is encrypted with AES-256-GCM under a random vault key, with the record ID as associated data.
- The vault key is wrapped by Windows DPAPI; in password mode Argon2id of the master password is also required.
- Backups and synced copies use Argon2id and AES-256-GCM and do not depend on DPAPI.
- The vault locks on the lock button, minimize, Windows session changes, sleep and five minutes without input.
- IDs, sort positions and record sizes are not hidden. The password and protection mode cannot be changed or recovered.
- Without a master password, anyone using your signed-in Windows session can open the vault.

This project has not had an independent security audit. Please report vulnerabilities privately through **Security → Report a vulnerability** on GitHub.

## Google sync (optional)

With sync on, the vault is encrypted with your sync password and kept in the hidden app folder of your Google Drive. It syncs after unlocking and after each change. Order changes are not synced.

To enable it in your own build:

1. In [Google Cloud Console](https://console.cloud.google.com/), create a project and enable **Google Drive API**.
2. Under **Google Auth Platform**, set up the consent screen (External), add the scope `drive.appdata`, then publish the app. In testing mode the sign-in expires after 7 days.
3. Under **Clients**, create a **Desktop app** client and download its JSON.
4. Save it as `google_client.json` in the repository root and build again. It is ignored by git.

## Telemetry (optional)

Off by default; users turn it on in **Settings → Updates**. It sends a random install id, the app version, the OS, an event at each start, and the file and line of any crash to a self-hosted [Banua Telemetry](https://github.com/dhannyjsb/banua-telemetry) server. It never sends account data. Turning it off deletes the install id.

To enable it in your own build, save `{"url": "https://telemetry.example.com", "key": "PROJECT_KEY"}` as `telemetry.json` in the repository root and build again. It is ignored by git. Builds without it have no telemetry and do not show the setting.

## Releases

The app checks the latest GitHub release at start and from **Settings → Updates**. It installs an update only if `-setup.exe.sig` is a valid Ed25519 signature, by the key built into `src/update.rs`, over that installer and its version.

Create the signing key once with `cargo run --bin banua-sign keygen`; it is saved to `%APPDATA%\Banua\update-signing.key`. Back it up and never commit it: without it no further update is accepted, and anyone holding it can ship software to every user. Forks must put their own public key in `src/update.rs`.

To release, raise `version` in Cargo.toml, run `scripts\release.ps1`, then:

```powershell
gh release create v0.3.0 release\BanuaAuthenticator-0.3.0-setup.exe release\BanuaAuthenticator-0.3.0-setup.exe.sig release\SHA256SUMS.txt
```

## Project layout

| Path | Contents |
| --- | --- |
| src/ | Vault, encryption, OTP engine, import, backup, sync, update and Windows integration |
| src/bin/banua-sign.rs | Update signing tool |
| ui/ | Slint screens, controls, logo and icons |
| icons/ | Application icon |
| scripts/ | Release build and installer script |
| docs/help/ | Screenshots for HELP.md |

## Roadmap

- Code signing.
- Changing the vault password.

## License

[MIT](LICENSE). UI icons are from [Lucide](https://lucide.dev) (ISC).

Built with [Slint](https://slint.dev), used under the [Slint Royalty-free Desktop, Mobile, and Web Applications License](https://slint.dev/terms-and-conditions#royalty-free).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg)](https://slint.dev)
