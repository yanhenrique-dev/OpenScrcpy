# GPUI shell — option audit and device capability gating

This audit reviewed every user-facing connection option in the native GPUI
shell against the argument builder (`openscrcpy-core::session`), the validation
allowlists (`openscrcpy-core::validate`) and the scrcpy 5.2 server requirements.
Every option now either:

1. has a validated value that reaches scrcpy as a typed argument;
2. is hidden/disabled when the selected phone or installed scrcpy cannot use
   it; and
3. is stripped from the effective config before spawning so persisted
   preferences never leak invalid flags.

Capability policy lives in `crates/openscrcpy-gpui/src/capability_policy.rs`
and pure rules/parsers in `crates/openscrcpy-core/src/device_caps.rs`.

## Device capability probe

When a device is selected in the HUD (and after any scrcpy binary change or
device reconnect), the app runs:

- `adb -s <serial> shell "getprop ro.build.version.sdk; getprop ro.build.version.release"`
  for the Android API level / release;
- `scrcpy -s <serial> --list-encoders --list-cameras` (only the flags the
  configured scrcpy advertises; cameras only when Android 12+):
  - `--list-encoders` yields declared video codecs (`h264`, `h265`, `av1`, …)
    and audio codecs (`opus`, `aac`, `flac`, …);
  - `--list-cameras` yields camera ids, facing, sensor size, declared frame
    rates and zoom range (both scrcpy 5.1 `fps={15, 24, 30}` metadata and the
    earlier bracket/legacy `[id]` formats are parsed; `(access denied)` and
    bracketed log lines are treated as unknown, not as an empty camera list).

The result is cached per device, shown on the device card (`Android 14`), and
re-probed automatically (15 s backoff, merged with earlier known fields) when a
probe fails or is incomplete, and invalidated when scrcpy is installed/updated
or the custom binary path changes. Unknown/failed probes stay permissive so the
UI never blocks a working setup; the backend retains its own start-time
validation. Persisted option preferences are preserved across device/scrcpy
changes and only stripped from the effective start config.

## Android floors (from scrcpy 5.2 server checks)

| Capability | Minimum Android | Rationale |
| --- | --- | --- |
| Screen mirroring | Android 5.0 (API 21) | base scrcpy server |
| Virtual display / Desktop mode | Android 10 (API 29) | `Server.java` rejects `--new-display` below API 29 |
| Audio forwarding | Android 11 (API 30) | scrcpy audio capture floor |
| Microphone bridge | Android 11 (API 30) | audio-only mode (`--audio-source=mic`) |
| Camera mode | Android 12 (API 31) | `Server.java` rejects camera source below API 31 |
| Playback audio / keep playing (`--audio-dup`) | Android 13 (API 33) | `AudioPlaybackCapture` floor |
| Eligible desktop mode (`--vd-desktop-mode`) | Android 17 (API 37) | scrcpy ignores the flag below API 37; the app disables/strips it |

Mode tabs that the selected phone/scrcpy cannot run are disabled and a compact
line under the tabs explains why (e.g. `Câmera: requer Android 12+`). Switching
to an incompatible device automatically falls back to Mirror mode. The backend
enforces the same camera/desktop/mic floors via `apply_android_mode_gate` and
the Android 13 playback/`--audio-dup` floor via `apply_android_audio_gate`
before spawning.

## Option-by-option audit

### Capture source modes

| Option | Validation / argument | Capability gating | Audit result |
| --- | --- | --- | --- |
| Mirror (`session_mode=mirror`) | default mode, always valid | always available | OK |
| Camera | `--video-source=camera`, `--camera-size=…` | Android 12+ AND host supports `video-source` + `camera-size`; disabled when probe returns an explicit empty camera list | fixed |
| Desktop | `--new-display=…` | Android 10+ AND host supports `new-display` | fixed (was error only at start) |
| Microphone | `--no-window --no-video --audio-source=… --audio-codec=…` | Android 11+ AND host supports `no-window`, `no-video`, `audio-source`, `audio-codec` | fixed (was error only at start) |

### Mirror / shared performance options

