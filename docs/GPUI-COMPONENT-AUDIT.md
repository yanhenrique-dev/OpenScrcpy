# GPUI component-by-component audit — 2026-12-18

Audit of the active native GPUI shell and shared crates at `a7422c9` (v2.2.2),
with improvements applied on branch `feat/gpui-native`. Legacy `src/` Svelte and
`src-tauri/` were out of scope except for mirrored validation helpers.

## Method

Four read-only agents audited independent coverage units in parallel, while the
orchestrator reviewed the visual shell, implemented fixes and validated the
result:

1. **UI / front-end** — `views/*`, `root.rs`, `widgets.rs`, `theme.rs`,
   `combos.rs`; component-by-component density, one-line priorities,
   accessibility, i18n and state-binding defects.
2. **Controller / state** — `app.rs`, `capability_policy.rs`, `main.rs`,
   `tests.rs`; feature-by-feature flows, capability reconciliation, async
   races, polling, notifications, teardown and persistence.
3. **Core** — `crates/openscrcpy-core/src/*`; option-by-option argument
   building, validation, device-capability parsers, process/storage helpers,
   downloads and tests.
4. **Platform / i18n / gates** — `crates/openscrcpy-platform/src/*`, locale
   parity, docs claims, CI/release gates.

Findings were verified against callers and tests; every fix below is covered by
`cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D
warnings`, `npm run lint`, `npm test` and `npm run check:locales`.

## UI refinement standard (always active)

- Skill: `.opencode/skills/ui-refinement/SKILL.md`
- Always loaded as an instruction via `.opencode/opencode.json`; repository
  briefing in `AGENTS.md`.
- Rules: reorganize before redesigning; preserve the classic compact GPUI
  layout/palette/typography; prefer one-line rows over two-line stacks; remove
  nested chrome/dividers/decorative tiles; keep IDs, accessibility, capability
  gating, locale keys and keyboard/focus behavior intact.

## Component matrix and applied changes

