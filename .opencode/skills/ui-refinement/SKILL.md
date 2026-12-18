---
name: UI Refinement
description: ALWAYS use this skill for any change, review or audit of the OpenScrcpy user interface (GPUI views, widgets, root, theme, combos and modals; legacy Svelte UI if touched). Defines the always-on refined standard: slightly more compact, visually minimalist, reorganization-first — prefer one-line rows over two-line stacks, remove redundant chrome, preserve the classic layout, behavior, capability gating, accessibility and tests.
---

# UI Refinement — always active

This skill is loaded on every session for this repository. Apply it whenever a
UI file is read, reviewed, planned or edited. The rule applies to the active
GPUI shell (`crates/openscrcpy-gpui/src/views/*`, `root.rs`, `widgets.rs`,
`theme.rs`, `combos.rs`) and to the legacy Svelte shell (`src/components/*`)
only when that shell is touched.

## North star

Refine and reorganize; do not redesign. The classic compact GPUI front-end is
the reference (three columns, cards, original palette and typography, settings
inside the gear popover). The result should be **a bit more compact, visually
minimalist, and minimally different**: same features, same identity, fewer
stacked lines and less redundant chrome.

- Do not introduce a new visual language, fonts, gradients, illustrations,
  global re-themes or large structural rewrites.
- Do not change palette, radii or font sizes globally. Use existing tokens and
  widgets from `widgets.rs` (`card`, `panel`, `inset`, `label_text`,
  `caption_text`, `switch_row`, `status_tag`, `help_button`, `combo_row`).
- Prefer removing/reorganizing an element over adding another one.

## Hard rules

### 1. One line by default

If a label, value, short hint, badge or action fits horizontally at the
supported minimum width, keep it on **one row**. Do not stack a caption under
a one-line label when it can sit inline next to it or move to a tooltip.

Two lines are justified only when:

- the text genuinely wraps at the minimum column width (side columns are
  `min 250px`, window minimum ~960px);
- it is a text input/combobox label that must sit above its field; or
- it is dialog/onboarding prose, an error message, or a multi-line log entry.

Concrete patterns to prefer:

- Switch rows: `label` left, switch right, one row — `hint: Some(..)` only for
  real short qualifiers (`Anti-tearing`, `v4.1`). Move long hints into the
  existing tooltip; keep short hints inline when safe.
- Label + slider/value: label and current value on the same row; slider below.
- Card/section headers: title + status tags/actions on the same row; do not
  add a divider unless the card contains several independent groups.
- Device cards: name + battery on line 1; transport chips + Android version on
  line 2. Avoid a third full-width row when the action can be an inline compact
  button or the card would exceed two rows.
- Shortcut tiles: compact grid; icon + key on one line per tile where readable.
- Promo/help/empty panels: one compact horizontal row (small inline icon,
  title/caption, action) instead of a tall centered stack.
- Modals/alerts: icon + title, message, compact footer; no category badge or
  extra close `X` (already removed in 2.2.2).
- Console header: title + actions on one row; icon-only actions with tooltips.

### 2. Remove redundant chrome

Delete or collapse:

- cards or `inset()` wrappers nested inside another card without purpose;
- duplicate dividers, spacer rows and decorative icon tiles;
- labels/tags that restate state already conveyed by an icon or switch;
- extra indentation for nested fields (e.g. audio codec/source) when it only
  narrows content.

Minimalism comes from spacing, alignment and grouping — not from adding
borders, shadows or new components.

### 3. Density and spacing

- Side-column cards: `p_3` (12px), `gap_2`/`gap_3`; reserve `p_4` for wide
  emphasis surfaces. Main cards: `p_3` or `p_4`.
- Switch rows: vertical padding 4px, minimum height ~28–32px; switches keep
  their 24px hit area.
- Inputs/comboboxes: keep 32px height. Primary buttons full width in the
  center column; compact buttons in headers/footers.
- Type scale stays: 13px labels/body, 11px captions, 16px modal titles, 17px
  brand; do not add new sizes.
- Column gap `gap_4`–`gap_6`, card gap `gap_3`; keep vertical rhythm even.

### 4. Preserve behavior and contracts

Never change during a UI refinement unless the task explicitly asks:

- config keys, option gating/reconciliation (`capability_policy.rs`) and
  device capability semantics;
- element IDs/test IDs (`test_support`), accessibility roles/labels/focus
  order/tab stops and keyboard shortcuts;
- i18n keys and all 8 locales; no hardcoded user-facing strings;
- RTL-safe spacing (`ms`/`me`/`ps`/`pe`, `flex_row_dir`).

If a compact layout requires moving an element, update its tests and verify
keyboard/focus order still make sense.

### 5. Reuse and refactor

When a header/row pattern is repeated across views, extract a small helper in
`widgets.rs` instead of copy-pasting a slightly different stack. Keep render
functions readable; group related children in a local helper when it removes
repetition with a concrete cost.

## Review checklist (apply before finishing any UI change)

1. Does every changed row fit on one line at 1280px and at the minimum 960px
   width? At 250px side columns, does it still wrap cleanly without clipping?
2. Did any stacked two-line block remain that could be one line?
3. Were any redundant borders, dividers, wrappers, badges or labels removed?
4. Did the classic palette/typography/layout stay intact?
5. Are capability gating, IDs, accessibility and locale parity unchanged green?
6. Visual check: dark + light, main window, Android 10 device (disabled
   tabs/audio notice), settings popover, alert/modal, narrow width, RTL.
   Use `/tmp/opencode/redesign/capture.sh` when present (after building
   `cargo build --release -p openscrcpy-gpui`), otherwise another Xvfb setup.

## Required validation

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -D warnings`
- `cargo test --workspace`
- `npm run lint`, `npm test`, `npm run check:locales` when locales or legacy
  Svelte files changed.
- Build and capture screenshots for visual changes; compare before/after.
