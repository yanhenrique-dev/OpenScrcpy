## OpenScrcpy 2.2.3 — Component audit, compact UI refinement and reliability hardening (Linux, stable)

Audit and refinement release on the restored classic GPUI front-end.

### UI refinement (compact, minimal, same classic layout)

- **Always-on UI refinement skill** committed at `.opencode/skills/ui-refinement/SKILL.md` and loaded via `.opencode/opencode.json` / `AGENTS.md`.
- **One-line-first layout**: Device Hub header actions as compact icons with tooltips; device cards compressed to two rows with inline Go Wireless action; pairing form duplicate labels removed; file-drop card compacted; shortcut tiles now single-line icon + key with tooltips; VSync/Ignore Constraints single-line; audio codec/source selects inline; record path in one row; camera device + refresh on one row; settings/help/about/alerts separators removed.
- **Minimal chrome**: removed decorative bullet dots, nested camera-mic panel, dead “New” badge, redundant capture-source label (tabs now fit at 960 px), and redundant dividers.
- **Accessibility & polish**: ellipsis on long labels, label/switch tooltips, accessible combobox names, visible invalid background-color error, settings-popover focus trap, dark-mode accent text contrast, button hover/active states, distinct device-row focus.

### Correctness, security and reliability fixes

- **Preferences preserved** across phones/scrcpy versions; unsupported values are stripped only in `effective_config` (no longer erased from persisted config).
- **Device capabilities**: real scrcpy 5.1 `fps={…}` camera metadata parsing; `(access denied)` and bracketed logs treated as unknown; failed probes retry with backoff and merge with cached fields; device-list errors clear stale selection and stop the probe loop.
- **Backend gates**: Android 13 floor enforced for `playback` audio and `--audio-dup`; custom scrcpy paths validated (absolute + canonicalized); pairing codes validated; IPv6 ADB addresses accepted; pure-HID wake-before-screen-off excluded; host audio-codec value gating; config range normalization for bitrate/FPS.
- **Async & lifecycle**: generation tokens for scrcpy check/list/update replies; coalesced automatic device polling; camera-refresh failure handling and retry backoff; stale PIDs cleared after reaping/termination; safe session replacement (refuses duplicate spawn if old session will not stop); pending starts cancelled on teardown; notification key/grace uses serial while displaying friendly name; background update notification retries; macOS/native close quits app.
- **Hardening**: external URL authority parsing rejects userinfo/backslash/bad-port bypasses (core + legacy Tauri parity); diagnostic redaction covers bare IPv6; storage writes fsync on Unix; updater only trusts `APPIMAGE` when running from an AppImage mount; download copy rejects symlinks; exact-cap process output no longer marked truncated; CI GPUI workflows run npm version/parity tests.

### Downloads

- **Linux x86_64**: `OpenScrcpy_2.2.3_amd64.AppImage`,
  `OpenScrcpy_2.2.3_amd64.AppImage.sig` and `SHA256SUMS.txt`.

### Validation

- `cargo fmt --all -- --check` — clean
- `cargo clippy --workspace --all-targets -- -D warnings` — clean
- `cargo test --workspace` — **202 tests passing** (125 core + 39 platform
  [35 unit + 4 mock-binary integration] + 38 GPUI UI/unit)
- `npm run lint` — 0 errors/warnings
- `npm test` — **209 tests / 36 files**
- `node scripts/extract-locales.mjs --check` — 8 locales up to date
- Xvfb visual verification: dark/light main window, Android 10 device
  (disabled Camera/Mic tabs + audio notice), camera/desktop/microphone tabs,
  settings popover, narrow 1000×800 layout and RTL Arabic.
- Component-by-component audit recorded in `docs/GPUI-COMPONENT-AUDIT.md`.
- The AppImage is signed with the project Minisign key and a version-bound
  trusted comment for in-app updates.
