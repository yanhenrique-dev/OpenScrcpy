## OpenScrcpy 2.3.0 — Native GPUI builds for Linux, macOS and Windows

Cross-platform release of the native Rust/GPUI shell, plus the reliability,
logging and capability-detection fixes since v2.2.3.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.3.0_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.3.0_macos-universal.dmg`, `OpenScrcpy_2.3.0_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.3.0_windows-x64-setup.exe`, `OpenScrcpy_2.3.0_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS installer and a portable zip
and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Cross-platform GPUI builds**: `GPUI CI` and the release workflow now build
  and test on Linux, macOS and Windows. Added `scripts/package-macos.sh`
  (universal app/zip/dmg) and `scripts/package-windows.sh` (zip + NSIS
  installer), plus a unified multi-platform publish job with combined
  `SHA256SUMS.txt`.
- **Scrcpy capability parsing fix**: optional-argument help options such as
  `--new-display[=[<width>x<height>][/<dpi>]]` are parsed correctly, so Desktop
  mode is no longer falsely reported as “not supported by this scrcpy version”.
- **Cleaner, localized logs**: harmless SDL/xkbcommon Compose warnings and the
  adb server push line are filtered; session/microphone/device messages follow
  the active UI locale; USB→Wi-Fi handoff is logged as an expected transition
  without a false disconnect warning/notification; routine meter chatter is
  hidden.
- **Animated theme switch**: the settings color mode control now uses a native
  GPUI port of the Uiverse switch by mamyapro123 (MIT) — light/dark sun-moon
  transition, clouds, stars, meteors, aurora, comets and sketchy outline scaled
  to the compact toolbar size — while keeping the System mode button available.
- **Cross-platform fixes**: Windows/macOS compilation warnings and unsafe
  blocks, non-Linux microphone routing fallback, macOS Unix-socket path length
  handling, canonical custom binary paths, and platform-correct tests.
- **README and docs reorganized** for the native GPUI app with updated
  screenshots, platform download table, minimum Android versions, build/test
  commands and security notes.

### Notes and current platform limits

- Linux remains the most complete platform: tray/background mode, global
  recenter shortcut, virtual microphone routing and signed in-app AppImage
  updates.
- Windows and macOS provide the full capture/control UI and process/device
  orchestration; tray, virtual microphone and automatic in-app replacement are
  Linux-only for now.
- No platform code-signing certificate is configured for macOS notarization or
  Windows Authenticode yet.

### Validation

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace` — **209 tests** (127 core + 39 platform + 43 GPUI)
- `npm run lint`, `npm test` (**209 tests**), `npm run check:locales`
- `GPUI CI` Linux, Windows and macOS jobs + multi-platform `GPUI Release CI`
