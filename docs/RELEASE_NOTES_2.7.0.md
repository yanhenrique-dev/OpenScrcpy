## OpenScrcpy 2.7.0 — Complete audit hardening and scrcpy 5.2 support

This release applies the full line-by-line audit across the core, platform,
GPUI shell, locales, CI, packaging and documentation, and adds support for the
new scrcpy 5.2 desktop-mode eligibility option.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.7.0_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.7.0_macos-universal.dmg`, `OpenScrcpy_2.7.0_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.7.0_windows-x64-setup.exe`, `OpenScrcpy_2.7.0_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS 3.13.0 installer and a portable
zip and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **scrcpy 5.2 support**:
  - Added the **Desktop mode** switch to the Desktop panel; it forwards
    `--vd-desktop-mode` so the virtual display is eligible for Android desktop
    mode (freeform windows and taskbar on Android 17+, API 37).
  - The option is persisted as `vdDesktopMode`, shown only when the installed
    scrcpy reports `--vd-desktop-mode` (scrcpy 5.2+), disabled on older Android
    devices, and stripped from the effective start config when unsupported.
  - The backend also drops the flag with a console warning on Android < 17 and
    starts desktop mode normally, matching scrcpy's own fallback behavior.
  - Capability detection covers the new `--vd-desktop-mode` help entry.
- **Session and process reliability**:
  - Replaced unsafe concurrent start/stop paths with explicit stopping-state
    reservations, start request generation guards, graceful stops with a 10 s
    deadline, and bounded/capped output readers that terminate child process
    groups on timeout.
  - Hardened single-instance locking (fail-closed lock file, private runtime
    directory, `0600` socket, read timeout), storage writes (lock + atomic
    fsync), private fallback directories and diagnostic credential redaction.
  - Hardened downloads and updater flows: bounded decompressed archive
    extraction, `create_new` staging/probe files, cleanup/rollback reporting,
    mountinfo-first AppImage discovery, non-overwriting fallback filenames and
    executable-bit preservation.
  - Improved wireless device handling (online verification after `adb connect`,
    validated Wi-Fi targets) and microphone lifecycle (explicit warning when
    RNNoise cannot be loaded through `pactl`, reliable default-source restore,
    deduplicated route polling and intact teardown).
- **GPUI shell and accessibility**:
  - Added request generations for downloads, session start/stop, pairing and
    Test Lab; stale async results can no longer overwrite newer state.
  - Improved accessibility with accessible static labels, combobox names/values,
    `AlertDialog` alerts, status regions, accessible microphone meter, and a
    keyboard-scrollable Test Lab report.
  - Added log filtering, selectable log lines, per-line copy, canonical severity
    handling and a responsive console header.
  - Fixed camera resolution controls, dynamic zoom bounds, microphone states on
    non-Linux systems, HID-only wireless labels, input validation for IP/pairing
    forms, visible external-link failures, onboarding download locking and
    indeterminate update progress.
  - Refined the About modal with the app icon, centered brand/version/actions, update loading state and a cleaner footer hierarchy.
  - Improved keyboard handling in device rows, focus restoration for the
    settings trigger, crash diagnostics, restart handling and runtime shutdown.
- **Localization, CI and packaging**:
  - Fixed all 8 locales (canonical log prefixes, Arabic bidi isolation,
    zh-CN/zh-TW onboarding and webcam strings, pt-BR/id/ru terminology,
    fragment punctuation), keeping key/placeholder parity (545 keys).
  - Release workflow now requires an existing tag under `refs/tags/` that is an
    ancestor of `main`, pins NSIS 3.13.0, refuses to overwrite an existing
    release or move `latest`, and pins the AppImage runtime to an immutable
    checksummed release.
  - AppImage packaging excludes host graphics/display libraries and fails on
    unresolved `not found` dependencies; macOS jobs use the available Intel
    hosted runner for reliable universal builds.
  - Adopted the MITNC-1.0 license with third-party notices preserved, and
    removed unused crate dependencies.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **287 tests** (159 core + 62 platform
  [50 unit + 1 device-tools + 7 mock-binary + 4 wireless-connect] + 66 GPUI)
- `cargo build --release --locked -p openscrcpy-gpui`
- `scripts/package-appimage.sh` smoke build with pinned runtime checksum
- `cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings`
- CI matrix: Linux, Windows and macOS (`macos-15-intel`)
