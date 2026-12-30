<div align="center">

<img src="icon.png" width="128" height="128" alt="OpenScrcpy Icon">

# OpenScrcpy

OpenScrcpy is a native Rust desktop app for controlling Android devices through `adb` and `scrcpy`. It mirrors the screen, streams the phone camera as a webcam, opens a virtual display and routes the phone microphone to the computer.

[![GPUI CI](https://github.com/yanhenrique-dev/OpenScrcpy/actions/workflows/gpui-ci.yml/badge.svg)](https://github.com/yanhenrique-dev/OpenScrcpy/actions/workflows/gpui-ci.yml)
[![Latest release](https://img.shields.io/github/v/release/yanhenrique-dev/OpenScrcpy?sort=semver)](https://github.com/yanhenrique-dev/OpenScrcpy/releases/latest)
[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](https://github.com/the-shop/mitnc/blob/main/LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey)](#installation)

`Linux x86_64` · `macOS universal` · `Windows x64` · `Rust + GPUI` · `scrcpy/adb`

[![Donate on Liberapay](https://img.shields.io/liberapay/goal/mryofc.svg?logo=liberapay)](https://pt.liberapay.com/mryofc/)

</div>

## Screenshots

| Light | Dark |
| --- | --- |
| ![OpenScrcpy main window in light mode](docs/screenshots/main-light.png) | ![OpenScrcpy main window in dark mode](docs/screenshots/main-dark.png) |

## Features

- **Capture modes**: screen mirroring, camera/webcam, virtual display (Desktop) and audio-only Microphone bridge. Desktop includes Flex Display, background color, Keep Active and eligible Desktop mode (`--vd-desktop-mode`, requires scrcpy 5.2+) controls.
- **Device-aware options**: before connecting, OpenScrcpy probes the selected device's Android SDK/release, declared encoders and cameras (ids, facing, sensor sizes, frame rates, zoom range). Unsupported modes and options are disabled with a visible reason and stripped from the effective start config; persisted preferences are kept across devices and scrcpy builds.
- **Wireless pairing**: pair devices over Wi-Fi, reconnect from history and switch a USB connection to Wi-Fi.
- **Input**: hardware keyboard and mouse over HID/OTG, including a control-only pure-HID mode over USB OTG or wireless UHID. Extra flags are filtered per transport.
- **Audio and microphone routing**: choose device output, media playback, microphone, voice call or voice performance as the mirror audio source. On Linux, camera mode can route the phone microphone to the `Monitor of OpenScrcpy Mic` input; Microphone mode creates the `Monitor of OpenScrcpy Mic` recording input (some apps show `OpenScrcpy Mic`) for OBS, Discord or another recorder, with optional RNNoise noise suppression.
- **Rendering**: choose the graphics renderer from options advertised by the configured scrcpy build and filtered by host OS.
- **Console**: localized session, device and microphone logs with severity prefixes, environment-noise filtering, line selection, filter, per-line and full copy, diagnostic report export and a restricted input for `adb`/`scrcpy` commands.
- **File transfer**: drop an APK onto the window to install it, or drop any file to push it to `/sdcard/Download/`.
- **Test Lab**: ADB developer tools for the active device: display and accessibility toggles, font and display scaling, radios, navigation keys, ASCII text input, deep links, screenshots, emulator console actions and a TalkBack/48 dp accessibility audit with a copyable report.
- **Desktop integration**: native notifications for device events, unexpected session endings and new app updates. On Linux, background mode with a system tray keeps sessions running after the window is hidden.
- **Eight locales with RTL support**: English, Português (Brasil), Français, Русский, 简体中文, 繁體中文, Bahasa Indonesia and العربية.
- **Interface**: GPUI desktop UI with keyboard shortcuts, focus-trapped modals, accessible controls and a settings popover for theme, engine, language and About. Inline update status and downloads appear in About.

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

## Requirements

- **Linux x86_64**, **macOS 11+** (universal Intel/Apple Silicon) or **Windows 10/11 x64**.
- **Android device** with **USB debugging** enabled; **Wireless debugging** for Wi-Fi pairing.
- **`adb` and `scrcpy`**: OpenScrcpy downloads SHA-256 verified builds or uses a custom folder selected in Settings.
- Optional Linux tools: `xdotool` for window-position tracking on X11, `pactl`/`parec` for the microphone bridge and level meter, and a StatusNotifierItem host (KDE Plasma, or GNOME with an AppIndicator/KStatusNotifierItem extension) for the tray. On KDE Plasma Wayland, window tracking uses KWin's scripting interface directly.
- macOS uses System Events and Accessibility permission for window-position memory and recenter. Windows uses native Win32 window APIs.
- Platform notes: background mode with the system tray, the global recenter shortcut (`Ctrl+Alt+Shift+C`), the virtual microphone and automatic in-app update replacement are Linux-only. Windows and macOS builds provide the capture/control UI and device orchestration.

## Installation

### Prebuilt releases

Download from [Releases](https://github.com/yanhenrique-dev/OpenScrcpy/releases):

| Platform | Assets | Notes |
| --- | --- | --- |
| **Linux x86_64** | `OpenScrcpy_<version>_amd64.AppImage`, `.AppImage.sig` | Minisign-signed and supported by in-app updates |
| **macOS 11+ universal** | `OpenScrcpy_<version>_macos-universal.dmg`, `.zip` | Ad-hoc signed, not notarized; Gatekeeper may warn on first open |
| **Windows 10/11 x64** | `OpenScrcpy_<version>_windows-x64-setup.exe`, `.zip` | Per-user installer and portable build; unsigned, SmartScreen may warn |
| **All** | `SHA256SUMS.txt` | Verify downloaded artifacts |

### Linux

```bash
chmod +x OpenScrcpy_<version>_amd64.AppImage
./OpenScrcpy_<version>_amd64.AppImage
```

If your distribution does not provide FUSE 2 (for example, install `libfuse2` on Debian/Ubuntu), run `./OpenScrcpy_<version>_amd64.AppImage --appimage-extract-and-run`.

### macOS

Open the `.dmg`, drag **OpenScrcpy** to Applications, and allow it in **System Settings > Privacy & Security** if Gatekeeper blocks the first launch. The `.zip` contains `OpenScrcpy.app` and can be extracted manually instead.

### Windows

Run `OpenScrcpy_<version>_windows-x64-setup.exe` for a per-user install with Start Menu and Desktop shortcuts, or extract the portable `.zip` and run `openscrcpy.exe`. If SmartScreen warns, choose **More info > Run anyway**.

### Updates

The updater checks GitHub releases on launch, every 6 hours, and from **About > Check for Updates**, without overlapping requests. On Linux it downloads the signed AppImage with progress and a Cancel action, verifies the version-bound Minisign signature and atomically replaces the AppImage before restarting. On macOS and Windows the update card in **About** links to the matching `.dmg`, installer or `.zip` asset for manual installation.

## Build from source

### Prerequisites

- Rust 1.100.0 with the `clippy` and `rustfmt` components. The repository pins this toolchain in `rust-toolchain.toml` (`channel = "1.100.0"`, `profile = "minimal"`); `Cargo.toml` sets `rust-version = "1.100"`.
- Linux build dependencies (Debian/Ubuntu):

```bash
sudo apt-get install -y \
  build-essential pkg-config libssl-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev \
  libx11-dev libvulkan-dev \
  libayatana-appindicator3-dev libasound2-dev
```

### Build and run

```bash
cargo run -p openscrcpy-gpui
```

Release build:

```bash
cargo build --release --locked -p openscrcpy-gpui
./target/release/openscrcpy
```

On Windows the release binary is `target\release\openscrcpy.exe`.

### Packaging

Packaging scripts write to `dist/` (not versioned). Build the release binary first; `scripts/package-macos.sh` builds its own slices.

- **Linux AppImage**: `bash scripts/package-appimage.sh`. Requires `curl`. The script downloads checksum-pinned `appimagetool` and type2-runtime builds into `~/.cache/openscrcpy-build`, bundles non-system shared libraries, excludes host graphics/display libraries and writes `dist/OpenScrcpy_<version>_amd64.AppImage`.
- **macOS universal**: `bash scripts/package-macos.sh`. Requires macOS with Xcode command line tools. The script builds `x86_64-apple-darwin` and `aarch64-apple-darwin` slices, combines them with `lipo`, ad-hoc signs the app, and writes `dist/OpenScrcpy_<version>_macos-universal.zip` and `.dmg`. Set `SKIP_DMG` to `1` to skip the DMG, as `GPUI CI` does.
- **Windows zip and NSIS installer**: `bash scripts/package-windows.sh`. Runs in Git Bash on Windows, requires `target/release/openscrcpy.exe` and NSIS 3.13.0 (`makensis`). Writes `dist/OpenScrcpy_<version>_windows-x64.zip` and `dist/OpenScrcpy_<version>_windows-x64-setup.exe`.

<details>
<summary>Linux packaging details</summary>

`scripts/package-appimage.sh` copies `packaging/appimage/AppRun`, `packaging/appimage/openscrcpy.desktop`, `packaging/appimage/openscrcpy.png`, `LICENSE` and `THIRD_PARTY_NOTICES.md` into the AppDir, then uses `ldd` to bundle non-system libraries and fails on unresolved `not found` entries. The pinned `appimagetool` 1.9.1 and type2-runtime `20251108` downloads are SHA-256 verified.

</details>

## Development

### Workspace layout

The repository is a Rust-only workspace. The native GPUI app and shared crates do not use a webview, Node.js or TypeScript.

```text
Cargo.toml                     Rust workspace root
crates/
  openscrcpy-core/             UI-independent config, validation, capability parsing, i18n (JSON locales) and session logic
  openscrcpy-platform/         adb/scrcpy processes, devices, binaries, audio/mic, tray, window, notifications and updater
  openscrcpy-gpui/             native GPUI shell (views, app state, theme, widgets, tests)
packaging/                     AppImage, macOS and Windows packaging assets and updater public key
scripts/                       AppImage, macOS and Windows packaging and signing scripts
docs/                          architecture, option and component audits, release docs and release notes
```

### Tests and checks

Run the same gates as CI:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --release --locked -p openscrcpy-gpui
cargo audit --file Cargo.lock
```

`cargo audit` requires `cargo-audit` 0.23.0; CI installs that version. `cargo test --locked --workspace` includes the core tests, platform tests with mock `adb`/`scrcpy` binaries and GPUI headless tests.

`.github/workflows/pull_request.yml` runs formatting, clippy and `cargo test --locked --workspace` on Linux, Windows and macOS, plus `cargo build --locked -p openscrcpy-gpui` and `cargo audit --file Cargo.lock` on Linux. `.github/workflows/gpui-ci.yml` builds the release binary and packages the AppImage, Windows zip/installer and macOS universal zip on Linux, Windows and macOS respectively.

Locales live in `crates/openscrcpy-core/locales/*.json`. Adding or changing a user-facing string requires updating all 8 JSON bundles; a core test verifies key and placeholder parity.

### Releases

The app version is defined once in `Cargo.toml` (`[workspace.package]`) and kept in sync in `Cargo.lock`. Pushing a `vX.Y.Z` tag (or dispatching `.github/workflows/gpui-release.yml` for an existing tag that is an ancestor of `main`) validates the tag, checks formatting, clippy, tests and workspace version, and builds the Linux, macOS and Windows packages. A final publish job uploads the artifacts and `SHA256SUMS.txt` to a new GitHub release; it refuses to overwrite an existing release. See [docs/RELEASING.md](docs/RELEASING.md) for the release process and signing keys.

## Documentation

- [GUIDE.md](GUIDE.md): installation, Android setup, feature guide and troubleshooting.
- [docs/GPUI-MIGRATION.md](docs/GPUI-MIGRATION.md): native GPUI architecture and crate responsibilities.
- [docs/GPUI-OPTIONS-AUDIT.md](docs/GPUI-OPTIONS-AUDIT.md): option-by-option audit and device capability gating.
- [docs/GPUI-COMPONENT-AUDIT.md](docs/GPUI-COMPONENT-AUDIT.md): component-by-component audit and refinements.
- [docs/RELEASING.md](docs/RELEASING.md): release process and signing keys.
- Release notes live in `docs/RELEASE_NOTES_<version>.md`; [docs/RELEASE_NOTES_2.7.4.md](docs/RELEASE_NOTES_2.7.4.md) is the current release.

## Security

- External processes (`adb`, `scrcpy`, `pactl` and `adb`-backed helpers) are spawned with argument vectors, never shell interpolation.
- Every command argument is validated against allowlists and ranges in `openscrcpy-core`. Custom binary paths must be absolute, and existing directories are canonicalized.
- Downloaded `scrcpy` archives are verified against `SHA256SUMS.txt` and extracted with traversal and symlink protections.
- App updates require a valid Minisign signature bound to the release version. Update assets must come from the official release download path with a filename matching the asset metadata.
- External URLs are restricted to an allowlist of HTTPS hosts with strict authority parsing.
- Diagnostic exports redact device serials, IP addresses (IPv4/IPv6) and personal paths.

Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md); do not open a public issue.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request and follow the [Code of Conduct](CODE_OF_CONDUCT.md). Open an issue first for non-trivial changes.

## License

OpenScrcpy is licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](https://github.com/the-shop/mitnc). See [LICENSE](LICENSE) for details. Third-party components keep their own licenses; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
