## OpenScrcpy 2.2.0 — Cobalt Workbench & device-aware options (Linux, stable)

Feature release of the native Rust/GPUI desktop shell. It combines the new
"Cobalt Workbench" design system with pre-connection device capability
detection and a complete option audit across Mirror, Camera, Desktop and
Microphone modes.

### Highlights

- **Cobalt Workbench design system**
  - Three-layer token architecture (primitives → semantic tokens → GPUI Kit
    projection) with refined light/dark palettes preserving the
    `#3B5CF6` brand identity and an invariant dark terminal.
  - Bundled **Inter Variable** font (SIL OFL), a 6/8/12 px radius scale,
    consistent spacing/type hierarchy and restyled GPUI Kit components
    (`Resizable`, `StatusBar`, `Accordion`, `GroupBox`, `InputGroup`,
    `Skeleton`, `Badge`, `DescriptionList`, `Combobox`, `Toolbar`, `Alert`,
    `Progress`, `Spinner`, `Kbd`, `Empty`, `Tag`, `Slider`, `Switch`).
  - Updated layout: 48 px title bar, resizable three-pane workbench with
    responsive widths for narrow windows, compact device hub, grouped mode
    panels, docked console and collapsible inspector. Arabic RTL mirrors panes,
    borders and controls.

- **Device capabilities detected before connecting**
  - Selecting a phone in the HUD now probes its Android SDK/release,
    `scrcpy --list-encoders` codecs and (Android 12+) `scrcpy --list-cameras`
    metadata (facing, sensor size, declared FPS list and zoom range).
  - The device card shows the detected Android version, and probes are cached,
    retried on failure and invalidated when the scrcpy binary changes.
  - Unsupported capture modes are disabled with an inline explanation:
    Camera requires Android 12+ and a detected camera, Desktop requires
    Android 10+ (and scrcpy `--new-display`), Microphone requires Android 11+
    and audio forwarding requires Android 11+ (playback source and duplicate
    audio require Android 13+).
  - Option lists are filtered per device and per scrcpy build: video/audio
    codecs, audio sources, microphone source/codecs, camera lenses/FPS/zoom,
    render drivers, flex display, virtual-display name, background colour,
    camera torch/zoom/aspect, audio duplicate/require-audio, recording, HID
    inputs and other host flags. Persisted stale selections are reset and
    unsupported flags are stripped from the effective start config.

- **Option audit and backend fixes**
  - Camera tab no longer renders a duplicate codec selector.
  - Desktop mode no longer silently drops the Rotation field.
  - Pure HID / OTG now disables unselected inputs instead of always enabling
    both keyboard and mouse; HID flags no longer leak into camera/desktop
    sessions.
  - Backend enforces Android camera/desktop/microphone version floors before
    spawning (`apply_android_mode_gate`) in addition to the audio gate.
  - Microphone RNNoise denoise is Linux-only; camera zoom is clamped to the
    lens-reported maximum and hidden for fixed-zoom lenses.
  - Option-by-option capability gating is enforced by the GPUI shell and core
    validators.

### Reliability & accessibility

- Focus-trapped modals with focus restore, keyboard-operable searchable
  comboboxes, labelled sliders, `Role::Log` console with sticky tail and live
  badge, and semantic roles on interactive lists.
- WCAG AA contrast verified for semantic token pairs in light and dark themes.
- Localisation maintained across all 8 locales (including new capability
  messages); generated locale JSON is byte-checked against TS sources.
- Dead/duplicate code removed and capability policy extracted from `app.rs`
  into `capability_policy.rs` with pure parsing/policy in `openscrcpy-core`.

### Downloads

- **Linux x86_64**: `OpenScrcpy_2.2.0_amd64.AppImage`,
  `OpenScrcpy_2.2.0_amd64.AppImage.sig` and `SHA256SUMS.txt`.

### Validation

- `cargo fmt --all -- --check` — clean
- `cargo clippy --workspace --all-targets -- -D warnings` — clean
- `cargo test --workspace` — **191 tests passing** (116 core + 39 platform
  [35 unit + 4 mock-binary integration] + 36 GPUI headless/UI)
- `npm test` — **209 tests / 36 files**
- `node scripts/extract-locales.mjs --check` — 8 locales byte-identical
- Visual states verified under Xvfb: populated HUD with multiple devices,
  light/dark themes, Mirror/Camera/Desktop/Microphone, wireless/mDNS and
  pairing modal, running session, settings/help/about/onboarding modals,
  loading skeleton, empty state, narrow 960×660 window, Arabic RTL and an
  Android 10 device showing disabled Camera/Microphone tabs and the inline
  audio-unavailable notice.
- The AppImage is signed with the project Minisign key and a version-bound
  trusted comment for in-app updates.
