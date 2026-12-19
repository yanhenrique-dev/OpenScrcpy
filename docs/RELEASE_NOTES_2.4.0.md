## OpenScrcpy 2.4.0 — GPUI Kit 1.0, Rust-only tree and audit fixes

Stable GPUI Kit 1.0 migration with the official GPUI 0.3 backend, the removal
of the legacy TypeScript/Tauri tree and a broad reliability/security audit
pass since v2.3.0.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.4.0_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.4.0_macos-universal.dmg`, `OpenScrcpy_2.4.0_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.4.0_windows-x64-setup.exe`, `OpenScrcpy_2.4.0_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS installer and a portable zip
and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **GPUI Kit 1.0.0 / official GPUI 0.3.0**: migrated from the GPUI Kit 0.10
  snapshots to stable GPUI Kit 1.0.0, switched to the official GPUI 0.3 backend,
  adapted the asynchronous `open_window` startup path, and raised the minimum
  Rust version to 1.100.
- **Rust-only repository**: removed the remaining legacy Tauri 2 + Svelte 5 +
  TypeScript application, Vite/Node toolchain, Nix files and legacy release
  workflow; locales in `crates/openscrcpy-core/locales/` are the source of truth.
- **Updater reliability**: release checks now have generation guards,
  deduplication, retry handling and 6-hour interval; Linux installation is
  cancellable with bounded progress and atomic replacement; macOS/Windows open
  direct downloads for the matching release asset; release notes are cleaned
  for display.
- **Security and lifecycle audit fixes**: archive downloads reject symlinks,
  special files, traversal and unexpected entries and validate the installed
  tree; session stop/replacement teardown avoids stale PID signaling, leaves no
  KWin scripts behind and publishes terminal status on cancellation; dialog
  click-through, pairing modal state, update-cancel races, capability-probe
  generation races and the update progress bar were fixed; window positions are
  bounded and validated.
- **UI and microphone improvements**: Pure HID hides ignored behavior controls,
  mode-specific settings are stripped from effective config, background colors
  are normalized, camera FPS/zoom and mic codec capability checks match the
  effective config, the mic level meter uses 20 ms low-latency fragments, and
  logging keeps level colors across locales.
- **Dependencies and CI**: `sha2` 0.11, `windows` 0.62, `libloading` 0.8 and
  artifact actions updated; Rust dependency audit restored; Linux AppImage
  packaging exercised in CI; AppImage type2 runtime is checksum-pinned;
  minisign2 keys are rejected in favor of legacy Ed25519 (`minisign -G -E`);
  tag workflow targets the merged commit.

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

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **232 tests** (132 core + 54 GPUI +
  42 platform unit + 4 mock-binary integration)
- `cargo build --locked -p openscrcpy-gpui` and Xvfb runtime smoke test
- `GPUI CI` Linux, Windows and macOS jobs + multi-platform `GPUI Release CI`
