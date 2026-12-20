## OpenScrcpy 2.6.0 — Test Lab and repository tooling

Adds a built-in **Test Lab** for ADB developer and emulator actions, plus
accessibility auditing and versioned Greptile review configuration.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.6.0_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.6.0_macos-universal.dmg`, `OpenScrcpy_2.6.0_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.6.0_windows-x64-setup.exe`, `OpenScrcpy_2.6.0_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS installer and a portable zip
and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Test Lab modal**: open it from the flask icon in the header. It targets the
  device selected in the sidebar, traps focus, closes with Escape or the
  backdrop, and is localized in all 8 locales (including RTL Arabic).
  - **Display & Debug**: dark mode, TalkBack, bold text, color inversion,
    disable animations, layout bounds, show taps, pointer location, airplane
    mode, Wi-Fi, mobile data, font scale and display scale/display density.
  - **Input & Capture**: Back/Home/Recents/hide-keyboard key events, ASCII text
    input (`input text`), deep links/URIs (`am start`), and screenshots saved to
    `Downloads/Android Captures`.
  - **Emulator**: for `emulator-*` devices only — network speed/delay profiles
    (full, LTE, HSPA, UMTS, EDGE, GPRS, GSM), rotation, GPS coordinates,
    battery level and charging state, fingerprint, incoming call, SMS, and AVD
    snapshot save/load via `adb emu`.
  - **Accessibility audit**: parses `uiautomator dump` XML into an approximate
    TalkBack traversal, converts bounds to dp and flags missing labels, NAF
    and touch targets below 48 × 48 dp, with a copyable report.
- **Core/platform split**: pure command builders, validators and XML/state
  parsers live in `openscrcpy-core::device_tools`; async `adb shell`,
  `adb emu` and `adb exec-out` execution lives in
  `openscrcpy-platform::device_tools`; state, messages and UI live in
  `openscrcpy-gpui`.
- **Repository tooling**: added versioned Greptile configuration under
  `.greptile/` (`config.json`, `rules.md`, `files.json`) with project-specific
  review rules, ignore patterns and context files.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **251 tests** (141 core + 59 GPUI +
  46 platform unit + 1 device-tools integration + 4 mock-binary integration)
- `cargo build --release --locked -p openscrcpy-gpui`
- Xvfb visual verification: Test Lab modal (Display, Input, Emulator and
  Accessibility tabs), audit report and Escape/backdrop dismissal
- `GPUI CI` Linux, Windows, macOS + multi-platform `GPUI Release CI`
