# Development notes

## Phase 1 plan and architecture

The workspace started empty. Target Windows x64 with MSVC and WebView2. Node 22.23 satisfies Vite 7 and React plugin 4 peer requirements. Rust 1.95 supports Tauri 2. Use npm and Cargo lockfiles to reproduce the resolved versions.

1. Set up a 480 × 720 Tauri 2 shell with React 19, TypeScript, Tailwind 4 and local shadcn/ui components. Bundle Lucide icons locally.
2. Initialize SQLite through bundled rusqlite in the per-user local application directory. Run versioned migrations transactionally before presenting the window. Reject newer schemas.
3. Implement the Rust engine using RustCrypto HMAC 0.12 with SHA-1 and SHA-2 0.10, data-encoding for canonical Base32 and zeroize for decoded keys. Test against RFC 6238 Appendix B and RFC 4226 Appendix D.
4. Connect the presentation layer to a read-only command returning codes and timing for public RFC fixtures. Verify with formatting, linting, tests, type checking and builds.

## Phase 2 design

1. Migrate v1 to v2 without overwriting accounts. Use first-run setup to select DPAPI alone or a master password. Store only the DPAPI envelope, KDF salt and versioned metadata alongside encrypted records.
2. Use Argon2id v1.3 (64 MiB, three passes, four lanes) as required input to the DPAPI entropy parameter in password mode. Authenticate each AES-256-GCM record against its immutable ID. Exercise the path with the three public fixtures.
3. Enforce lock state in Rust for every code request. Invalidate pending unlocks on minimize, Windows session changes and explicit lock. Expire the session after five minutes of inactivity.
4. Add setup and lock views, synthetic integration tests and Windows build checks. Keep import and account management deferred.

### Phase 2 verification

Ten Rust tests cover the engine, migration, encryption, record binding, corrupted ciphertext, duplicate nonces, current-user DPAPI, wrong or missing password, removed salt, canceled unlock and simulated idle timeout. Run cargo test --locked from src-tauri on Windows.

An isolated desktop profile exercised first-run setup, manual lock, wrong and correct passwords, simulated WM_WTSSESSION_CHANGE and minimize/restore. Locked OTP requests failed. All three rows had distinct nonces. A byte search of the test database found neither the synthetic password nor the raw RFC key. This check does not cover RAM or crash dumps.

## Phase 3 plan

1. Extend the SQLite schema without changing existing vault envelopes. Encrypt personal account metadata and key material together under the existing account ID binding. Keep public fixtures separate in the UI.
2. Validate manual Base32, otpauth and protobuf migration inputs locally in Rust. Decode QR images with bounded dimensions. Keep previews in the unlocked session and release them on cancel or lock. Recheck duplicates in a write transaction before confirmation.
3. Add account management, atomic HOTP advancement, search and clipboard cleanup. Test with synthetic data in an isolated profile.

## Using Phase 3

1. Unlock, choose **Add**, then select a PNG/JPEG image, Clipboard, camera, authenticator URI or Manual key. The camera captures one frame per click. Stop it before switching tasks. No external decoding service is used.
2. For Google Authenticator, export a synthetic test account on your phone. Read one QR at a time. All parts of one version 1 batch must be present. The order does not matter. Review labels and settings before choosing Import. Identical keys are skipped regardless of account name. If the duplicate set changes, restart the preview.
3. Use the star and filter to find favorites. Edit labels, category, initials or emoji with the pencil. Move up and down change the overall order. Click a code to copy. For HOTP, choose Next once after using the current code. Copying does not advance it. Two independent HOTP devices can lose synchronization.
4. Settings controls the clipboard timeout (default 15 seconds) and optional RFC examples. Cleanup checks both clipboard sequence and value. Windows is asked to exclude copies from monitoring. Clipboard managers, imported QR images and pasted keys remain outside the cleanup guarantee.

The vault limit is 1,000 personal entries. Supported inputs include 10 to 512 decoded key bytes, SHA1/256/512, 6 or 8 digits and periods of 1 to 3,600 seconds. HOTP counters use nonnegative signed 64-bit values. Migration exports use the 30 second TOTP default. The decoder accepts up to 64 parts, 100 entries per part and one QR per image. PNG and JPEG files must fit 10 MiB and 4096 pixels per dimension. Invalid data cancels that part. Canceling or locking discards staged data. No existing account is overwritten.

### Phase 3 verification

