<div align="center">

<img src="ui/logo/80.png" width="80" alt="Banua Authenticator logo">

# Banua Authenticator

**Offline two-factor authenticator for Windows.**<br>
Fast, private, and encrypted on your own PC.

[![Release](https://img.shields.io/github/v/release/dhannyjsb/banua-auth?label=release&color=5b4bd5)](https://github.com/dhannyjsb/banua-auth/releases/latest)
[![Downloads](https://img.shields.io/badge/installer%20downloads-10-5b4bd5)](https://github.com/dhannyjsb/banua-auth/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-5b4bd5)](LICENSE)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-1.95%2B-b7410e?logo=rust&logoColor=white)

[Download](https://github.com/dhannyjsb/banua-auth/releases/latest) ·
[User guide (Indonesian)](HELP.md) ·
[Build from source](#build-from-source)

<br>

<img src="docs/help/accounts.png" width="250" alt="Account list">&nbsp;&nbsp;
<img src="docs/help/quick.png" width="300" alt="Quick Authenticator popup">&nbsp;&nbsp;
<img src="docs/help/add.png" width="250" alt="Add accounts">

</div>

## Why Banua

Most authenticators live on your phone. Banua puts your codes one shortcut away on the desktop. It does that without an account, and without sending your secrets anywhere unless you choose to.

|                            |                                                                                                                     |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| 🔒 **Encrypted vault**     | AES-256-GCM per account. The key is protected by Windows DPAPI, plus an optional master password (Argon2id).        |
| ⚡ **Quick Authenticator** | Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd> anywhere, type, press <kbd>Enter</kbd>, and the code is copied. |
| 📷 **Easy import**         | `otpauth://` links, Google Authenticator export QR codes, QR images, the clipboard or your webcam.                  |
| 🔢 **TOTP and HOTP**       | SHA1, SHA256 and SHA512, with 6 or 8 digits.                                                                        |
| 💾 **Backups**             | Password-protected `.banuaauth` files that also work on another PC.                                                 |
| ☁️ **Google Drive sync**   | Optional and end-to-end encrypted, stored in the app's hidden Drive folder.                                         |
| 🧹 **Clipboard cleanup**   | Copied codes are cleared after 5 to 120 seconds.                                                                    |
| 🔄 **Signed updates**      | An update is installed only if its Ed25519 signature checks out.                                                    |

Other features: PIN unlock, auto-lock, a tray icon, start at sign-in, and light and dark themes.

## Install

1. Download **`BanuaAuthenticator-<version>-setup.exe`** from the [latest release](https://github.com/dhannyjsb/banua-auth/releases/latest).
2. Run it. It installs for your user only, so no administrator rights are needed.
3. Open Banua and choose a master password, or Windows-only protection.

> [!NOTE]
> The installer is not code signed yet, so Windows SmartScreen may show a warning. Choose **More info → Run anyway**.

Uninstalling keeps your vault in `%LOCALAPPDATA%\app.banua.authenticator`.

## Security

- Each account is encrypted with **AES-256-GCM** under a random vault key, with the record ID as associated data.
- The vault key is wrapped by **Windows DPAPI**. In password mode, **Argon2id** of the master password is also required.
- Backups and synced copies use Argon2id and AES-256-GCM, so they do not depend on DPAPI.
- The vault locks when you press the lock button, minimize the window, the Windows session changes or the PC sleeps, and after 5 minutes without input.

> [!WARNING]
>
> - The master password cannot be recovered or changed, so keep a backup.
> - Without a master password, anyone signed in to your Windows account can open the vault.
> - This project has not had an independent security audit.

To report a vulnerability, use **Security → Report a vulnerability** on GitHub rather than a public issue.

## Build from source

Requirements: Windows x64, the [MSVC C++ build tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the Windows SDK, and [Rust](https://rustup.rs) 1.95 or newer.

```powershell
git clone https://github.com/dhannyjsb/banua-auth
cd banua-auth
cargo run                  # development build
cargo test                 # run the tests
.\scripts\release.ps1      # exe, installer and checksums in release\
```

The installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`winget install JRSoftware.InnoSetup`). Debug builds accept `BANUA_DATA_DIR` to use a throwaway data folder.

<details>
<summary><b>Enable Google Drive sync in your build</b></summary>
<br>

1. In [Google Cloud Console](https://console.cloud.google.com/), create a project and enable **Google Drive API**.
2. Under **Google Auth Platform**, set up the consent screen (External) and add the scope `drive.appdata`. Then publish the app; in testing mode, sign-in expires after 7 days.
3. Under **Clients**, create a **Desktop app** client and download its JSON.
4. Save it as `google_client.json` in the repository root and build again. The file is ignored by git.

The order of accounts is not synced.

</details>

<details>
<summary><b>Enable telemetry in your build</b></summary>
<br>

Telemetry is off by default. Users turn it on in **Settings → Updates**. It sends the following to your own telemetry server:

- a random install ID
- the app version and the OS
- an event at each start
- the file and line of any crash

It never sends account data. Turning it off deletes the install ID.

To enable it, save the following as `telemetry.json` in the repository root and build again. The file is ignored by git, and builds without it don't show the setting.

```json
{ "url": "https://telemetry.example.com", "key": "PROJECT_KEY" }
```

</details>

<details>
<summary><b>Publish a release</b></summary>
<br>

The app checks the latest GitHub release when it starts and from **Settings → Updates**. It installs an update only if `-setup.exe.sig` is a valid Ed25519 signature over that installer and its version, made with the key built into `src/update.rs`.

1. Create the signing key once with `cargo run --bin banua-sign keygen`. It is saved to `%APPDATA%\Banua\update-signing.key`. Back it up and **never commit it**. Forks must put their own public key in `src/update.rs`.
2. Raise `version` in `Cargo.toml` and run `.\scripts\release.ps1`. To code sign the exe, installer and uninstaller, first set `$env:BANUA_SIGN_CERT` to the SHA1 thumbprint of a code signing certificate in your Windows certificate store.
3. Publish the release:

```powershell
gh release create v0.3.0 release\BanuaAuthenticator-0.3.0-setup.exe release\BanuaAuthenticator-0.3.0-setup.exe.sig release\SHA256SUMS.txt
```

4. Run `.\scripts\downloads.ps1` to refresh the installer download count in this README, then commit it.

</details>

### Project layout

| Path                    | Contents                                                                            |
| ----------------------- | ----------------------------------------------------------------------------------- |
| `src/`                  | Vault, encryption, OTP engine, import, backup, sync, update and Windows integration |
| `src/bin/banua-sign.rs` | Update signing tool                                                                 |
| `ui/`                   | Slint screens, controls, logo and icons                                             |
| `scripts/`              | Release build and installer script                                                  |
| `docs/help/`            | Screenshots for the user guide                                                      |

## Roadmap

- [ ] Code signing
- [ ] Changing the vault password

## License

Released under the [MIT License](LICENSE). The installer asks users to accept the [terms of use](TERMS.txt). UI icons are from [Lucide](https://lucide.dev) (ISC). Built with [Slint](https://slint.dev) under the [Slint Royalty-free License](https://slint.dev/terms-and-conditions#royalty-free).

<a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg" height="48" alt="Made with Slint"></a>
