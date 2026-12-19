## OpenScrcpy 2.1.1 — Native GPUI shell (Linux, stable)

This is the final Linux release of the native Rust/GPUI desktop shell. The
Svelte/Tauri implementation remains in the repository as the behavioural
reference; Windows and macOS builds remain available in the previous `v2.0.0`
release.

### Highlights

- **Native GPUI 0.10 shell** with a custom client-side title bar and window
  controls (Wayland CSD), mirror, camera, virtual-display and microphone modes.
- **Signed in-app updates**: the Linux AppImage and its `.AppImage.sig`
  sidecar are signed with the project Minisign key and a version-bound trusted
  comment. The app downloads, verifies, atomically replaces the AppImage and
  restarts automatically.
- **Accessibility**: focus trap/Tab cycling inside every modal with focus
  restore on close, keyboard-operable select triggers and toggle buttons,
  labelled sliders, `Role::Log` console with autoscroll and live pulse, and
  colour-mode `TabBar` with roving tab order and arrow-key navigation.
- **Contrast (WCAG AA)**: dark-mode primary/on-primary and light-mode
  primary/status tokens corrected, and interactive control borders moved to a
  3:1 token while decorative borders stay subtle.
- **RTL**: shell columns, header, sidebar, control panels, console and overlay
  menus use logical layout helpers; Arabic mirrors the whole interface.
- **Reliability fixes**: pairing modal upgrades to the mDNS pairing service and
  refreshes every 2 s while waiting; discovery ignores stale responses and
  settles after connect/pair/download; config debounce persists reliably;
  window geometry saves on every quit path and restores maximized state;
  window-wide drag-and-drop; console behaviour and clipboard feedback parity.
- **Localisation**: update-install strings added to all eight locales plus
  localised tooltip help and fallback labels.

### Downloads

- **Linux x86_64**: `OpenScrcpy_2.1.1_amd64.AppImage`,
  `OpenScrcpy_2.1.1_amd64.AppImage.sig` and `SHA256SUMS.txt`.

### Notes

- On first launch OpenScrcpy downloads the scrcpy core binaries
  (Android SDK/adb/scrcpy), as in previous versions.
- Verified on X11 (Xvfb), Sway headless and KWin Wayland headless (`--virtual`),
  including light/dark themes, Portuguese and Arabic RTL, PipeWire/SDL3
  virtual-mic routing, the KWin window-position D-Bus service and the signed
  update manifest.
- 156 automated tests passing (`cargo clippy -D warnings` clean).
