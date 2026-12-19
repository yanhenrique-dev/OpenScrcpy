## OpenScrcpy 2.5.0 — Polished settings/buttons, tray-only background mode and CI fix

UI refinements, a proper hide-to-tray background mode and more reliable CI
since v2.4.0.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.5.0_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.5.0_macos-universal.dmg`, `OpenScrcpy_2.5.0_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.5.0_windows-x64-setup.exe`, `OpenScrcpy_2.5.0_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS installer and a portable zip
and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Settings popover**: removed the redundant System color-mode button (the
  light/dark switch is now the only color control) and rebalanced the padding,
  section rhythm and language-grid spacing.
- **GPUI Kit Button usage**: default neutral buttons now use the kit's built-in
  border (with `theme.input` mapped to the border palette), the USB/Wi-Fi
  transport switch uses an outline `ButtonGroup`, external links use the `link`
  variant, toggle buttons use `selected`/`toggled`, icon-only actions use
  border-aware `small` buttons, and icons use `IconName` so the kit sizes and
  colors them automatically.
- **Background mode hides to tray**: closing the window with “Keep running in
  the background” enabled now removes it from the taskbar instead of merely
  minimizing. On KDE Plasma (Wayland and X11) KWin scripting skips the
  taskbar/pager/switcher and minimizes; on other X11 sessions `xdotool`
  unmaps/maps the window. Tray “Show” and relaunching the app restore it;
  “Quit” still stops sessions and exits.
- **CI reliability**: GPUI CI's macOS job now verifies the universal app and
  zip without creating the disk-heavy DMG (the tag release workflow still
  builds and verifies the DMG). Release packaging gives `hdiutil create` an
  explicit image size with headroom over the payload (and frees the build tree
  and Cargo caches first on CI), resolving the
  `hdiutil: create failed - No space left on device` failures.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **234 tests** (132 core + 55 GPUI +
  43 platform unit + 4 mock-binary integration)
- `cargo build --locked -p openscrcpy-gpui` and Xvfb runtime smoke tests
- `GPUI CI` Linux, Windows and macOS jobs + multi-platform `GPUI Release CI`
