# OpenScrcpy GPUI design system ("Cobalt Workbench")

This document describes the visual language of the native Rust/GPUI shell.
The Tauri + Svelte UI remains the behavioural reference, while the GPUI shell
owns its own token architecture, typography and component composition.

## Layout

The workspace is a three-pane, resizable workbench inside a custom title bar:

```
┌──────────────────────────────────────────────────────────────┐
│ TitleBar 48 px — brand · update affordance · settings       │
├───────────────┬──────────────────────────────┬───────────────┤
│ Device hub    │ Capture source tabs          │ Inspector     │
│ ~284 px       │ Engine configuration         │ ~304 px       │
│ device rows   │ (scrollable)                 │ Accordion:    │
│ wireless form │ Start/Stop action bar        │ App · Session │
│ file drop     │ System console (dark, docked)│ Shortcuts     │
├───────────────┴──────────────────────────────┴───────────────┤
│ StatusBar 28 px — engine status · version · active device    │
└──────────────────────────────────────────────────────────────┘
```

- **Responsive:** below 1120 px viewport width the side panes tighten to
  248 px (sidebar) and 264 px (inspector), the centre gutter drops from 24 to
  16 px, and long labels truncate with ellipsis instead of clipping.
- **RTL:** `LayoutDirection::Rtl` (Arabic) mirrors panel order (device hub on
  the right, inspector on the left), logical borders, icon/text order and
  navigation. Arabic sidebar copy gets a wider default pane (320 px) so longer
  phrases do not clip.
- **Capability-aware options:** the selected device card shows its Android
  version; unsupported capture modes are disabled with an inline reason and
  obsolete options (codecs, audio sources, camera controls, host flags) are
  hidden or disabled. See `docs/GPUI-OPTIONS-AUDIT.md`.
- **Pane resizing:** GPUI Kit `Resizable` (`h_resizable` + `resizable_panel`)
  keeps fixed side panes and a flexible centre pane with sensible min/max
  ranges.

## Typography

- Bundled typeface: **Inter Variable** (`crates/openscrcpy-gpui/assets/fonts/
  InterVariable.ttf`, SIL OFL). Registered once via `theme::init_fonts` and
  applied as `Inter Variable` in the GPUI Kit theme.
- Console and version labels use the theme monospace family for alignment.
- Hierarchy (px / line-height / weight):
  - Modal title: 16 / 22 / semibold
  - Page/section title: 15 / 20 / semibold
  - Field/group label: 13 / 18 / medium
  - Default body: 13 / 1.25
  - Caption/help: 11.5 / 16 / normal
  - Group label: 12 / 16 / semibold
  - Status bar/status tags: 11 → 10.5
- Long single-line labels use ellipsis; descriptions wrap instead of clipping.

## Spacing and radii

- Spacing scale: **8 · 12 · 16 · 20 · 24 px** (`theme::SPACE_2` …
  `SPACE_6`), with 4 px/32 px used for compact gaps and large drop targets.
  Panes use 16 px padding (24 px centre gutter on wide windows).
- Radii: **6 px** controls/chips, **8 px** inputs, panels and tiles,
  **12 px** cards, console and modal surfaces.
- Borders are hairline (`1 px`) and token-based; focus rings use the focus
  token so they remain visible in both themes.

## Color architecture

Three layers in `crates/openscrcpy-gpui/src/theme.rs`:

1. **Primitives:** neutral, cobalt and status ramps expressed as hex values.
2. **Semantic tokens (`Tokens`):** surfaces (`bg_base`, `bg_surface`,
   `bg_surface_alt`, `bg_input`, `bg_hover`), text (`text_base`,
   `text_secondary`, `text_muted`, `on_primary`), borders (`border_subtle`,
   `border_base`, `border_strong`, `focus_ring`), brand (`primary`,
   `primary_hover`, `primary_active`, `primary_text`, `primary_soft`,
   `primary_soft_border`), status pairs (info/ok/warn/err + soft backgrounds)
   and terminal colors (`log_*`).
3. **GPUI Kit projection (`apply_color_mode`):** maps tokens onto the GPUI
   Kit theme (`Theme::update`) so built-in controls share the palette.

Brand identity is preserved: primary `#3B5CF6` (cobalt) with light `#EEF2FF`
soft fill; on-primary text `#FAFAFA`.

### Light palette ("Porcelain")

| Role | Hex |
| --- | --- |
| canvas / surface / surface-alt | `#F4F5F8` / `#FFFFFF` / `#F8F9FB` |
| hover / input | `#F1F3F7` / `#FFFFFF` |
| text / secondary / muted | `#12151C` / `#475061` / `#546072` |
| borders subtle / base / strong | `#E8EBF1` / `#DCE1E9` / `#7A879A` |
| primary / hover / active | `#3B5CF6` / `#2F4BD8` / `#263DB5` |
| primary text / soft / soft border | `#2B46C9` / `#EEF2FF` / `#C1CEFF` |
| status ok / warn / err | `#157A43` / `#8A5600` / `#B42318` |

### Dark palette ("Graphite")

