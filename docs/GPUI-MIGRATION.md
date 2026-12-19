# OpenScrcpy — Tauri 2 + Svelte 5 → Rust/GPUI migration

This document tracks the component-by-component migration from the current
Tauri 2 + Svelte 5 application to a native Rust desktop shell built on
**GPUI Kit 0.10.0** (`gpui-kit = "=0.10.0"`, edition 2024).

The Tauri/Svelte code stays in the repository as the behavioural reference
until the parity matrix is fully green and manually verified on Linux; only
then are `src/`, `src-tauri/` and the Vite/Node toolchain removed.

## Goals and constraints

- **Linux first**, with `#[cfg]` boundaries that keep Windows and macOS
  compilation possible (no Linux-only assumptions in shared crates).
- **Parity is measured, not assumed**: for every screen/control we verify
  visual tokens, behaviour, accessibility names and i18n (8 locales, RTL Arabic).
- **Single source of truth**: config normalization, validation, scrcpy argument
  construction, audio policy, session state and localization live in
  `openscrcpy-core` so the old backend and the new shell cannot drift.
- **No flag/trust regressions**: allowlists in `validate`, URL host allowlists,
  SHA-256 verification for downloaded archives, redaction of diagnostics, and
  single-instance teardown behaviour are preserved.
- GPUI Kit is pinned to `=0.10.0` even though 1.0.0 exists on crates.io.

## Workspace layout

```
Cargo.toml                     workspace root (excludes src-tauri)
crates/
  openscrcpy-core/             UI-independent logic (no Tauri, no GPUI, no OS UI)
  openscrcpy-platform/         host services: binaries, adb, sessions, download,
                               updates, events, Linux desktop integrations
  openscrcpy-gpui/             GPUI shell binary (openscrcpy)
scripts/
  extract-locales.mjs          src/i18n/locales/*.ts -> core/locales/*.json
docs/GPUI-MIGRATION.md         this document
docs/GPUI-OPTIONS-AUDIT.md   option-by-option audit + device capability gating
docs/GPUI-COMPONENT-AUDIT.md component-by-component audit and refinements
```

`src-tauri` remains a separate Cargo package and is excluded from the root
workspace, so `cargo test` in `src-tauri` keeps using its own `Cargo.lock` while
the workspace build stays independent.

### Crate responsibilities

| Crate | Responsibility | Must not depend on |
| --- | --- | --- |
| `openscrcpy-core` | config shape + normalization (`camelCase` JSON), validation allowlists, audio fallback policy, scrcpy capabilities parsing, device capability parsing (SDK/encoders/cameras), mode/SDK gates, scrcpy argument builder, adb output parsers, render-driver detection, download/checksum helpers, log ring, notification policy, diagnostic redaction, i18n (locales embedded as JSON), session generation/window-position math, process timeout helpers | Tauri, GPUI, windowing, OS-specific UI |
| `openscrcpy-platform` | adb/scrcpy process orchestration, session registry, audio/mic sink lifecycle (pactl), downloads and app update checks, event bus, tray (ksni), global shortcuts, notifications (notify-rust), opener, single instance, KWin Wayland bridge (D-Bus), platform window position/termination helpers | GPUI widgets; Svelte |
| `openscrcpy-gpui` | theme tokens, layout, every screen/control, keyboard/focus handling, RTL layout, drag-and-drop, UI tests | Tauri APIs, Svelte |

## Status snapshot

Validated in the Rust 1.98.0 toolchain on Linux:

