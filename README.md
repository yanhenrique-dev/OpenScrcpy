<div align="center">

<img src="icon.png" width="128" height="128" alt="OpenScrcpy Icon">

# OpenScrcpy

**Control your Android device from a native Linux desktop app. Mirror the screen, use the phone as a webcam, open a virtual display, or route its microphone.**

[![GPUI Workspace CI](https://github.com/yanhenrique-dev/OpenScrcpy/actions/workflows/gpui-linux.yml/badge.svg)](https://github.com/yanhenrique-dev/OpenScrcpy/actions/workflows/gpui-linux.yml)
[![Latest release](https://img.shields.io/github/v/release/yanhenrique-dev/OpenScrcpy?sort=semver)](https://github.com/yanhenrique-dev/OpenScrcpy/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux%20x86__64-lightgrey)](#installation)

`Linux x86_64` · `Rust + GPUI` · `AppImage` · `scrcpy/adb`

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
- **Device-aware options** — before connecting, OpenScrcpy probes the selected phone's Android SDK/release, declared encoders and cameras (fingers, resolutions, frame rates, zoom range). Impossible modes and obsolete options are disabled with a visible reason and stripped from the effective start config; preferences are preserved when switching phones or scrcpy builds.
- **Webcam + virtual microphone (Linux)** — route the camera session's phone mic into a selectable PipeWire/PulseAudio input for OBS or Discord, with optional RNNoise filtering.
- **Mirror audio control** — choose device output, media playback, microphone, voice-call, or voice-performance audio; playback capture and keep-playing duplicate are gated to Android 13+.
- **Precision input over HID/OTG** — hardware keyboard and mouse modes, including a pure-HID control-only mode (USB OTG or wireless UHID) with the extra flags filtered per transport.
- **Wireless pairing with history** — pair Android 11+ devices over Wi-Fi, reconnect from history, and switch a USB connection to Wi-Fi with a clear USB→Wi-Fi handoff (no false disconnect error/notification).
- **One-click core setup and signed updates** — downloads and verifies `adb`/`scrcpy` (SHA-256 checksums), checks for engine updates, and updates the AppImage itself after verifying the Minisign signature.
- **Capability-aware rendering** — graphics driver selection filtered by scrcpy support and host OS.
- **Clean system console** — localized session/device/microphone logs, filtered harmless SDL/xkbcommon/adb noise, multi-line log selection/copy, diagnostic report export, and a restricted command input for `adb`/`scrcpy` commands.
- **Files by drag and drop** — drop an APK to install it or push any file to `/sdcard/Download/`.
- **Background and notifications** — minimize to the system tray, keep sessions alive, and receive native notifications for device events, session endings and updates.
- **Eight locales with RTL support** — English, Português (Brasil), Français, Русский, 简体中文, 繁體中文, Bahasa Indonesia, and العربية.
- **Classic compact GPUI interface** — keyboard shortcuts, focus-trapped modals, accessible controls and a settings popover for theme, engine, language, help and about.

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

Wireless debugging also requires Android 11+.

---

## Requirements

- **Linux x86_64** with a working desktop session (X11 or Wayland) and Vulkan/OpenGL drivers. Releases are distributed as an AppImage.
- **Android device** with **USB debugging** enabled; **Wireless debugging** for Wi-Fi pairing.
- **`adb` and `scrcpy`** — OpenScrcpy downloads verified builds for you, or you can select a custom folder in Settings.
- Optional host tools: `xdotool` for window position tracking on X11, `pactl`/`parec` for the microphone bridge and level meter (Linux audio), and the Ayatana AppIndicator library for the tray icon. On KDE Plasma Wayland, window tracking uses KWin's scripting interface directly.

---

## Installation

### AppImage (recommended)

1. Download the latest release from [Releases](https://github.com/yanhenrique-dev/OpenScrcpy/releases):
   - `OpenScrcpy_<version>_amd64.AppImage`
   - `OpenScrcpy_<version>_amd64.AppImage.sig` (Minisign signature)
   - `SHA256SUMS.txt`
2. Make it executable and run it:

```bash
chmod +x OpenScrcpy_<version>_amd64.AppImage
./OpenScrcpy_<version>_amd64.AppImage
```

In-app updates download the next signed AppImage, verify the version-bound Minisign signature and restart automatically.

### Build from source

Prerequisites:

- Rust (stable toolchain with `rustfmt` and `clippy`)
- Node.js 24 (for locale generation and parity tests)
- Linux build dependencies:

```bash
sudo apt-get install -y \
  build-essential pkg-config libssl-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev \
  libx11-dev libvulkan-dev \
  libayatana-appindicator3-dev libasound2-dev \
  curl file desktop-file-utils libfuse2
```

Build and run the active native GPUI app:

```bash
cargo build --release -p openscrcpy-gpui
./target/release/openscrcpy
```

Package the AppImage:

```bash
bash scripts/package-appimage.sh
```

The packaging script expects the release binary in `target/release/openscrcpy` and produces the artifacts under `dist/`.

> The repository also keeps the legacy Tauri 2 + Svelte shell (`src/`, `src-tauri/`, and the `flake.nix`) as the behavioural reference during the migration. The active application, tests and releases target the native GPUI shell in `crates/openscrcpy-gpui`.

---

## Development

### Workspace layout

```text
Cargo.toml                     Rust workspace (excludes legacy src-tauri)
crates/
  openscrcpy-core/             UI-independent config, validation, capability and session logic
  openscrcpy-platform/         adb/scrcpy processes, devices, audio/mic, tray, window, updater
  openscrcpy-gpui/             native GPUI shell (views, app state, theme, tests)
src/i18n/locales/              TypeScript locale sources (8 languages)
scripts/                       locale extraction, AppImage packaging/signing, release helpers
docs/                          migration, option audit, component audit, release docs
```

### Tests and checks

```bash
npm ci
npm run lint              # TypeScript + Svelte reference checks
npm test                  # frontend + locale/version/updater parity guards
npm run check:locales     # generated Rust locale JSON matches src/i18n/locales
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace    # core + platform (mock adb/scrcpy) + GPUI headless tests
```

For the legacy Tauri reference shell only:

```bash
(cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
```

### UI refinement guidelines

UI changes follow the always-loaded skill in `.opencode/skills/ui-refinement/SKILL.md` (also referenced by `.opencode/opencode.json` and `AGENTS.md`): keep the classic compact layout and palette, prefer one-line rows, remove redundant chrome, and preserve capability gating, accessibility and tests.

### Documentation

- [GUIDE.md](GUIDE.md) — user walkthrough
- [docs/GPUI-MIGRATION.md](docs/GPUI-MIGRATION.md) — architecture and component migration status
- [docs/GPUI-OPTIONS-AUDIT.md](docs/GPUI-OPTIONS-AUDIT.md) — option-by-option audit and capability gating
- [docs/GPUI-COMPONENT-AUDIT.md](docs/GPUI-COMPONENT-AUDIT.md) — component-by-component audit and refinements
- [docs/RELEASING.md](docs/RELEASING.md) — release process and signing keys

### Updates and releases

Pushing a `vX.Y.Z` tag triggers `.github/workflows/gpui-release.yml`, which checks formatting/lints/tests and version consistency, builds the native GPUI AppImage, signs it with the project Minisign key (version-bound trusted comment), validates checksums and publishes the release assets. The GPUI updater reads the GitHub releases API, verifies the signature and atomically replaces the AppImage.

The app version must stay aligned across `package.json`, `package-lock.json`, `Cargo.toml`, `Cargo.lock`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock`; `scripts/__tests__/version-consistency.test.ts` enforces it. See [docs/RELEASING.md](docs/RELEASING.md) for the full process.

---

## Security

- External processes (`adb`, `scrcpy`, `pactl`, `adb`-backed helpers) are spawned with argument vectors, never shell interpolation.
- Every command argument is validated against allowlists/ranges in `openscrcpy-core`; custom binary paths must be absolute and existing directories are canonicalized.
- Downloaded `scrcpy` archives are verified against `SHA256SUMS.txt` and extracted with traversal/symlink protections.
- App updates require a valid Minisign signature bound to the release version.
- External URLs are restricted to an allowlist of HTTPS hosts with strict authority parsing.
- Diagnostic exports redact device serials, IP addresses (IPv4/IPv6) and personal paths.

Found a vulnerability? Read [SECURITY.md](SECURITY.md) — report it privately, never in a public issue.

## Contributing

Bug reports, feature requests and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a PR and follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

This project is licensed under the MIT License — see the [LICENSE](LICENSE) file for details.
