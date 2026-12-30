## OpenScrcpy 2.7.4 — Actionable error details, core hardening and config tooltips

This release adds real ADB failure details, actionable connection and pairing
errors, core safety fixes, missing configuration tooltips and dependency
security updates. It also reorganizes the README for new users.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.7.4_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.7.4_macos-universal.dmg`, `OpenScrcpy_2.7.4_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.7.4_windows-x64-setup.exe`, `OpenScrcpy_2.7.4_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS 3.13.0 installer and a portable
zip and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Dependency security updates**:
  - Updated `zbus` from 5.19.0 to 5.19.2 and from 6.6.0 to 6.10.0, and
    `zvariant` from 5.15.1 to 5.15.2. This resolves `RUSTSEC-2026-0724`,
    `RUSTSEC-2026-0740` and `RUSTSEC-2026-0741`.
  - Six unmaintained-crate warnings remain (`chrono`, `paste`, `ttf-parser`,
    `zbus_names`, `zvariant`, `zvariant_derive`); the current advisory entries
    provide no fixed upgrade.
- **README reorganized for new users**:
  - The README now follows the path of a new user: app overview, screenshots,
    features, Android version support, requirements, installation, build from
    source, development, documentation, security, contributing and license.
  - Installation uses consistent `###` subsections for Linux, macOS and Windows.
    Packaging scripts are documented in a list and long AppImage notes are
    collapsed in `<details>`.
  - Local image paths and relative links were verified against the repository,
    documented commands were checked against scripts, workflows and
    `CONTRIBUTING.md`, and em dashes were removed from the README.
- **ADB error details in discovery and APK installation**:
  - Device discovery (`get_devices`), Wi-Fi/mDNS discovery (`get_mdns_devices`)
    and APK installation (`install_apk`) now include the real failure detail,
    preferring `stderr`, then `stdout` and finally the exit code or signal
    fallback.
  - Successful APK installs preserve `stdout` or `stderr` output and fall back
    to `APK installed` when both are empty.
  - Added 11 integration tests in
    `crates/openscrcpy-platform/tests/adb_errors.rs` covering stderr, stdout,
    silent exit-code fallbacks and APK install success and failure paths.
- **Actionable, localized connection and pairing errors**:
  - Added a connection failure classifier for authentication, network, pairing
    code, protocol fault and generic failures.
  - The sidebar, pairing modal and console now show a localized summary, the
    actual ADB error and a localized hint for authentication, network, pairing
    and protocol-fault failures.
  - Invalid ADB address and pairing-code validations are localized. Pairing
    modal errors are cleared on edit, reopen, close, valid submit and success.
  - Added 9 locale keys across all 8 locales (538 keys with key and placeholder
    parity) and 8 new tests: 1 unit test for the classifier
    (`connection_failure_classifier_maps_raw_adb_messages`) and 7 headless GPUI
    tests.
- **Core robustness**:
  - `with_current_generation` now recovers a poisoned session generation lock
    instead of panicking, with a regression test that poisons the mutex.
  - Removed production `unwrap()` calls from `split_args`; the parser now keeps
    escaped quotes and unquoted escapes safe. Added 4 tests for escaped quotes,
    unquoted escapes, trailing backslashes and Windows/UNC paths.
- **Configuration tooltips and accessible help**:
  - Added tooltips and help labels for the bitrate slider (Mbps, 1 to 50),
    virtual display width and height (pixels and ratio lock) and the recording
    folder change button.
  - Reused the existing help button pattern with its tooltip delay and
    accessibility label, and changed the recording folder button separator in
    its accessibility label from an em dash to a colon.
  - Added 4 locale keys across all 8 locales (542 keys with key and placeholder
    parity) and 1 headless GPUI test.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --locked --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --locked --workspace` — **330 tests** (168 core +
  79 platform [56 unit + 11 adb_errors + 1 device-tools + 7 mock-binary +
  4 wireless-connect] + 83 GPUI)
- `cargo build --release --locked -p openscrcpy-gpui`
- `cargo audit --file Cargo.lock` — 0 vulnerabilities, 6 unmaintained-crate
  warnings
- `bash -n scripts/package-appimage.sh scripts/package-macos.sh scripts/package-windows.sh scripts/sign-appimage.sh`
- `bash scripts/package-appimage.sh` (AppImage packaging smoke for 2.7.4)
- CI matrix: Linux, Windows and macOS