| Option | Validation / argument | Capability gating | Audit result |
| --- | --- | --- | --- |
| HID Keyboard / HID Mouse | `--keyboard=uhid` / `--mouse=uhid` | host supports `keyboard` / `mouse`; cleared outside Mirror | fixed hidden leak into other modes |
| HID Puro (`otg_pure`) | USB: `--otg` + disabled unselected input; TCP: `--no-video --no-audio --keyboard/mouse=uhid|disabled` | host supports `otg` (USB) or `no-video`/`no-audio`/`keyboard`/`mouse` (TCP) | **bug fixed**: previously always enabled both inputs and leaked HID flags into camera/desktop |
| Resolution | allowlist `0/3840/2560/1920/1600/1280/1024/800`; `--max-size` (display) / camera-size map | host `max-size` (or camera mode) | OK |
| Codec | allowlist `h264/h265/av1`; `--video-codec=` | host `video-codec` AND device declared encoder | fixed: filtered per phone; stale value stripped from the effective config, preference preserved |
| FPS | allowlist 1..240; `--max-fps` / `--camera-fps` | host `max-fps`/`camera-fps`; camera mode uses declared camera FPS | fixed: camera FPS list from `--list-cameras`, stale FPS reset |
| Rotation | allowlist `0/90/180/270`; `--orientation` | host `orientation` | **bug fixed**: Desktop mode silently dropped Rotation because the odd field was not rendered |
| Graphics renderer | allowlist + OS/help detection; `--render-driver` | host advertises driver; list from `--help` | fixed: stale persisted driver falls back to Auto |
| Bitrate | 1..100 backend (slider 1..50); `--video-bit-rate` | host `video-bit-rate` | OK |
| VSync | `SDL_RENDER_VSYNC` env (1/0) | SDL host, no flag | OK |
| Ignore encoder constraints | `--ignore-video-encoder-constraints` | host flag (v4.1+) | fixed: hidden and stripped on older builds |
| Camera codec duplicate (Camera tab) | — | — | **bug fixed**: Camera rendered `camera-codec-select` plus a second `codec-select` from the performance grid; now single codec selector |

### Camera mode

| Option | Validation / argument | Capability gating | Audit result |
| --- | --- | --- | --- |
| Camera device (lens) | allowlisted id; `--camera-id=` | host `camera-id`; list auto-probed on Android 12+; stale id resets to Auto | fixed |
| Refresh lenses | `scrcpy --list-cameras` | host `list-cameras`; disabled without device | OK; now also parses scrcpy 5.x metadata (facing/size/fps/zoom) |
| Codec | see above | device encoders + host flag | fixed |
| Aspect ratio | `0` / `16:9` / `4:3` (validator also accepts `sensor`/ratios); `--camera-ar=` | host `camera-ar` | fixed: hidden on builds without flag |
| Camera torch | `--camera-torch` | host `camera-torch` | fixed: hidden on older builds |
| Camera zoom | 1..10 validator (slider 1..5); `--camera-zoom=` | host `camera-zoom` AND camera reports zoom range > 1; clamped to selected camera max | fixed: hidden for fixed-zoom lenses, value clamped |
| Camera mic sink (Linux) | PULSE sink env | Linux AND audio enabled AND device/host audio available | fixed: hidden when audio unavailable |
| Camera high-speed / facing | config accepted for compatibility; `--camera-high-speed`, `--camera-facing` | host flags; stripped when unsupported; not exposed in UI | documented legacy fields |

### Desktop / virtual display

| Option | Validation / argument | Capability gating | Audit result |
| --- | --- | --- | --- |
| Width / Height | 160..7680 / 120..4320 backend (sliders 480..3840 / 360..2160); `--new-display=WxH/DPI` | mode requires Android 10+ + `new-display` | OK |
| DPI | 72..1000 backend (slider 120..640) | same | OK |
| Aspect ratio lock | local UI coupling between width/height sliders | app-level | OK |
| Quick presets | 1080p / 1440p / 4K / 21:9 | app-level | OK |
| Virtual display name | stripped control chars, max 64; `--vd-name=` | host `vd-name` (scrcpy 5.1+) | fixed: hidden/stripped on older builds |
| Desktop mode eligibility | boolean; `--vd-desktop-mode` | host `vd-desktop-mode` (scrcpy 5.2+) + Android 17+ (API 37) | added: hidden on older scrcpy, disabled/stripped on older Android; preference preserved |
| Flex display | `--flex-display` | host `flex-display` | fixed: hidden/stripped on older builds |
| Background color | `#RGB` / `#RRGGBB`; `--background-color=` | host `background-color` | fixed: hidden/stripped on older builds; live swatch/error |
| Rotation/FPS/Codec/Renderer/Bitrate | shared options above | host + device | fixed missing Rotation row |

### Microphone bridge

| Option | Validation / argument | Capability gating | Audit result |
| --- | --- | --- | --- |
| Source | allowlist (`mic`, `mic-voice-communication`; legacy normalized); `--audio-source=` | host `audio-source` token list; stale value falls back to `mic` | fixed: hidden option when unsupported |
| Codec | allowlist `opus/aac`; `--audio-codec=` | device audio encoders + host | fixed: filtered per phone |
| Bitrate | 32..256 backend (select 64/128/192/256); `--audio-bit-rate=…k` | host/device audio | OK |
| RNNoise denoise | PipeWire RNNoise DSP via `pactl` | Linux only | fixed: hidden on non-Linux where it cannot work |
| Set default source | Pulse/PipeWire default input switch | Linux only | OK (already gated) |

### Session behavior (inspector)