17 Rust tests passed, including both image formats, multipart migration, stale confirmations, HOTP persistence, clipboard comparison logic and schema upgrades. Windows desktop checks used an isolated profile, a manual test key and independently encoded synthetic Google migration data. The build, TypeScript, Clippy, formatting and dependency audits passed locally. Physical webcam, live system clipboard behavior, native file selection, real Google exports and signed releases remain unverified. Keep original authenticators and recovery codes. A vault tied to the Windows profile is not a portable backup.

## Phase 4 plan

1. Register Tauri 2 single-instance and global-shortcut plugins in Rust. Persist the selected shortcut in SQLite and retain the previous binding on conflicts.
2. Create the compact quick window on demand. Reuse an open session or authenticate with a popup-only key. Clear that key on dismissal without interfering with the timed OTP clipboard cleanup.
3. Offer opt-in Windows startup using a fixed per-user Run value pointing to the current executable. Start locked in the tray. Keep startup off by default. Only an explicit choice in a standalone build changes the per-user Run value.
4. Verify keyboard behavior, second launches, shortcut conflicts and lock isolation with a separate Windows test profile.

### Using Quick Authenticator

After creating a vault, press Ctrl+Shift+O or choose Quick Authenticator from the tray. Before setup, the shortcut opens the main window. Search by account, issuer or category. Favorites appear first. Use Up and Down to select a row, then Enter or a click to copy and dismiss. Escape and loss of focus also dismiss the popup. HOTP advancement stays in the main window.

An existing unlocked main session is shared with the popup. Otherwise, authentication opens only a temporary session for the popup. Dismissal drops that key and invalidates pending popup authentication. The clipboard timer continues after successful copy. Minimizing the main window, Windows session changes and inactivity still lock the vault.

Settings accepts Ctrl+Shift, Ctrl+Alt or Alt+Shift with A through Z. If registration fails, the previous shortcut remains. The tray menu also works when another application owns the shortcut. A second launch restores the main window.

Start in tray at sign-in is off by default. Open the standalone executable to enable it. Development mode requires a live Vite server and cannot run unattended at sign-in. The setting registers the quoted executable path and --startup under the current Windows user's Run key. Disable it before moving the executable. Windows startup controls can override the setting.

### Phase 4 verification

19 Rust tests passed. Windows smoke tests in an isolated profile exercised hidden startup via --startup, a second launch, registration conflicts, a simulated WM_HOTKEY, password authentication, main-window isolation, search focus and filtering, arrow selection and Escape. The Enter test simulated a successful clipboard write in a separate test bundle to leave the user's clipboard untouched. Registration at actual sign-in and the physical global key chord still need confirmation.

The local dependency audit reported zero known vulnerabilities and maintenance warnings for zbus_names, zvariant and zvariant_derive in the Linux dependency graph. None appeared in the Windows MSVC x64 build tree.

## Phase 5 plan

1. Keep backups portable and independent from DPAPI. Use the existing Argon2id and AES-256-GCM libraries, a fresh salt and nonce, versioned authenticated header and a bounded protobuf payload containing only personal accounts.
2. Restrict native dialogs to the unlocked main window. Only write encrypted data through a temporary file in the destination directory. Publish without replacing existing files. Check the session again before publishing or staging a preview.
3. Validate every row, reuse duplicate detection and transactional confirmation, and generate new IDs and ciphertext for the destination vault.
4. Verify synthetic cross-vault restores, cancellation, wrong passwords, malformed backups, tampering and application builds. Prepare local Windows x64 artifacts without publishing them.

## Using Backup and restore

Before moving to another computer or reinstalling Windows:

1. Unlock, open Settings, choose **Backup & restore**, then **Backup**. Set a backup password of at least 12 characters and choose a new filename. Existing files are never replaced.
2. Copy the .banuaauth file off this computer, for example to a USB drive. Keep the password separate. It cannot be reset.
3. On the new system, install the app and create a vault. Its password and protection mode may differ from the old ones.
4. Open Settings, **Backup & restore**, **Restore**. Enter the backup password, choose the file, review the preview and confirm. Existing accounts stay unchanged and matching keys are skipped.

Compare a few codes before wiping the old system. A restored HOTP counter is the value at backup time and may need to be synchronized with the service. The file holds personal accounts only, not the vault password or app settings. Copying banua.sqlite3 is not a substitute because it is tied to the Windows profile.

### Phase 5 verification

23 Rust tests passed, including a restore into a second vault with a different key, duplicate skipping, wrong password, tampered and malformed files, and a fixed v1 file written by the Windows save dialog. Clippy, rustfmt, TypeScript and Prettier passed. SHA256SUMS.txt matches the files in release/windows-x64. A restore on a second computer or a fresh Windows install has not been performed. The installers are unsigned.
