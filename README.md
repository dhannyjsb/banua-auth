# Banua Authenticator

Offline TOTP and HOTP authenticator for Windows x64, built with Tauri 2, Rust and React. Accounts are stored in an encrypted local vault and can be moved with a password protected backup.

- [HELP.md](HELP.md): user guide with screenshots (Indonesian).
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): design and verification notes for each phase.

## Run on Windows

Install the MSVC C++ build tools with Windows SDK, WebView2, stable x64 MSVC Rust and Node 22.23 or compatible. From PowerShell run

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

For an offline debug build with the frontend embedded, run

```powershell
npm.cmd run build
cargo build --manifest-path src-tauri/Cargo.toml --locked --features custom-protocol
.\src-tauri\target\debug\banua-authenticator.exe
```

A standalone browser has no Rust IPC and cannot generate codes. The app creates %LOCALAPPDATA%\app.banua.authenticator\banua.sqlite3. Vault protection, the shortcut and clipboard timeout persist. Appearance and example preferences reset on lock or exit.

To build the installers into release/windows-x64, run

```powershell
.\scripts\release.ps1
```

## Project layout

| Path | Contents |
| --- | --- |
| src/ | React interface |
| src-tauri/src/ | Rust vault, OTP engine, import, backup and Windows integration |
| scripts/ | Release build |
| docs/ | Development notes and guide images |

## Security boundary

Phase 3 stores personal entries separately from the public RFC examples. Each entry encrypts the key and metadata together with AES-256-GCM, a random nonce and a random record ID as associated data. IDs, sort positions, record sizes, counts and the public examples' labels remain visible. The webview handles typed credentials, manual keys, pasted URIs, camera frames and displayed OTPs. File and clipboard imports are read by Rust. No listing or preview command returns a secret key.

Use a unique test passphrase for development. Neither the password nor the mode can be changed or recovered yet. The default password option requires at least 12 characters and at most 1,024 UTF-8 bytes. With Windows-only mode, anyone using the signed-in Windows session can unlock the app. This is not a Windows Hello prompt.

Closing the app ends the session. The lock button, minimize, session notifications and suspend signal clear the active Rust key. Trusted interaction with the app refreshes the five-minute idle timer. Automatic code refresh does not. Lock invalidates pending unlocks. Setup may still commit its encrypted records if interrupted by lock. A new unlock is then required.

Rust uses secrecy and zeroize to limit key lifetimes. Copies in WebView2, IPC, OS memory, dumps and compromised sessions cannot be ruled out. The UI polls lock state every half second so displayed codes may briefly remain after backend lock. Do not use real accounts in this development build.

## Implementation checklist

- [x] Review demo data flows and update bundled SQLite for RUSTSEC-2026-0459. Verify lockfiles with npm audit and cargo audit locally. CI audit steps await a hosted run.
- [ ] Before real accounts, verify physical Windows lock and suspend, debug output, crash recovery, clipboard history and backups.

- [x] Phase 1 desktop shell, local assets, search, code visibility, session appearance and timing controls.
- [x] SQLite initialization and version checks, tested in memory and on a Windows launch.
- [x] Rust TOTP, Base32 validation, 18 RFC 6238 vectors and 10 RFC 4226 counter vectors. The counter primitive has no persistent HOTP account support yet.
- [x] Local formatting, Clippy, Rust tests, frontend type check, Vite build and embedded debug build. Windows smoke check covered live SHA-1, countdown changes and switching to eight digits.
- [ ] Run the new Windows checks workflow on GitHub. Verify keyboard navigation, themes and resizing across Windows display scales.
- [x] Phase 2 vault, password protection and Rust lock enforcement for encrypted test accounts.
- [x] Phase 3 account management, atomic HOTP updates, clipboard safeguards and migration batches. See verification limits in docs/DEVELOPMENT.md.
- [x] Phase 5 portable encrypted backup and restore.
- [ ] Vault password changes and recovery workflow.
- [x] Windows system tray. Minimize hides the window. Left-click the icon to restore it. Right-click for Open or Exit. Closing the window exits the app. Two minimize and restore cycles passed with simulated Windows messages. The context menu still needs manual verification.
- [x] Single instance, optional Windows sign-in launch, configurable global shortcut and Quick Authenticator.
- [ ] Physical sign-in and clipboard validation. Optional Windows Hello is deferred.
- [ ] Release hardening, signing, installers, checksums and distribution testing.
