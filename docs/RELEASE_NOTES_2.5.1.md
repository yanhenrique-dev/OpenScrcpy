## OpenScrcpy 2.5.1 — In-app updater fix

Fixes the Linux in-app updater failing before download with:

```
Could not determine the AppImage path; download the update from the releases page.
```

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.5.1_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.5.1_macos-universal.dmg`, `OpenScrcpy_2.5.1_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.5.1_windows-x64-setup.exe`, `OpenScrcpy_2.5.1_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS installer and a portable zip
and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Robust AppImage target detection**: the updater now resolves the backing
  AppImage through `APPIMAGE`, the runtime `ARGV0`/`OWD` variables and
  `/proc/self/mountinfo` (handling relative paths, symlinks and escaped
  spaces), and recognises `--appimage-extract-and-run`/`APPDIR` launches so it
  replaces the real AppImage instead of a temporary extracted binary.
- **Fallback when the original AppImage was moved or deleted**: if the target
  cannot be resolved after launch, the verified update is saved under the
  release asset name in Downloads (or the home folder/app data/temp) and the
  app restarts from that file.
- **Explicit restart target**: the installed update path is passed to the
  restart helper, so rebuilt binaries and fallback downloads launch the file
  that was actually installed.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **238 tests** (132 core + 56 GPUI +
  46 platform unit + 4 mock-binary integration)
- `GPUI CI` Linux, Windows, macOS + multi-platform `GPUI Release CI`
