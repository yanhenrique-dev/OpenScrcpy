## OpenScrcpy 2.1.2 — Native GPUI shell (Linux, stable)

Maintenance release with a real-device session-stop fix and a front-end
refinement pass guided by the installed frontend engineering guidelines.

### Fixes

- **False stop timeout on KDE Wayland**: stopping a mirror session no longer
  reports `session did not stop within 3s` after the child has already stopped
  gracefully. Session completion is now published before the best-effort KWin
  D-Bus script cleanup (moved off the async worker), and the stop deadline is
  5 seconds with force-kill fallback for genuinely stuck children.

### Front-end refinements

- **Loading states**: Connect, Start Pairing, pairing confirmation and core
  download buttons keep their labels and show a spinner/progress instead of
  swapping to ellipsis labels.
- **Keyboard and forms**: Enter submits the sidebar IP-connect and pairing
  forms; connection and pairing failures now appear inline next to the form as
  alert regions (localized in all eight languages).
- **File drop card**: the whole card is clickable with a hover state, upload
  icon and a distinct keyboard-reachable "Choose files" action; window-wide
  drag-and-drop remains enabled.
- **Typography and targets**: UI copy uses typographic ellipses (…), help
  tooltips have 24×24 px targets and a 350 ms show delay, and transport chips
  meet the 24 px minimum height guideline.

### Downloads

- **Linux x86_64**: `OpenScrcpy_2.1.2_amd64.AppImage`,
  `OpenScrcpy_2.1.2_amd64.AppImage.sig` and `SHA256SUMS.txt`.

All 157 automated tests pass; the AppImage is signed with the project Minisign
key and a version-bound trusted comment for in-app updates.
