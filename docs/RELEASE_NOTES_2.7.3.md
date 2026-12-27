## OpenScrcpy 2.7.3 — Cleaner About icon and update card

This patch polishes the About modal and keeps the inline update flow compact
and unobtrusive.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.7.3_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.7.3_macos-universal.dmg`, `OpenScrcpy_2.7.3_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.7.3_windows-x64-setup.exe`, `OpenScrcpy_2.7.3_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS 3.13.0 installer and a portable
zip and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Cleaner About icon**: removed the decorative 72×72 surface/border/shadow
  behind the app icon so only the icon itself is shown, at full 72px size.
- **Compact update card**:
  - Release notes are collapsed by default and only expanded when clicking
    **Release notes**; the compact card shows the update header and actions
    immediately.
  - Added localized show/hide release-notes labels across all 8 locales
    (529 keys with key/placeholder parity).
  - Expanded notes retain internal scrolling and keyboard support.
  - Release notes reset to collapsed when the About modal closes or a new update
    is detected.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --locked --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --locked --workspace` — **305 tests** (163 core +
  68 platform [56 unit + 1 device-tools + 7 mock-binary + 4 wireless-connect] +
  74 GPUI)
- `cargo build --release --locked -p openscrcpy-gpui`
- CI matrix: Linux, Windows and macOS
