## OpenScrcpy 2.6.1 — Reliable wireless handoff and microphone bridges

Fixes the first-connection failures when moving a session from USB to Wi-Fi and
stabilizes long microphone bridge sessions.

### Downloads

| Platform | Assets |
| --- | --- |
| **Linux x86_64** | `OpenScrcpy_2.6.1_amd64.AppImage`, `.AppImage.sig` (Minisign, in-app updates) |
| **macOS 11+ universal** | `OpenScrcpy_2.6.1_macos-universal.dmg`, `OpenScrcpy_2.6.1_macos-universal.zip` |
| **Windows 10/11 x64** | `OpenScrcpy_2.6.1_windows-x64-setup.exe`, `OpenScrcpy_2.6.1_windows-x64.zip` |
| **All** | `SHA256SUMS.txt` |

macOS builds are universal (Intel + Apple Silicon), ad-hoc signed and not
notarized. Windows builds include a per-user NSIS installer and a portable zip
and are not code-signed. Allow them in Gatekeeper/SmartScreen if prompted.
The Linux AppImage supports signed in-app updates; macOS/Windows download
updates manually from this page.

### Highlights

- **Reliable Wi-Fi handoff**:
  - `adb tcpip` / `adb connect` results are validated from both stdout and
    stderr, so authentication failures reported with exit code 0 are no longer
    treated as success.
  - Wireless handoff retries the connection and waits for the Wi-Fi serial to
    reach the online `device` state before reporting success.
  - After connecting or switching to Wi-Fi, the new Wi-Fi serial is selected
    immediately, so starting a session does not fall back to the old USB
    serial. Explicit device-list selections cancel any pending automatic
    selection.
  - Manual connect retries now cover timeout and connection-refused failures.
- **Clearer session preflight**: before launching scrcpy, the app verifies the
  ADB device is online and reports specific errors for `unauthorized`,
  `offline` or missing devices instead of a generic failure.
- **More stable long microphone bridges**:
  - Microphone mode now honours **Stay awake** and **Keep active**. The
    microphone panel exposes the **Anti-idle (v4)** toggle.
  - The microphone panel no longer logs a false "default source changed by
    another app" warning when `pactl` cannot be read.
  - The user guide documents the scrcpy 5.1 ten-second audio socket send
    timeout that ends Wi-Fi bridges on idle (`Audio socket send timeout`,
    `Device disconnected`, exit code 2) and recommends Anti-idle for long
    wireless sessions.

### Validation

- Rust 1.100.0: `cargo fmt --all -- --check`
- Rust 1.100.0: `cargo clippy --workspace --all-targets -- -D warnings`
- Rust 1.100.0: `cargo test --workspace` — **259 tests** (142 core + 62 GPUI +
  46 platform unit + 1 device-tools integration + 4 mock-binary integration +
  4 wireless-connect integration)
- `cargo build --release --locked -p openscrcpy-gpui`
- `GPUI CI` Linux, Windows, macOS + multi-platform `GPUI Release CI`
