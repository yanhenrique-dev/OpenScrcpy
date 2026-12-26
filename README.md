<div align="center">

<img src="icon.png" width="128" height="128" alt="OpenScrcpy Icon">

# OpenScrcpy

**Control your Android device from a native desktop app. Mirror the screen, use the phone as a webcam, open a virtual display, or route its microphone.**

[![GPUI CI](https://github.com/yanhenrique-dev/OpenScrcpy/actions/workflows/gpui-ci.yml/badge.svg)](https://github.com/yanhenrique-dev/OpenScrcpy/actions/workflows/gpui-ci.yml)
[![Latest release](https://img.shields.io/github/v/release/yanhenrique-dev/OpenScrcpy?sort=semver)](https://github.com/yanhenrique-dev/OpenScrcpy/releases/latest)
[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](https://github.com/the-shop/mitnc/blob/main/LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey)](#installation)

`Linux x86_64` · `macOS universal` · `Windows x64` · `Rust + GPUI` · `scrcpy/adb`

[![Donate on Liberapay](https://img.shields.io/liberapay/goal/mryofc.svg?logo=liberapay)](https://pt.liberapay.com/mryofc/)

</div>

---

## Screenshots

| Light | Dark |
| ----- | ---- |
| ![OpenScrcpy main window in light mode](docs/screenshots/main-light.png) | ![OpenScrcpy main window in dark mode](docs/screenshots/main-dark.png) |

---

## Features

- **Four capture modes** — screen mirroring, camera/webcam, virtual display (Desktop), and audio-only Microphone bridge.
- **Device-aware options** — before connecting, OpenScrcpy probes the selected phone's Android SDK/release, declared encoders and cameras (fingers, resolutions, frame rates, zoom range). Impossible modes and obsolete options are disabled with a visible reason and stripped from the effective start config; preferences are preserved when switching phones or scrcpy builds. Desktop mode eligibility (`--vd-desktop-mode`, Android 17+ / scrcpy 5.2+) is exposed only when supported.
- **Webcam + virtual microphone (Linux)** — route the camera session's phone mic into a selectable PipeWire/PulseAudio input for OBS or Discord, with optional RNNoise filtering.
- **Mirror audio control** — choose device output, media playback, microphone, voice-call, or voice-performance audio; playback capture and keep-playing duplicate are gated to Android 13+.
- **Precision input over HID/OTG** — hardware keyboard and mouse modes, including a pure-HID control-only mode (USB OTG or wireless UHID) with the extra flags filtered per transport.
- **Wireless pairing with history** — pair Android 11+ devices over Wi-Fi, reconnect from history, and switch a USB connection to Wi-Fi with a clear USB→Wi-Fi handoff (no false disconnect error/notification).
- **One-click core setup and signed updates** — downloads and verifies `adb`/`scrcpy` (SHA-256 checksums), checks for engine and app updates on launch and every 6 hours, shows cancellable update progress, verifies the embedded Minisign signature/version and atomically replaces the Linux AppImage; macOS and Windows offer a direct download for the matching release package.
- **Capability-aware rendering** — graphics driver selection filtered by scrcpy support and host OS.
- **Clean system console** — localized session/device/microphone logs with canonical severity prefixes, harmless SDL/xkbcommon/adb noise filtered out, selectable log lines with filter and per-line copy, full copy, diagnostic report export, and a restricted command input for `adb`/`scrcpy` commands.
- **Files by drag and drop** — drop an APK to install it or push any file to `/sdcard/Download/`.
- **Background and notifications** — minimize to the system tray on Linux, keep sessions alive, and receive native notifications for device events, session endings and updates.
- **Test Lab** — header flask button with ADB developer tools for the active device: display/accessibility toggles, font and display scaling, radios, navigation keys, ASCII text input, deep links, screenshots, emulator console actions (network profiles, rotation, GPS, battery/charging, fingerprint, call/SMS, snapshots) and a TalkBack/48 dp accessibility audit with copyable report.
- **Eight locales with RTL support** — English, Português (Brasil), Français, Русский, 简体中文, 繁體中文, Bahasa Indonesia, and العربية.
- **Classic compact GPUI interface** — keyboard shortcuts, focus-trapped modals, accessible controls and a settings popover for theme, engine, language and about, with inline update status and downloads inside About.

---

## Android version support

The app enforces the same version floors as the scrcpy server and explains each disabled option in the UI:

| Feature | Minimum Android |
| --- | --- |
| Screen mirroring | Android 5.0 (API 21) |
| Virtual display / Desktop mode | Android 10 (API 29) |
| Audio forwarding / Microphone bridge | Android 11 (API 30) |
| Camera mode | Android 12 (API 31) |
| Playback audio capture / `--audio-dup` | Android 13 (API 33) |
| Eligible desktop mode (`--vd-desktop-mode`) | Android 17 (API 37) |

Wireless debugging also requires Android 11+.

---

## Requirements

- **Linux x86_64**, **macOS 11+** (universal Intel/Apple Silicon) or **Windows 10/11 x64**.
- **Android device** with **USB debugging** enabled; **Wireless debugging** for Wi-Fi pairing.
- **`adb` and `scrcpy`** — OpenScrcpy downloads verified builds for you, or you can select a custom folder in Settings.
- Optional host tools: `xdotool` for window position tracking on Linux X11, `pactl`/`parec` for the microphone bridge and level meter on Linux audio, and a StatusNotifierItem host (KDE Plasma, or GNOME with an AppIndicator/KStatusNotifierItem extension) for the Linux tray icon. On KDE Plasma Wayland, window tracking uses KWin's scripting interface directly. Windows uses native Win32 window APIs and macOS uses System Events/Accessibility permissions.
- Platform notes: the Linux build is the most complete (tray/background mode, global recenter shortcut, virtual microphone and signed in-app AppImage updates). Windows and macOS builds provide the full capture/control UI, device orchestration and direct package downloads from the update dialog; tray, virtual microphone and automatic in-app replacement remain Linux-only for now.

---

## Installation

### Prebuilt releases

Download from [Releases](https://github.com/yanhenrique-dev/OpenScrcpy/releases):

| Platform | Assets | Notes |
| --- | --- | --- |
| **Linux x86_64** | `OpenScrcpy_<version>_amd64.AppImage`, `.AppImage.sig` | Minisign-signed and supported by in-app updates |
| **macOS 11+ universal** | `OpenScrcpy_<version>_macos-universal.dmg`, `.zip` | Ad-hoc signed, not notarized; Gatekeeper may warn on first open |
| **Windows 10/11 x64** | `OpenScrcpy_<version>_windows-x64-setup.exe`, `.zip` | Installer/portable build; unsigned, SmartScreen may warn |
| **All** | `SHA256SUMS.txt` | Verify downloaded artifacts |

Linux:

```bash
chmod +x OpenScrcpy_<version>_amd64.AppImage
./OpenScrcpy_<version>_amd64.AppImage
```

If your distribution does not provide FUSE 2 (for example, install `libfuse2` on Debian/Ubuntu), run `./OpenScrcpy_<version>_amd64.AppImage --appimage-extract-and-run`.

macOS: open the `.dmg`, drag **OpenScrcpy** to Applications, and allow it in **System Settings → Privacy & Security** if Gatekeeper blocks the first launch. If you use window-position memory/recenter, grant **Accessibility/Automation** permission for System Events.

Windows: run `OpenScrcpy_<version>_windows-x64-setup.exe` (per-user install with Start Menu/Desktop shortcuts) or extract the portable `.zip` and run `openscrcpy.exe`. If SmartScreen warns, choose **More info → Run anyway**.

The updater checks GitHub releases on launch and every 6 hours (and from **About → Check for Updates**) without overlapping requests. On Linux it downloads the signed AppImage with throttled progress and a Cancel action, verifies the version-bound Minisign signature and atomically replaces the AppImage before restarting automatically. On macOS and Windows the inline update card in **About** links directly to the matching `.dmg`/installer/`.zip` asset for manual installation.

### Build from source

Prerequisites:

- Rust 1.100+ (stable toolchain with `rustfmt` and `clippy`)
- Linux build dependencies:

```bash
sudo apt-get install -y \
  build-essential pkg-config libssl-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev \
  libx11-dev libvulkan-dev \
  libayatana-appindicator3-dev libasound2-dev \
  curl
```

Build and run the active native GPUI app:

```bash
cargo build --release --locked -p openscrcpy-gpui
./target/release/openscrcpy
```

Packaging requires a prebuilt release binary (the macOS script cleans and builds its own universal slices):

```bash
cargo build --release --locked -p openscrcpy-gpui
```

Packaging scripts (they write into `dist/`):

```bash
# Linux AppImage (requires curl to fetch checksum-pinned appimagetool/runtime)
bash scripts/package-appimage.sh
# macOS universal .app/.zip/.dmg (requires macOS with Xcode command line tools; builds its own slices)
bash scripts/package-macos.sh
# Windows .zip + NSIS installer (requires Windows/Git Bash, zip/7z or PowerShell, NSIS 3.13.0)
bash scripts/package-windows.sh
```

---

## Development

### Workspace layout

The repository is a Rust-only workspace: the native GPUI app and its shared crates do not use a webview, Node.js or TypeScript.

```text
Cargo.toml                     Rust workspace root
crates/
  openscrcpy-core/             UI-independent config, validation, capability, i18n (JSON locales) and session logic
  openscrcpy-platform/         adb/scrcpy processes, devices, audio/mic, tray, window, updater
  openscrcpy-gpui/             native GPUI shell (views, app state, theme, tests)
packaging/                     AppImage, macOS and Windows packaging assets + updater public key
scripts/                       AppImage/macOS/Windows packaging and signing scripts
docs/                          architecture, option audit, component audit, release docs
```

### Tests and checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace    # core + platform (mock adb/scrcpy) + GPUI headless tests
cargo build --release --locked -p openscrcpy-gpui
```

Locales live in `crates/openscrcpy-core/locales/*.json`; adding or changing a user-facing string requires updating all 8 JSON bundles (a core test verifies key and placeholder parity).

### UI refinement guidelines

Keep the classic compact layout and palette: prefer one-line rows, remove redundant chrome, and preserve capability gating, accessibility and tests.

### Documentation

- [GUIDE.md](GUIDE.md) — user walkthrough
- [docs/GPUI-MIGRATION.md](docs/GPUI-MIGRATION.md) — architecture and component migration status
- [docs/GPUI-OPTIONS-AUDIT.md](docs/GPUI-OPTIONS-AUDIT.md) — option-by-option audit and capability gating
- [docs/GPUI-COMPONENT-AUDIT.md](docs/GPUI-COMPONENT-AUDIT.md) — component-by-component audit and refinements
- [docs/RELEASING.md](docs/RELEASING.md) — release process and signing keys

### Updates and releases

Pushing a `vX.Y.Z` tag (or dispatching the workflow for an existing tag that is an ancestor of `main`) triggers `.github/workflows/gpui-release.yml`, which first validates the tag, then checks formatting/lints/tests/version consistency and builds the native GPUI app on Linux, macOS and Windows in parallel. The Linux AppImage is signed with the project Minisign key (version-bound trusted comment) and bundles a pinned `appimagetool` and immutable type2-runtime release; macOS is packaged as a universal `.dmg`/`.zip` and Windows as an x64 NSIS 3.13.0 installer/`.zip`. A final publish job collects every artifact, generates a unified `SHA256SUMS.txt` and creates a new GitHub release; it refuses to overwrite an existing release or force-move `latest`. `GPUI CI` runs the workspace test/lint/build matrix on all three platforms. The updater reads the GitHub releases API (with transient-failure retry and strict asset URL/filename matching), selects the Linux, macOS or Windows package for the host, verifies the version-bound Minisign signature on Linux and atomically replaces the AppImage.

The app version is defined once in `Cargo.toml` (`[workspace.package]`) and kept in sync in `Cargo.lock`; `scripts` and the release workflow read it from there. See [docs/RELEASING.md](docs/RELEASING.md) for the full process.

---

## Security

- External processes (`adb`, `scrcpy`, `pactl`, `adb`-backed helpers) are spawned with argument vectors, never shell interpolation.
- Every command argument is validated against allowlists/ranges in `openscrcpy-core`; custom binary paths must be absolute and existing directories are canonicalized.
- Downloaded `scrcpy` archives are verified against `SHA256SUMS.txt` and extracted with traversal/symlink protections.
- App updates require a valid Minisign signature bound to the release version; update assets must come from the official release download path with a filename matching the asset metadata.
- External URLs are restricted to an allowlist of HTTPS hosts with strict authority parsing.
- Diagnostic exports redact device serials, IP addresses (IPv4/IPv6) and personal paths.

Found a vulnerability? Read [SECURITY.md](SECURITY.md) — report it privately, never in a public issue.

## Contributing

Bug reports, feature requests and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a PR and follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

This project is licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](https://github.com/the-shop/mitnc) — see the [LICENSE](LICENSE) file for details. Third-party components keep their own licenses — see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
