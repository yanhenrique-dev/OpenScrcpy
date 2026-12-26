## OpenScrcpy 2.7.1 — Contrast, console and settings polish

This release polishes the GPUI shell with accessibility contrast fixes, a
cleaner console and more compact settings controls.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.7.1_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.7.1_macos-universal.dmg`, `OpenScrcpy_2.7.1_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.7.1_windows-x64-setup.exe`, `OpenScrcpy_2.7.1_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS 3.13.0 installer and a portable
zip and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Accessible button contrast**:
  - Solid semantic buttons now use dedicated fills instead of the lighter
    status text tokens, fixing the low-contrast **Encerrar Sessão** button.
  - `danger`, `success`, `warning`, `info` and `primary` buttons now meet WCAG
    AA (4.5:1) in normal, hover and active states in both dark and light themes,
    with a regression test covering all variants.
- **Console and settings cleanup**:
  - Per-line copy actions in the system console are revealed only when the log
    row is hovered or the button is focused, removing the repeated column of
    copy icons while keeping the header copy-all action.
  - The language picker is now a searchable combobox matching the other config
    selects, filtering locales as you type and updating the UI immediately.
    Escape closes the open language dropdown before closing the settings menu.
  - Folder, reset, help and About actions now sit aligned inside the
    **Configuração do Motor** header as compact ghost buttons.
- **Regression coverage**:
  - Added WCAG contrast coverage for semantic buttons in both themes and
    updated component/UI tests for the language combobox, Escape handling and
    hover/keyboard-only per-line copy actions.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **290 tests** (159 core + 62 platform
  [50 unit + 1 device-tools + 7 mock-binary + 4 wireless-connect] + 69 GPUI)
- `cargo build --release --locked -p openscrcpy-gpui`
- CI matrix: Linux, Windows and macOS