| Role | Hex |
| --- | --- |
| canvas / surface / surface-alt | `#0F1218` / `#171B23` / `#1D222C` |
| hover / input | `#232936` / `#11151C` |
| text / secondary / muted | `#F4F6FA` / `#CFD5E1` / `#A3ADBF` |
| borders subtle / base / strong | `#222831` / `#2D3442` / `#65748C` |
| primary / hover / active | `#3B5CF6` / `#4D6BFF` / `#2F4BD8` |
| primary text / soft / soft border | `#A9BBFF` / `#1D2550` / `#2E3B72` |
| status ok / warn / err | `#7BE39A` / `#F2CE6E` / `#FFA8A8` |

### Terminal (dark in both themes)

The system console stays dark to read like a terminal: background
`#0F131A` (dark mode `#0A0D12`), border `#252C38` (`#1F2530`), text `#E8ECF3`,
muted `#B8C2D2`, info `#C8D2FF`, warn `#F2D27A`, error `#FFC2C2`, ok `#A0F0B8`.
The command input follows the active theme surface so text/caret contrast is
correct in both modes.

### Contrast

WCAG 2.x ratios measured on the semantic pairs (light text ≥ 18:1, secondary
≥ 8:1, muted ≥ 6:1, primary-text ≥ 6.6:1, white on primary 4.97:1, strong
borders ≥ 3.6:1; dark equivalents 15.9 / 11.7 / 7.0 / 7.8 / 4.97 / 3.64:1).
`theme_tokens_preserve_brand_and_keep_text_contrast` asserts the key text and
primary pairs stay above 4.5:1. The `color-audit` palette review reported all
WCAG pairs passing; APCA remains advisory for muted captions and terminal
accents (notably small 11 px muted text in dark mode).

## Components

Views are composed from shared primitives in `widgets.rs` and GPUI Kit
components:

- **Shell:** `TitleBar`, `Resizable` (`h_resizable`), `StatusBar`.
- **Inspector:** `Accordion` (multiple open by default: App, Session,
  Shortcuts) containing `Switch`, `Combobox`, `Kbd`.
- **Centre:** `TabBar` (capture source pills), `GroupBox` (input enhancements,
  camera controls, virtual display, mic bridge), `InputGroup`, `Combobox`
  (searchable), `Slider`, `Switch`, `Tag` status pills, `Alert` inline errors,
  `Progress`, `Spinner`, `Skeleton` loading rows, `Toolbar`.
- **Sidebar:** custom device hub rows (focusable, keyboard-activated,
  `Role::Group`/button semantics, battery icon/label, transport chips),
  `Empty` state, `TabBar` (USB / Wireless), `InputGroup` forms, `Alert` for
  connect/pair errors, file-drop target.
- **Console:** `Badge` live dot on the terminal icon, `Toolbar` actions,
  sticky log viewport (`Role::Log`), monospace entries, command input.
- **Overlays:** focus-trapped modal panels for onboarding, pairing, help,
  about and alerts. About uses `DescriptionList` for version/engine/platform/
  license; alerts use `Progress` for blocking update installs.
- **External links:** use GPUI Kit's `Button::link` variant (visible link
  styling with `Role::Link` and keyboard focus). The standalone `Link` element
  in 0.10.0 is mouse-only, so it is intentionally not used for actions that
  need keyboard access.

## Validation

- Headless GPUI tests (`crates/openscrcpy-gpui/src/tests.rs`) cover capture
  modes, combobox search, switches, language/theme switching, focus traps,
  modal stacking, alert/update flows, log scroll stickiness, pairing code
  limits, RTL locale setup, timers and error boundary export.
- Visual states captured under Xvfb (`xdotool` + `import`) during the redesign:
  populated hub with multiple devices/battery/error badge, light + dark,
  mirror/camera/desktop/mic, wireless tab with discovered mDNS devices,
  pairing modal, running session (active badges + stop bar + console logs),
  settings menu, help/about modals, onboarding modal, loading skeleton, empty
  state, narrow 960×660 window and Arabic RTL (dark).
- Formatting/lint gates: `cargo fmt --all`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `npm test`,
  `node scripts/extract-locales.mjs --check`.

## File map

| File | Responsibility |
| --- | --- |
| `crates/openscrcpy-gpui/src/theme.rs` | primitives, semantic tokens, GPUI Kit projection, font init |
| `crates/openscrcpy-gpui/src/widgets.rs` | type scale helpers, `group_box`, switches, combobox wrappers, `join_sentence`, inline `Alert` errors, status tags |
| `crates/openscrcpy-gpui/src/root.rs` | shell, resizable panes, responsive/RTL layout, status bar, error boundary |
| `crates/openscrcpy-gpui/src/views/header.rs` | title bar brand, update affordance, settings trigger |
| `crates/openscrcpy-gpui/src/views/sidebar.rs` | device hub, wireless setup, mDNS pairing cards, drop target |
| `crates/openscrcpy-gpui/src/views/control_panel.rs` | capture modes, engine settings, action bar |
| `crates/openscrcpy-gpui/src/views/log_panel.rs` | dark console, toolbar, logs, command line |
| `crates/openscrcpy-gpui/src/views/behavior.rs` | inspector accordions (app/session/shortcuts) |
| `crates/openscrcpy-gpui/src/views/overlays.rs` | settings popover, modals, alerts |
| `crates/openscrcpy-gpui/src/capability_policy.rs` | mode/audio/codec/source capability rules, config reconciliation and effective start config |
| `crates/openscrcpy-core/src/device_caps.rs` | pure device capability parsers and Android version floors |
| `docs/GPUI-OPTIONS-AUDIT.md` | option-by-option audit and capability-gating matrix |
