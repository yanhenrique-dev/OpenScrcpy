## OpenScrcpy 2.7.2 — Inline updates and full audit hardening

This release moves app updates into the About modal, removes the separate
manual-setup guide, and applies the complete follow-up audit across security,
session reliability, accessibility, localization, CI and packaging.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.7.2_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.7.2_macos-universal.dmg`, `OpenScrcpy_2.7.2_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.7.2_windows-x64-setup.exe`, `OpenScrcpy_2.7.2_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS 3.13.0 installer and a portable
zip and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Updates now live inside About**:
  - Removed the separate manual setup guide modal and its help trigger.
  - The About modal shows checking, available, up-to-date, failed-check,
    download progress, cancel, install-error and restarting states inline,
    without opening a separate update dialog.
  - Release notes use a compact Highlights preview with Markdown tables removed,
    bullet normalization (`*`/`+`), and a keyboard-scrollable notes area.
  - Focus moves between update actions and cancel/retry states and closing is
    blocked while installing or restarting.
  - Version transition is localized with RTL bidi isolation; version labels use
    consistent `v` casing.
- **Security and privacy hardening**:
  - Portable `scrcpy-bin` lookup validates private user-owned directories and
    regular binaries (rejecting symlinks and shared locations such as `/tmp`).
  - HTTP client enforces HTTPS and restricts redirects to trusted GitHub hosts;
    release asset/page allowlists validate parsed URLs.
  - Diagnostic redaction preserves URLs and trailing text; copied logs are
    redacted; crash reports and saved diagnostic reports use private `0600`
    files created with `create_new`.
  - Single-instance long-path socket fallback uses a private per-user directory;
    KWin scripts and tray icons validate runtime directories and write
    atomically; mDNS discovery is bounded, sanitized and deduplicated in O(n).
- **Session and platform reliability**:
  - Cancelling a session replacement now emits terminal status/audio-off/log
    events instead of leaving the UI stuck as running.
  - Stop waits for existing stopping markers; monitor releases the stopping
    marker before slow audio cleanup; sync `pactl`/KWin teardown has bounded
    timeouts.
  - Binary swaps check sessions, starting and stopping devices atomically;
    replacement generation bump is atomic; output readers abort on timeout;
    duplicate session registration releases its starting token.
  - Pure-HID mirror sessions no longer gate on audio or track window positions;
    `remember_window_position` is respected; camera zoom preserves sub-tenth
    values; getprop probes are labeled; empty audio-source capability sets stay
    permissive.
- **Accessibility, UI and localization**:
  - Added accessible text nodes for important status/title/error strings,
    corrected the device-row ARIA role, improved console prompt/border contrast,
    fixed French elision joining and duplicate accessible IDs.
  - Updated onboarding fallback instructions in all 8 locales to point to
    Settings → Select Folder; fixed Arabic bidi punctuation placement.
  - Removed 19 orphan locale keys and added the localized version-transition
    key (527 keys across all 8 locales with key/placeholder parity).
- **CI, release and documentation**:
  - Pinned Rust `1.100.0` via `rust-toolchain.toml` and workflows; added
    `--locked` to clippy/test/check invocations.
  - Hardened version-bump tagging (same-repo check, Cargo-only diff, annotated
    tag, no persisted checkout credentials); release publishing now requires
    `--verify-tag` and sets `latest` explicitly according to the highest tag.
  - Updated README, GUIDE, CONTRIBUTING, SECURITY, RELEASING and third-party
    notice scope for the current 2.7.x release process.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --locked --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --locked --workspace` — **304 tests** (163 core +
  68 platform [56 unit + 1 device-tools + 7 mock-binary + 4 wireless-connect] +
  73 GPUI)
- `cargo build --release --locked -p openscrcpy-gpui`
- `cargo check --locked -p openscrcpy-core -p openscrcpy-platform --target x86_64-pc-windows-gnu`
- CI matrix: Linux, Windows and macOS
