## OpenScrcpy 2.2.2 — Cleaner alerts and device hub (Linux, stable)

Small UI polish release on the restored classic GPUI shell.

### Changes

- **Alert dialogs simplified**: removed the top category badge (`Aviso`,
  `Erro`, `Informação`, `Sucesso` and version eyebrow) and the extra `✕` close
  button. Dialogs now show only the status icon + title, message, optional
  progress bar and footer action buttons.
- **Device hub rows simplified**: removed the left smartphone icon tile and the
  running/ready status indicator (`● Pronto` / `● Ao Vivo`). Rows keep the
  device name, battery percentage, transport chips (`USB` / `Wi-Fi`), detected
  Android version and the `Ir para Wi-Fi` action.
- No changes to device capability detection, option filtering, backend fixes
  or the classic GPUI layout/theme restored in 2.2.1.

### Downloads

- **Linux x86_64**: `OpenScrcpy_2.2.2_amd64.AppImage`,
  `OpenScrcpy_2.2.2_amd64.AppImage.sig` and `SHA256SUMS.txt`.

### Validation

- `cargo fmt --all -- --check` — clean
- `cargo clippy --workspace --all-targets -- -D warnings` — clean
- `cargo test --workspace` — **190 tests passing** (116 core + 39 platform
  [35 unit + 4 mock-binary integration] + 35 GPUI UI/unit)
- `npm run lint` — 0 errors/warnings
- `npm test` — **209 tests / 36 files**
- `node scripts/extract-locales.mjs --check` — 8 locales up to date
- Xvfb screenshots verified for the simplified device hub and alert dialog.
- The AppImage is signed with the project Minisign key and a version-bound
  trusted comment for in-app updates.
