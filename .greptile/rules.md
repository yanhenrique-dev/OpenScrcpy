# OpenScrcpy review rules

OpenScrcpy is a native Rust desktop app for Android devices via `adb`/`scrcpy`.
The repository is a Rust-only workspace; there is no Tauri, Svelte, Node.js,
npm or TypeScript toolchain.

## Architecture

- `crates/openscrcpy-core`: UI-independent logic. Config shape/normalization,
  validation allowlists, scrcpy capability parsing, device capability parsing,
  session argument construction, audio policy, download/checksum helpers,
  log ring, notification policy, diagnostic redaction and i18n. Must not depend
  on GPUI or host UI crates.
- `crates/openscrcpy-platform`: host services and process orchestration.
  `adb`/`scrcpy` execution, sessions, audio/mic, tray, window helpers, updater,
  event bus and platform integrations. Must not depend on GPUI widgets.
- `crates/openscrcpy-gpui`: native GPUI Kit 1.0.0 shell (app state, views,
  widgets, theme, focus/keyboard handling, tests). Orchestrates the other crates.

Keep new logic in the smallest appropriate crate. Pure parsing/validation and
command construction belong in `openscrcpy-core` with unit tests; process
execution belongs in `openscrcpy-platform`; state and UI belong in
`openscrcpy-gpui`.

## Build and quality gates

CI runs on Linux, macOS and Windows:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --locked -p openscrcpy-gpui
```

Do not leave formatting/style nits: rustfmt and clippy (`-D warnings`) already
gate the build. Prefer findings about correctness, security, platform
regressions, lifecycle/async behaviour, capability gating, accessibility and
missing tests.

## Security and trust boundaries

- Treat persisted `storage.json`, Android device output, command input and
  downloaded files as untrusted.
- Validate every value that can become a process argument in
  `crates/openscrcpy-core/src/validate.rs` (or a dedicated pure validator in
  core). Spawn processes with argument vectors, never shell interpolation.
- Keep updater protections: release asset filename/URL matching, SHA-256
  checksums, version-bound Minisign verification, URL host allowlists, and
  archive extraction protection against traversal/symlink escapes.
- Release workflows and packaging scripts must validate tags against `main`,
  pin downloadable tool/runtime versions and checksums, refuse to overwrite an
  existing GitHub release or move `latest`, and avoid bundling host graphics or
  display libraries in the AppImage.
- Diagnostic exports/reports must keep redacting device serials, IP addresses
  and personal paths.

## UI, accessibility and i18n

- User-facing strings live in `crates/openscrcpy-core/locales/*.json`. Add every
  new key to all 8 locale files with identical placeholders; a core test checks
  key and placeholder parity. Never hardcode user-facing text in views/app.
- Keep the classic compact layout and theme tokens (`theme.rs`); avoid
  hardcoded colors that break light/dark or RTL layouts.
- Interactive GPUI controls need visible labels or accessibility/aria labels.
  Icon-only buttons need tooltips and accessibility labels. Modals must keep
  focus trapping and Escape/backdrop dismissal.
- Keyboard shortcuts, focus restoration and existing capability gating must be
  preserved.
- Long-running actions should show inline status/loading state and report
  errors without freezing the UI.

## Platform boundaries and async code

- Linux, macOS and Windows builds must keep compiling. Gate Unix/Linux-only
  APIs, imports and tests with `#[cfg(unix)]` / `#[cfg(target_os = "linux")]`.
- Wrap subprocess and network calls with bounded timeouts from
  `openscrcpy-core/src/process.rs`, `openscrcpy-platform/src/binaries.rs` and
  `openscrcpy-platform/src/updater.rs`; avoid unbounded output for large-output
  commands (use capped helpers).
- Be careful with `tokio` task lifetimes, cancellation, stale generations and
  duplicate session/screenshot/operation results.

## Configuration changes

When adding or changing a persisted config field in `ScrcpyConfig`:

1. Update defaults and the custom camelCase `Deserialize`/`Serialize`.
2. Update normalization and validation (including `validate.rs` if it reaches a
   process argument).
3. Wire it through effective config / argument building and UI sync.
4. Add or update focused tests.
5. Preserve lenient loading of old/invalid storage values.

## Tests

- Core parsers/validators: unit tests with representative and edge-case input.
- Platform integration: hermetic tests using temporary fake `adb`/`scrcpy`
  scripts (no real device, no network, no committed binaries).
- GPUI: headless `TestAppContext` UI tests for new views/modals/controls where
  practical.
- Platform-specific tests must be gated so the workspace still compiles and
  passes on every OS.

## Do not suggest

- Reintroducing Tauri, Svelte, Node.js, npm, TypeScript or a webview.
- Adding heavy dependencies when standard library or existing crates suffice.
- Replacing the established architecture with broad rewrites for a scoped PR.
- Ignoring historical release notes/docs unless they contradict current code.
