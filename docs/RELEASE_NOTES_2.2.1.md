## OpenScrcpy 2.2.1 — Classic GPUI front-end restored + device-aware options (Linux, stable)

Correction release. The v2.2.0 release introduced an unrequested full visual
redesign ("Cobalt Workbench"). This release restores the classic compact GPUI
front-end (cards, three-column layout, original palette/typography and console
placement) while keeping all functional improvements from v2.2.0.

### Front-end restored

- **Classic GPUI layout**: three scrollable columns, card-based device hub,
  engine configuration card, docked console, right-side behavior/shortcuts
  panels, error boundary and modal overlay styling from the previous stable UI.
- **Original theme and typography**: previous semantic palette (light `#EEEEEE`
  / `#FAFAFA`, dark `#202020` / `#323232`, cobalt `#3B5CF6`), 15 px base type,
  4/6 px radii and system fonts; the bundled Inter font and Cobalt design-token
  layer were removed.
- **Header controls inside the settings gear**: theme tabs, scrcpy engine
  status/actions (install, select folder, reset path, help, about) and language
  grid remain consolidated in the top-right settings popover.
- All older GPUI refinements remain: searchable comboboxes, inline connect/pair
  alerts, loading spinners, keyboard shortcuts/focus traps, RTL mirroring,
  tooltips and accessibility roles/labels.

### Device capabilities & option audit retained

- Pre-connection device probe (Android SDK/release, `--list-encoders` codecs,
  Android 12+ `--list-cameras` metadata) with cached/retried per-device results
  and automatic invalidation on scrcpy binary changes.
- Device card shows the detected Android version; unsupported capture modes are
  disabled with inline reasons (Camera Android 12+, Desktop Android 10+,
  Microphone Android 11+, Playback/audio-dup Android 13+).
- Obsolete options are filtered/reconciled: video/audio codecs, audio sources,
  microphone source/codecs, camera lenses/FPS/zoom, renderer, flex display,
  virtual-display name, background colour, camera torch/zoom/aspect, audio dup,
  require-audio, recording, HID and host flags; unsupported flags are stripped
  from the effective start config.
- Backend fixes retained: Android mode version gate before spawning, selective
  pure-HID/OTG inputs, no duplicate camera codec, correct Desktop Rotation row,
  Linux-only mic denoise/clamping of camera zoom.
- Capability gating is enforced by the GPUI shell and core validators.

### Downloads

- **Linux x86_64**: `OpenScrcpy_2.2.1_amd64.AppImage`,
  `OpenScrcpy_2.2.1_amd64.AppImage.sig` and `SHA256SUMS.txt`.

### Validation

- `cargo fmt --all -- --check` — clean
- `cargo clippy --workspace --all-targets -- -D warnings` — clean
- `cargo test --workspace` — **190 tests passing** (116 core + 39 platform
  [35 unit + 4 mock-binary integration] + 35 GPUI UI/unit)
- `npm test` — **209 tests / 36 files**
- `node scripts/extract-locales.mjs --check` — 8 locales byte-identical
- Xvfb visual verification: restored dark/light layout with multiple devices,
  device Android capability label, disabled Camera/Microphone tabs with reason
  line and audio-unavailable notice on Android 10, settings popover, console,
  modals and RTL Arabic.
- The AppImage is signed with the project Minisign key and a version-bound
  trusted comment for in-app updates.