| Option | Validation / argument | Capability gating | Audit result |
| --- | --- | --- | --- |
| Stay awake | `--stay-awake` (Mirror/Desktop) | host `stay-awake` | fixed: hidden/stripped if unsupported |
| Keep active | `--keep-active` (Mirror/Desktop) | host `keep-active` | fixed |
| Turn screen off | `--turn-screen-off` + adb wake-before-off | host `turn-screen-off` | fixed |
| Forward audio | `--no-audio` when off | device Android 11+ AND host `audio-codec` (camera also `audio-source`) | fixed: shows explanatory block instead of dead controls on Android 10 |
| Audio codec | `auto/opus/aac/flac/raw`; `auto` uses fallback chain | host help values + device declared audio codecs; unsupported values fall back to `auto` in the effective config | fixed |
| Audio source | `output/playback/mic/voice-call/voice-performance`; `--audio-source=` | host source token list; `playback` additionally Android 13+ (also enforced at start in core) | fixed: obsolete sources hidden; backend rewrites Android <13 playback to output |
| Keep playing on device | `--audio-dup` only with `playback` | Android 13+ AND host `audio-dup` | fixed: hidden/cleared otherwise; backend clears it below API 33 |
| Require audio | `--require-audio` | host `require-audio` + audio available | fixed: hidden/stripped otherwise |
| Always on top / Fullscreen / Borderless | `--always-on-top`, `--fullscreen`, `--window-borderless` | respective host flags | fixed: hidden/stripped if unsupported |
| Remember window position | app-level window position persistence | Mirror only | OK |
| Record feed / Record path | `--record=<safe name>.mkv`; sanitized serial/timestamp; validated path picking | host `record` | fixed: hidden/stripped if unsupported |

### App behavior / engine / shell (non-connection)

| Option | Validation / behaviour | Audit result |
| --- | --- | --- |
| Background mode / tray | platform tray availability checked; close minimizes vs exits | OK |
| Notifications | permission requested; deduped notifications | OK |
| Color mode | Light / Dark / System, persisted, projected to GPUI Kit theme | OK |
| Language | 8 JSON locales, key/placeholder parity test; RTL layout direction | OK |
| scrcpy path / download / reset | validated absolute custom path, canonicalized directory before binary resolution, verified download, re-probes capabilities | hardened |
| App updates | signed/trusted asset selection and restart flow | OK |
| File drop | APK install / file push to `/sdcard/Download/`; drop disabled without active device | OK |
| Console command | argument splitting, no shell interpolation, 30 s timeout/capped output | OK |

## Component audit follow-up (2026-12-18)

The follow-up component-by-component audit corrected several discrepancies in
this document and hardened shared logic: real scrcpy 5.1 `fps={…}` camera
metadata is parsed; `(access denied)`/bracketed log output is ignored instead
of disabling camera mode; Android 13 playback/`--audio-dup` floors are enforced
in the backend; persisted option preferences are no longer erased by
capability reconciliation; failed probes retry and merge with known data;
external URL authorities reject userinfo/brace tricks; pairing codes and custom
paths are validated; and capability/probe results carry generations so stale
async replies cannot overwrite newer state. Details and residual notes are in
`docs/GPUI-COMPONENT-AUDIT.md`.

## Fix summary

1. **Device capability layer** (`core/device_caps.rs`, `platform/devices.rs`,
   `gpui/capability_policy.rs`): SDK/release, encoders, cameras/fps/zoom probe
   with caching, retry and invalidation; HUD shows Android version; mode tabs
   disabled with reasons; option lists/panels filtered; persisted selections
   reconciled and stripped in `effective_config`.
2. **Backend parity**: `apply_android_mode_gate` blocks camera (<12),
   desktop (<10), and mic (<11) before spawning; pure HID argument builder no
   longer enables unselected inputs; `ensure_mode_supported` checks the exact
   flags for the selected pure-HID transport.
3. **Frontend option fixes**: removed duplicate camera codec, restored missing
   Desktop Rotation field, filtered codec/audio-source/mic-source/FPS/renderer
   selections, gated host-flag controls, hid non-Linux mic denoise, clamped
   camera zoom/FPS to device capabilities, added localized capability copy.
4. **Dead/duplicated code removed**: deleted the old `parse_cameras` duplicate
   in `app.rs` (now uses the core parser), unused spacing tokens, empty
   `perform_start` branch, and consolidated capability policy out of `app.rs`
   into `capability_policy.rs`.

## Residual notes

- Unknown capability probes (adb/scrcpy unavailable or unrecognized output)
  remain permissive by design; start-time backend validation still rejects
  impossible modes/flags with a clear message. Camera parser, external URL
  authority validation, Android 13 playback gate, pairing code validation,
  config range normalization and custom-path validation were hardened in the
  2026-12-18 component audit (see `docs/GPUI-COMPONENT-AUDIT.md`).
- Legacy persisted `cameraFacing`/`cameraHighSpeed` fields stay in the config
  schema for upgrade compatibility; they are not exposed in GPUI and are
  stripped when the host binary lacks the flags.
- This audit and capability UI target the native GPUI shell and the shared
  core/platform crates; the legacy Tauri/Svelte tree was removed at cutover.
