# Contributing to OpenScrcpy

Thanks for taking the time to contribute. This document covers the local setup,
the checks a pull request must pass, and the conventions used in the codebase.

By participating you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
Security issues must be reported privately as described in
[SECURITY.md](SECURITY.md), not in a public issue.

OpenScrcpy is a Rust-only workspace: the native GPUI application lives in
`crates/openscrcpy-gpui`, with shared logic in `crates/openscrcpy-core` and
host services in `crates/openscrcpy-platform`. There is no webview, Node.js or
TypeScript toolchain.

## Development setup

### Prerequisites

- Rust 1.100+ (stable toolchain with `cargo`, `rustfmt` and `clippy`)
- Linux build dependencies (Debian/Ubuntu):

```bash
sudo apt-get install -y \
  build-essential pkg-config libssl-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev \
  libx11-dev libvulkan-dev \
  libayatana-appindicator3-dev libasound2-dev \
  curl
```

### Run it

```bash
cargo run -p openscrcpy-gpui
```

### Package it

Build the release binary first (needed by the AppImage and Windows scripts; the macOS script builds its own universal slices):

```bash
cargo build --release --locked -p openscrcpy-gpui
```

Packaging scripts (they write into `dist/`):

```bash
bash scripts/package-appimage.sh   # Linux AppImage (curl for pinned appimagetool/runtime)
bash scripts/package-macos.sh      # macOS universal .app/.zip/.dmg (macOS + Xcode CLT)
bash scripts/package-windows.sh    # Windows .zip + NSIS installer (Git Bash + NSIS)
```

The AppImage script downloads checksum-pinned `appimagetool` and an immutable type2-runtime release into `~/.cache/openscrcpy-build`. The Windows script requires NSIS 3.13.0 (`makensis`) and fails if it is missing; release/CI workflows pin that version.

## Before opening a pull request

Run the same gates as CI:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --release --locked -p openscrcpy-gpui
cargo audit --file Cargo.lock   # requires cargo-audit 0.23.0
```

### What each check covers

| Check | Command | Notes |
| --- | --- | --- |
| Rust formatting | `cargo fmt --all -- --check` | workspace-wide |
| Rust lints | `cargo clippy --workspace --all-targets -- -D warnings` | warnings are errors |
| Rust tests | `cargo test --locked --workspace` | core + platform (fake adb/scrcpy integration) + GPUI headless tests |
| Dependency audit | `cargo audit --file Cargo.lock` | advisories from the RustSec database |
| Release build | `cargo build --release --locked -p openscrcpy-gpui` | verifies packaged binary compilation |

## Code conventions

- UI code lives in `crates/openscrcpy-gpui/src/` (views, widgets, theme, app
  state). Keep controls accessible (labels, roles, keyboard support) and
  preserve the classic compact layout.
- User-facing strings belong in `crates/openscrcpy-core/locales/*.json`. Add
  the key to **all 8 locale files**; the core i18n test checks key and
  placeholder parity. Do not hardcode UI text in English outside the locale
  files.
- Shared config, validation, capability and session logic lives in
  `crates/openscrcpy-core/src/`.
- Validate values that become process arguments in
  `crates/openscrcpy-core/src/validate.rs`; treat persisted state and device
  output as untrusted.
- Do not commit downloaded binaries, `dist/`, `target/` or signing keys.
  `.gitignore` covers the generated paths.
- Keep commits focused and use an imperative, scoped subject, e.g.
  `fix(mirror): keep the window on screen after a monitor change`.

## Pull requests

1. Open an issue first for a non-trivial change so the approach can be agreed on.
2. Branch from `main`, keep the diff scoped, and add or update tests.
3. Include a screenshot or recording for visible UI changes, and say which
   platforms you tested.
4. Update `README.md`, `GUIDE.md` or `docs/` when behaviour or setup changes.
5. Make sure the checklist in the pull request template is complete.

Maintainers may ask for changes; a green CI run is required before merge.