- `cargo test --workspace`: **217 tests passing**
  (127 core + 44 platform [40 unit + 4 mock-binary integration] + 46 GPUI
  UI/unit tests).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo check -p openscrcpy-gpui` (without test-support) and
  `cargo build -p openscrcpy-gpui`: compile cleanly.
- `npm test`: 36 files / 209 tests (Svelte suite plus Rust/GPUI locale,
  config-field, updater-key, IPC and version parity guards).
- `node scripts/extract-locales.mjs --check`: generated Rust locale JSON is
  byte-identical to the TypeScript locale sources (also checked in CI).
- Automated mock environment without hardware: `crates/openscrcpy-platform/tests/mock_sessions.rs`
  plants fake `adb`/`scrcpy` executables and drives device discovery,
  connect/pair/shell/transfers, mirror session start/stop, start-failure
  reporting and the AAC audio-codec fallback chain end to end. Core unit tests
  cover the remaining parsers, validation and policy; GPUI headless tests drive
  timers, modals, focus, sticky log scroll and keyboard/combobox flows.
- Headless visual/interaction validation on Linux: X11 under Xvfb
  (`xdotool` + screenshots), native Wayland under Sway headless (pixman +
  `grim`), and KWin Wayland headless (`kwin_wayland --virtual`, `spectacle`,
  `org.kde.KWin.ScreenShot2` permission bypass). Verified mirror, camera,
  desktop and microphone modes, light/dark themes, pt-BR and RTL Arabic,
  custom client-side title bar (no native decoration in KWin), the KWin
  `dev.yanhenrique.openscrcpy.WindowPositions` D-Bus service, config
  debounce persistence, the desktop sliders/preset flow, and PipeWire 1.6 +
  SDL3 native virtual-mic routing (the route watcher now resolves SDL3's
  pulse client PID via `pactl list clients`).

### Core (`crates/openscrcpy-core`)

- `config.rs` — `ScrcpyConfig` (49 persisted fields, camelCase wire shape,
  lenient normalization mirroring `src/lib/config.ts` and Tauri `ScrcpyConfig`;
  the Tauri reference struct covers 47 backend fields and omits the two UI-only
  preferences `aspectRatioLock`/`rememberWindowPosition`, guarded by a parity
  test).
- `validate.rs` — allowlists and bounds for every value that becomes a process
  argument, external URL host allowlist, tray label validation.
- `audio.rs` — audio codec/capture error classification, fallback chain.
- `capabilities.rs` — `scrcpy --help` parsing, unsupported flag filtering.
- `download.rs` — platform asset resolution, SHA256SUMS parsing, archive
  extraction, install-dir selection, traversal protection, temp cleanup.
- `device_caps.rs` — pure Android capability parsers (`getprop`, encoders,
  cameras/fps/zoom) and version floors (Android 10/11/12/13).
- `session.rs` — `build_scrcpy_args`, Android SDK audio + mode gates, mode/capability
  guard, mirror/mic audio normalization, virtual mic policy, window-position
  tracking/resolution, session generation bookkeeping, retry gate, failure
  payloads, sink user counting, pid matching.
- `adb.rs` — `adb devices -l` / `adb mdns services` parsers, Wi-Fi IPv4 finder.
- `render.rs` — host OS and render-driver discovery/filtering.
- `logs.rs` — 100-entry ring buffer + level inference.
- `notifications.rs` — dedup (30 s), focus suppression, session-end grace
  (15 s), text cleaning, backend trait.
- `storage.rs` — defensive storage helpers, window-position sanitation,
  diagnostic redaction, main-window geometry load/migrate/save,
  `KeyValueStore` trait + in-memory implementation.
- `i18n.rs` — 8 locales extracted to JSON, deep-merge fallback to English,
  placeholder formatting, RTL flag, locale detection from stored value/system tags.
- `terminal.rs` — shell-like `split_args`, output capping/truncation, filename
  sanitization/allowlists, xdotool shell-var parsing.
- `models.rs` — wire-compatible payload structs (`SessionStatusEvent`, etc.) and
  mDNS/wireless helpers.
- `process.rs` — timeout/capped-output subprocess helpers.

Locale JSON files under `crates/openscrcpy-core/locales/` are generated from
`src/i18n/locales/*.ts` and embedded with `include_str!`; re-run
`node scripts/extract-locales.mjs` whenever a locale changes.

### Platform services (`crates/openscrcpy-platform`)

| Area | Implemented modules |
| --- | --- |
| Events | `events.rs`: typed `AppEvent` bus replacing Tauri `emit`/`listen` (logs, status/download, audio status, window position, mic route/level) |
| Paths/storage | `paths.rs` (XDG/standard dirs), `storage.rs` (`FileStore` JSON key/value store with atomic writes) |
| Binaries/engine | `binaries.rs`: binary resolution, `check_scrcpy`, `list_scrcpy_options`, render drivers, local/latest version + update check, SHA-256 verified download/install with swap/backup, external URL allowlist opener, report save |
| Devices | `devices.rs`: `get_devices`, mDNS services, `adb_connect` (stale-connection retry is driven by `app.rs`), `adb_pair`, `adb_shell`, `kill_adb`, `goto_wireless`, `run_terminal_command`, `push_file`, `install_apk` |
| Sessions | `session.rs`: `run_scrcpy` (validation, capability/SDK gates, replacement, cancellation, wake-before-screen-off, mic sink reservation, stream readers), monitor loop with audio codec fallback chain, stop with fresh window capture, app-exit teardown |
| Microphone (Linux) | `mic.rs`: `pactl` sink create/unload (RNNoise fallback), default input save/restore, route watcher, `parec` RMS level meter |
| Window/process | `window.rs`: position capture (xdotool/KWin/Windows/macOS), recentre, display wake, graceful/forced termination, force kill; `kwin.rs`: KWin D-Bus position service and scripts |
| Desktop | `tray.rs` (freedesktop StatusNotifierItem via `ksni`, availability error), `shortcuts.rs` (global Ctrl+Alt+Shift+C via `global-hotkey`), `notifications.rs` (`notify-rust` backend), `single_instance.rs` (Unix socket activation), `updater.rs` (GitHub app release check + notes cleanup) |

### GPUI shell (`crates/openscrcpy-gpui`)

- `theme.rs` — the original light/dark tokens from `src/index.css` are
  preserved verbatim (`primary #3B5CF6`, `on_primary #FAFAFA`, `status_info`
  and `status_ok` from the original palette, `border = border_base`). They are
  applied to GPUI's component theme (`Theme::change` + semantic overrides);
  `theme.colors.info` is wired to the original `status_info` token so GPUI Kit
  tags/alerts stay inside the same palette.
- `capability_policy.rs` — device/scrcpy capability policy extracted from
  `app.rs`: mode/audio/codec/source availability, persisted-config
  reconciliation, effective config for spawning and capability-aware option
  fallbacks.
- `app.rs` — one GPUI entity replacing the Svelte stores: settings/config
  persistence (`scrcpy_config`, locale, color mode, history, background mode,
  notifications, window positions, onboarding flag), backend task dispatch on
  a tokio runtime, event/message pump, alerts, tray sync, single-instance
  activation, polling (devices every 5 s, history reconnect every 25 s). Timers
  and single-instance activation run in the 40 ms UI loop (`timer_tick`)
  independently of window rendering, so polling and background mode keep
  working while the window is idle, unfocused or minimized.
- `combos.rs` — persistent GPUI Kit `Combobox` states for every config
  select (resolution, codec, FPS, rotation, camera/aspect, renderer, mic
  source/bitrate/codec, virtual-display preset, audio codec/source) plus the
  localized option/value builders synchronised from `AppView::sync_combos`.
- `widgets.rs` — cards/panels/insets, labels, compact one-line switch rows
  (inline hint + label tooltip, disabled state), labeled GPUI Kit `Combobox`
  wrappers (`combo_select`, `combo_row`, inline `combo_caption_row`), status
  `Tag` (`status_tag`), `Alert` inline errors (`inline_error`) and shared
  modal titles.
- Views: `header.rs`, `sidebar.rs` (device groups, transport switch, mDNS
  pairing, history, file drop), `control_panel.rs` (mode tabs + mirror/camera/
  desktop/mic panels, performance grid, bitrate/zoom sliders, start/stop),
  `log_panel.rs` (console, copy/clear/report/expand, terminal input),
  `behavior.rs` (app behavior, session behavior, shortcuts), `overlays.rs`
  (alert host, onboarding, pairing, settings popover, help/about).
- `main.rs` — app entry, single-instance guard, window geometry restore/save,
  global shortcuts, background-mode minimize-on-close, teardown on exit.
- `tests.rs` — GPUI headless tests for tabs, searchable combobox selection,
  switches, language change, alert overlay, device list, config persistence,
  plus pure helper tests for camera parsing and device grouping.

## UI parity matrix

Status legend: **Done** = implemented and covered by automated tests (manual
Linux visual pass tracked separately), **Partial** = implemented with known
gaps listed in the notes, **Todo** = not started.

### Shell and layout

| Component | Reference | GPUI module | Status | Notes |
| --- | --- | --- | --- | --- |
| App shell | `src/App.svelte` | `root.rs`, `app.rs` | Done | Config persistence debounce (250 ms), drag/drop, polling, tray sync, modal hosts |
| Header + title bar | `src/components/Header.svelte`, `WindowButtons.svelte` | `views/header.rs`, `views/overlays.rs`, `main.rs` | Done | Branding/version/update badge and a single settings gear popover containing color mode tabs, scrcpy engine status/actions (download/select folder/reset/help/about) and the language grid, integrated into a GPUI Kit `TitleBar` with client-side decorations (drag, double-click maximize, minimize/maximize/close), falling back to server decorations when the compositor does not support CSD |
| Sidebar | `src/components/Sidebar.svelte` | `views/sidebar.rs` | Done | Kill ADB, refresh, USB/wireless TabBar |
| DeviceList | `src/components/Sidebar/DeviceList.svelte` | `views/sidebar.rs`, `app.rs` | Done | Friendly names/backoff, model fallback, transport selection, Go Wireless, unavailable states; adds best-effort `dumpsys battery` percentage/charging indicator (refreshed every 15 s, pruned with disconnected devices) |
| WirelessPanel | `src/components/Sidebar/WirelessPanel.svelte` | `views/sidebar.rs` | Done | IP connect, mDNS discovery + pairing modal, history, pair form |
| FileDropCard | `src/components/Sidebar/FileDropCard.svelte` | `views/sidebar.rs` | Done | Native path prompt + GPUI drop target; live drag/drop verification pending |
| ControlPanel | `src/components/ControlPanel.svelte` | `views/control_panel.rs` | Done | Mode TabBar, audio badge, OTG badge, start/stop labels |
| MirrorPanel | `src/components/ControlPanel/MirrorPanel.svelte` | `views/control_panel.rs` | Done | HID switches, pure-HID disables dependent controls |
| CameraPanel | `src/components/ControlPanel/CameraPanel.svelte` | `views/control_panel.rs` | Done | Lens scan/select, codec/aspect, torch/zoom, Linux virtual mic, performance/bitrate |
| DesktopPanel | `src/components/ControlPanel/DesktopPanel.svelte` | `views/control_panel.rs`, `app.rs` | Done | 2-column grid with GPUI Kit sliders for width/height/UI scaling (ratio-lock coupling + preset sync), quick presets, name/background inputs, flex-display/lock toggles, perf/bitrate |
| MicPanel + MicMeter | `src/components/ControlPanel/MicPanel.svelte`, `MicMeter.svelte` | `views/control_panel.rs`, `app.rs` | Done | Source/bitrate/codec/denoise/default-source, destination + dB meter from bus events |
| PerformanceGrid + selects + BitrateSlider | `src/components/ControlPanel/*` | `views/control_panel.rs` | Done | Shared GPUI Kit `Combobox` selects (`combos.rs` + `combo_row`) |
| LogPanel | `src/components/LogPanel.svelte` | `views/log_panel.rs` | Done | Console, report export (redacted), copy, clear, expand, terminal input, sticky auto-scroll (stops jumping when scrolled up >48 px), focusable/keyboard-scrollable log region |
| AppBehavior + SessionBehavior | `src/components/AppBehavior.svelte`, `SessionBehavior.svelte` | `views/behavior.rs` | Done | Background mode (tray error reverts + alert), notifications, session/audio/window/record switches, folder picker |
| ShortcutsPanel | `src/components/ShortcutsPanel.svelte` | `views/behavior.rs` | Done | 8 shortcut tiles with accessible labels |
| WindowResizeEdges / WindowButtons | `src/components/*` | GPUI Kit `TitleBar` (CSD) | Partial | Custom title bar renders window controls on client-side decorated Wayland sessions; edge resize relies on GPUI/compositor rather than explicit resize grips |
| OnboardingModal | `src/components/OnboardingModal.svelte` | `views/overlays.rs` | Done | Download/progress/error, manual fallback link, continue when ready |
| AlertHost | `src/components/AlertHost.svelte` | `views/overlays.rs` | Done | Title/eyebrow/message/kind colors, progress, primary/secondary/cancel actions |

### Primitive components

| Component | Reference | GPUI counterpart | Status |
| --- | --- | --- | --- |
| Modal / ThemedModal / SheetModal | `Modal.svelte`, `ThemedModal.svelte`, `SheetModal.svelte` | custom overlay `modal_panel` / `backdrop` | Done — GPUI `FocusTrapElement` traps Tab/Shift-Tab per modal, opening focuses the primary action (`alert-action`/Got it/Continue/Download; code input for pairing), closing restores the previous control, alerts stack above all other modals and own Escape, and progress alerts render a default OK when non-progress; screen-reader pass remains manual |
| Select | `Select.svelte` | GPUI Kit `Combobox` (`combos.rs`, `combo_select`/`combo_row`/`combo_caption_row`) | Done — searchable single-select with matching selected check, localized search/no-results copy, anchored popup and keyboard focus; options/value resync on locale, camera and renderer changes via `AppView::sync_combos` |
| SliderRow | `SliderRow.svelte` | GPUI Kit `Slider` (`vd_slider_row` / bitrate / zoom) | Done |
| SwitchRow | `SwitchRow.svelte` | GPUI Kit `Switch` via `switch_row` / `switch_row_state` | Done |
| ProgressBar | `ProgressBar.svelte` | GPUI Kit `Progress` | Done |
| Alert | `Alert.svelte` (inline/error) | GPUI Kit `Alert` (`inline_error`, onboarding download error, error boundary) | Done |
| Status tags | `Badge.svelte` / status chips | GPUI Kit `Tag` via `status_tag` (device Live/Ready, engine Ready/Active/Audio, version/update, alert kinds, unavailable states) | Done |
| Empty state | `Empty.svelte` | GPUI Kit `Empty` (no devices detected) | Done |
| Loading/pairing feedback | `Spinner.svelte` | GPUI Kit `Spinner` (pairing discovery wait) | Done |
| Shortcut hints | `ShortcutsPanel.svelte` | GPUI Kit `Kbd` | Done |
| Section dividers | `Divider.svelte` | GPUI Kit `Separator` (wireless sections, history, modal footers) | Done |
| Tooltip | `Tooltip.svelte` | inline descriptions / GPUI tooltips not yet on every row | Partial |
| ErrorBoundary | `ErrorBoundary.svelte` | `root.rs` render boundary + `main.rs` crash report | Done — catches render panics, shows the fallback error card, exports redacted diagnostics JSON, and relaunches after the old process exits; uncaught panics write `openscrcpy-crash-*.json` |

### Behavioural modules

| Module | Reference | GPUI/platform counterpart | Status |
| --- | --- | --- | --- |
| Facade/store | `src/lib/scrcpy.svelte.ts` | `platform::*` services + `AppView` | Done (polling cadence simplified) |
| Settings store | `settings.svelte.ts` | `core::storage` + `AppView` | Done |
| Devices store | `devices.svelte.ts` | `AppView` + `platform::devices` | Done |
| Session store | `session.svelte.ts` | `AppView` + `platform::session`/`mic` | Done |
| Engine store | `engine.svelte.ts` | `AppView` + `platform::binaries`/`updater` | Done — app update checks GitHub releases with generation guards, transient retry and periodic background refresh, selects the host package (Linux AppImage or macOS/Windows download), downloads the Linux AppImage with throttled/cancellable progress, verifies the embedded-key Minisign signature/version, atomically replaces the AppImage/executable and restarts; `GPUI Release CI` packages and signs the GPUI releases on `v*` tags |
| Logs store | `logs.svelte.ts` | `core::logs::LogStore` | Done |
| Notifications | `notifications.ts` | `core::notifications` + `platform::notifications` | Done |
| Storage/redaction | `storage.ts` | `core::storage` + `platform::storage` | Done |
| Window state | `windowState.ts` | `core::storage` + GPUI window bounds restore/save | Done (monitor intersection check at launch) |
| External links | `externalLinks.ts` | `core::validate::external_url` + `platform::binaries` opener | Done |
| Tabs RTL nav | `tabs.ts` | GPUI `TabBar` + `LayoutDirection::set_global` | Done |
| Theme tokens | `index.css` | `openscrcpy-gpui/src/theme.rs` | Done |
| i18n | `src/i18n/*` | `core::i18n` + `AppView::set_locale` | Done |

## Parity checklist (per component)

A component may move from **Partial** to **Done** in manual sign-off only when:

- [ ] **Visual**: uses migrated design tokens (surfaces, borders, radii,
      typography, spacing, focus rings, dark mode, Linux chrome).
- [x] **Behavioural**: every interaction in the Svelte component works,
      including disabled/loading/error states, debounce timings and persistence keys.
- [ ] **Accessibility**: accessible role/name/value on every control, full
      keyboard navigation (Tab/Shift+Tab/Enter/Space/Escape/arrows, RTL-aware
      horizontal arrows), visible focus, no focus trap leaks. (Roles/names are
      present; manual keyboard pass pending for modal surfaces.)
- [x] **i18n**: strings come from `I18n` keys; layout uses logical direction
      (`LayoutDirection::global`), RTL flips globally for Arabic.
- [x] **Platform**: workspace compiles on Linux; Linux-specific code gated;
      no Tauri API calls in the GPUI path.
- [x] **Tests**: core unit tests + GPUI headless tests for primary flows.

## Milestones

1. **M0 — Workspace + core** (done): workspace, core crate extraction and
   tests, locale embedding, migration doc, CI Linux job.
2. **M1 — Platform services** (done): binaries/adb/devices/commands, download &
   update check, session manager + monitor, mic sink/route/level, event bus,
   file store, tray, shortcuts, notifications, single-instance, KWin, opener.
3. **M2 — GPUI foundation** (done): app entry, theme tokens, i18n + RTL, root
   layout, primitives (Switch/Slider/Progress/Input/Combobox/modal overlays).
4. **M3 — Feature views** (mostly done): Sidebar, ControlPanel modes,
   MicMeter, LogPanel/report, Onboarding, Shortcuts, behavior panels.
5. **M4 — Native integrations** (implemented, live verification pending):
   tray + background mode, global shortcuts, notifications, file/folder
   pickers, opener, drag-and-drop, single-instance activation, KWin bridge.
6. **M5 — Parity verification and cutover** (next): run the GPUI binary on
   X11 and Wayland (KDE/GNOME), screenshot-diff against Svelte, finish known
   gaps below, remove Tauri/Svelte/Vite/Node build steps and repackage release
   artifacts around the GPUI binary.

## Known gaps before cutover

- **Update release pipeline**: resolved in 2.1.1 — `.github/workflows/gpui-release.yml`
  builds and packages the GPUI AppImage on `v*` tags, signs it with the project
  Minisign key (version-bound trusted comment) and publishes the AppImage,
  `.AppImage.sig` and `SHA256SUMS.txt`. The legacy Tauri workflow is kept as a
  manual `workflow_dispatch` only.
- **Window chrome**: client-side title bar with custom header + window
  controls is implemented via GPUI Kit `TitleBar`; GPUI falls back to server
  decorations (and hides the custom controls) on X11 sessions without a
  compositor. Explicit frameless resize grips (`WindowResizeEdges.svelte`) are
  not drawn; resizing relies on GPUI/compositor edges.
- **Modal accessibility**: focus trap, initial action focus and focus restore
  are in place for every modal, config selects use GPUI Kit `Combobox` (role,
  searchable popup and keyboard focus) and the console exposes `Role::Log` with
  a focusable, keyboard-scrollable viewport; GPUI 0.3 does not expose an
  `aria-live` region, so polite log announcements still require a manual
  screen-reader pass.
- **Legacy settings**: Tauri stored settings in WebKit `localStorage`; the GPUI
  app uses `~/.local/share/openscrcpy/storage.json` (`FileStore`). Plan a
  one-time import or accept a reset at cutover.
- **Tooltip coverage**: many actions/switches have tooltips, but not every
  slider/row from the Svelte tooltip set is wired yet.
- **Live device/desktop verification**: tray host integration (ksni), global
  shortcuts on native Wayland, native notifications, drag-and-drop and
  `prompt_for_paths`, and real adb/scrcpy/mic sessions still need a desktop
  session with a connected device; the committed mock-binary integration suite
  covers adb/scrcpy orchestration, headless passes cover rendering,
  interactions, CSD and the KWin D-Bus bridge.
- **Windows borderless drag**: the Tauri backend's `grab.rs`
  (Ctrl+Alt+Shift+W drags the focused borderless mirror window on Windows) is
  not ported to the GPUI platform crate yet; Linux remains the first target and
  Windows still compiles without this shortcut.
- **Handler panic boundary**: GPUI catches panics during `Render` and shows the
  recovery card; a panic inside an event/message handler still terminates the
  process after writing a redacted crash report (render/export diagnostics now
  include a captured stack and platform user-agent).
- **Update feed**: the GPUI updater checks the GitHub releases API; the legacy
  `latest.json` manifest is only produced by the manual legacy Tauri release
  workflow. A static-manifest fallback for API rate limits is not implemented.

## Known risks

- **Tray**: implemented with `ksni` (StatusNotifierItem); availability depends
  on a status notifier host (KDE, GNOME AppIndicator extension). Failure is
  reported as "system tray is unavailable" and background mode is reverted.
  The bundled app icon is exported as a PNG file referenced by `IconName`
  (with generated ARGB32 `IconPixmap` fallback) so KDE/Ayatana hosts render
  it regardless of the installed icon theme. `Show`/single-instance
  activation restores and focuses the window (KWin D-Bus script unminimizes
  on Wayland), and closing only minimizes while the tray handle is alive.
- **Rendering**: GPUI requires a working Vulkan/GL stack; verify on Wayland and
  X11 sessions and document software-rendering behaviour.
- **Global shortcuts**: `global-hotkey` is X11-first; on native Wayland the
  shortcut may not register (non-fatal, logged).
- **IME/RTL**: Arabic layout mirrors via `LayoutDirection::set_global`; verify
  text input in GPUI inputs on Linux IMEs (e.g. IBus).