| Component | Audit result / changes |
| --- | --- |
| Header (`views/header.rs`) | Verified single settings gear with themed popover, update badge and version. Opening the popover now moves focus into its focus trap and closing restores root focus. |
| Device Hub (`views/sidebar.rs`) | Removed the wrapped second header row (Kill ADB/Refresh are compact icon actions with tooltips/aria), moved Go Wireless inline as a compact icon action (device cards are 2 rows), removed decorative tip bullets, compacted the file-drop card, removed duplicate pairing labels, disabled Connect/Pair while fields are empty, kept the Connect label with spinner, shortened history rows to the IP, and added ellipsis/focus distinction for device rows. |
| Control panel (`views/control_panel.rs`) | Removed the redundant capture-source label so tabs fit at the 960 px minimum; one-line inline camera device/refresh row; removed dead "New" badge and nested camera-mic panel; single-line VSync/ignore-constraints switches; wrapper-friendly headers; desktop 4-column performance grid and camera 3-column grid; stable help IDs; visible invalid background-color error; accent text contrast and unified toggle style. |
| Right column (`views/behavior.rs`) | One-line inline audio codec/source rows without indentation; borderless audio-unavailable notice; one-line record path row; shortcut tiles are compact single-line icon + key with restored tooltips; shortcuts hidden in windowless Microphone mode. |
| Console (`views/log_panel.rs`) | Report action gained tooltip/accessibility label; accent contrast fix; verified header/actions fit at narrow width. |
| Overlays (`views/overlays.rs`) | Alert simplification retained (no category badge/extra close X); removed redundant separators in settings/help/about/alerts; onboarding hides download copy once ready; help steps grouped; about footer compact; settings actions grouped; modal padding compacted; settings popover focus-trapped. |
| Widgets / theme (`widgets.rs`, `theme.rs`, `combos.rs`) | Switch rows are one line with inline hint support, label ellipsis and label tooltip; combos have wrapper names for accessibility and ellipsis safety; accent-text token improves dark-mode text contrast; hover/active color variants added without changing the base palette; keyboard/select behavior preserved. Added `theme_switch.rs`, a native GPUI port of the Uiverse theme switch by mamyapro123 (MIT) with the exact CSS timing, palette, hover behavior and sketchy outline, scaled to the compact toolbar size next to the System button. |
| Controller (`app.rs`, `capability_policy.rs`) | Persisted preferences are preserved across startup and device/scrcpy changes (unsupported values only stripped from `effective_config`; combo sync shows fallback without dirtying config). Fixed device-list error leaving stale selection and the 40 ms probe storm. Added request generations for scrcpy checks, camera option listing and scrcpy update checks; coalesced overlapping automatic polls; handled camera refresh failures and retry backoff; merged capability retries; fixed notification key/grace/friendly-name handling and background update notification; normalized virtual-display names; guarded concurrent starts/cleanup; fixed macOS/native close quit; extended modal/settings focus. |
| Core (`openscrcpy-core`) | Fixed scrcpy `--help` parsing for optional-argument options (`--new-display[=...]`, `--tcpip[=...]`) that previously registered as `new-display[` and falsely disabled Desktop mode. Hardened `external_url` authority parsing (rejects userinfo/`\`/bad ports, parity copy in `src-tauri`). Fixed scrcpy 5.1 camera FPS `fps={…}` parsing, ignored `(access denied)` and bracketed logs, skip blank Android prop lines. Added backend Android 13 gate for `playback`/`--audio-dup`. Range-normalized bitrate/FPS; validated custom absolute scrcpy paths; pairing code validation; IPv6 ADB addresses; empty quoted args; WLAN IPv4 validation; atomic mic-sink release; pure-HID wake screen-off exclusion; exact-cap process truncation; renderer detection requires successful help and stops at the next option; C1 control sanitization; notification key/label split; storage redaction/skip fixes; symlink hardening in downloads; host audio-codec value gating; optional field serialization fix. |
| Platform (`openscrcpy-platform`) | Capability probes only mark encoders/cameras probed on successful, recognized output. Session replacement supersedes the old generation first and refuses duplicate spawn if the old session never stops; clears shared PIDs when children are reaped/terminated; teardown cancels pending start tokens; Linux-only mic cfg fixed; tray disable is a no-op on non-Linux; custom paths canonicalized; storage writes fsync on Unix; updater only trusts `APPIMAGE` from an AppImage mount; pairing validates codes/addresses; mock-session test made hermetic; GPUI CI/release run npm tests (updater/locale/version parity). |
| i18n / docs / gates | Added `controlPanel.backgroundColorInvalid` in all 8 locales and regenerated JSON; updated migration counts (202 Rust tests) and option-audit claims. |

## Visual validation (Xvfb, fake adb/scrcpy)

Verified dark and light main windows, Android 10 device (disabled Camera/Mic
tabs + audio notice), camera/desktop/microphone tabs, settings popover, narrow
1000×800 window and RTL Arabic. Captures in `/tmp/opencode/redesign/v2_*.png`.
At 1280×900 the right column fits all three cards; at 1000×800 tabs fit and
truncation uses ellipsis.

## Residual notes / follow-ups

- Some blocking host integrations (`xdotool`/`osascript`, KWin D-Bus, `pactl`,
  notification backend) still run synchronously or without a hard timeout on
  slow compositor/daemon failure; wrapping them with bounded async timeouts is
  the next platform-hardening step.
- Single-instance Unix acquisition remains check-then-bind; a lock-file based
  guard (and Windows named mutex) would close the launch race.
- `output_with_timeout` still collects unbounded output for the few non-capped
  probe/help calls (exact-cap truncation bug was fixed); adding the capped
  reader to all probes is a bounded follow-up.
- Windows update replacement and full cross-platform compile checks could not
  be exercised in this Linux environment.
- Legacy Svelte/Tauri UI and its tests were not refactored in this pass.
