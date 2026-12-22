## OpenScrcpy 2.6.2 — Automatic startup retry for scrcpy sessions

Makes the first session after a wireless connection recover by itself when
scrcpy aborts before establishing the server connection, and removes a
spurious microphone default-source warning.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.6.2_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.6.2_macos-universal.dmg`, `OpenScrcpy_2.6.2_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.6.2_windows-x64-setup.exe`, `OpenScrcpy_2.6.2_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS installer and a portable zip
and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Automatic retry for transient scrcpy startup failures**:
  - If scrcpy exits before connecting to the device server (for example
    `Aborted` + `ERROR: Server connection failed` on the first launch right
    after a wireless attach), the session is respawned automatically up to two
    times with the same options, 800 ms apart.
  - The retry keeps the microphone sink and default-source state intact, does
    not emit an intermediate `running=false`, and reacts to Stop/cancel and to
    session replacements.
  - A codec already chosen by the automatic audio fallback is preserved across
    startup retries.
  - If all three attempts fail, the session ends with a clear message:
    `scrcpy could not connect to the device server after 3 attempts.`
- **Microphone default-source restoration**:
  - When the saved input is already active again (including the
    `@DEFAULT_SOURCE@` alias restored by PipeWire/WirePlumber), OpenScrcpy no
    longer logs a false "Default source changed by another app" warning.
  - Genuine source changes made by another app are still respected.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **263 tests** (142 core + 62 GPUI +
  47 platform unit + 1 device-tools integration + 7 mock-binary integration +
  4 wireless-connect integration)
- `cargo build --release --locked -p openscrcpy-gpui`
- `GPUI CI` Linux, Windows, macOS + multi-platform `GPUI Release CI`
