# 📖 OpenScrcpy 2.6 - User Guide

This guide provides everything you need to know to get started with OpenScrcpy, from initial setup to advanced feature usage.

---

## 📋 Table of Contents
1. [Prerequisites](#-prerequisites)
2. [Installation Guide](#-installation-guide)
3. [Android Device Setup](#-android-device-setup)
4. [Connecting Your Device](#-connecting-your-device)
5. [Feature Guide](#-feature-guide)
6. [Troubleshooting](#-troubleshooting)

---

## 🛠 Prerequisites

Before using OpenScrcpy, ensure you have the following:

- **Android Device**: Running Android 5.0 or higher (Android 12+ required for Camera Mode, Android 10+ for Desktop Mode, Android 11+ for Audio and Microphone Bridge).
- **USB Cable**: A high-quality data cable (avoid charging-only cables).
- **PC**: Windows, macOS, or Linux.
- **Core Binaries**: The app can download these for you automatically, but you can also provide your own.
- **Optional Linux tools**: `xdotool` (remember/recentre the mirror window on X11/XWayland), `pactl`/`parec` (microphone bridge and level meter), and a StatusNotifierItem host for the system tray (see [Background Mode and Tray](#-background-mode-and-tray)). The global recentre shortcut (`Ctrl+Alt+Shift+C`) is Linux-only. On **KDE Plasma Wayland**, position memory and recentre use KWin directly — no extra tool is needed.
- **Optional macOS permission**: allow OpenScrcpy in **System Settings > Privacy & Security > Accessibility** to capture and restore the mirror window position (optional). Audio routing is Linux-only.

---

## 🚀 Installation Guide

### 🪟 Windows
1. Download the `OpenScrcpy_<version>_windows-x64-setup.exe` installer or the portable `OpenScrcpy_<version>_windows-x64.zip` from the [Releases](https://github.com/yanhenrique-dev/OpenScrcpy/releases) page.
2. Run the installer (per-user install with Start Menu/Desktop shortcuts) or extract the `.zip` and run `openscrcpy.exe`. Windows SmartScreen may warn because the build is not code-signed; choose **More info > Run anyway** if you trust the source.
3. **Smart Setup**: On the first launch, OpenScrcpy will detect if the core binary is installed. If not, it will offer a one-click download.
4. **Updates**: OpenScrcpy checks for updates on launch and every 6 hours (and from **About > Check for Updates**). On Windows and macOS, the update prompt opens the direct release download for the matching package so you can install it manually; in-app download and installation is Linux AppImage-only.

### 🍎 macOS
1. Download the universal `.dmg` (or `.zip`), which runs on both **Intel** and **Apple Silicon**, from the [Releases](https://github.com/yanhenrique-dev/OpenScrcpy/releases) page.
2. Open the `.dmg` and drag the **OpenScrcpy** icon into your **Applications** folder (or extract the `.zip` and move `OpenScrcpy.app`).
3. **Security Note**: Since the app is not signed by Apple, you may need to:
   - Go to **System Settings > Privacy & Security**.
   - Scroll down to "Security" and click **Open Anyway**.
4. **Window position**: allow OpenScrcpy under **Privacy & Security > Accessibility** if you want it to remember/recentre the mirror window with the in-app recentre action (optional; the global recentre shortcut is Linux-only).
5. **Updates**: The update prompt opens the direct `.dmg`/`.zip` release download for manual installation; automatic in-app replacement is Linux AppImage-only.

### 🐧 Linux
1. Download the `OpenScrcpy_<version>_amd64.AppImage` from the [Releases](https://github.com/yanhenrique-dev/OpenScrcpy/releases) page.
2. **AppImage**: Right-click -> Properties -> Permissions -> **Allow executing file as program** (or run `chmod +x OpenScrcpy_<version>_amd64.AppImage`). Double-click to run. If your distribution does not provide FUSE 2 (on Debian/Ubuntu install `libfuse2`), run it with `./OpenScrcpy_*.AppImage --appimage-extract-and-run`.
3. **Optional features**: install `xdotool` for X11/XWayland window-position memory/recentre and `pulseaudio-utils` (provides `pactl`/`parec`) for the microphone bridge and level meter:
   ```bash
   sudo apt install xdotool pulseaudio-utils
   ```
4. **Updates**: The AppImage is Minisign-signed and supports in-app download, signature verification and automatic restart.

---

## 📱 Android Device Setup

You must enable **Developer Options** and **USB Debugging** on your phone for OpenScrcpy to communicate with it.

### 1. Enable Developer Options
1. Open **Settings** on your Android device.
2. Go to **About Phone** (usually at the bottom).
3. Find the **Build Number** and tap it **7 times** rapidly.
4. You will see a toast message: "You are now a developer!"

### 2. Enable USB Debugging
1. Go back to the main **Settings** menu.
2. Go to **System > Developer Options** (or search for it).
3. Toggle ON **USB Debugging**.
4. **Important for Mice/Keyboards**: If you see options like **Install via USB** or **USB Debugging (Security Settings)**, enable them too.

---

## ⚙️ App Settings

Click the **gear icon in the top-right corner** of the window to open the settings popover:

- **Color mode** — choose Light, Dark, or System; the switch applies immediately.
- **Scrcpy engine** — see whether the engine is ready, click **Install Core** to download verified `scrcpy`/`adb` builds, click **Select Folder** to choose a custom folder, reset the path, or open setup help and About/update controls.
- **Language** — choose one of the eight bundled locales (English, Português (Brasil), Français, Русский, 简体中文, 繁體中文, Bahasa Indonesia, العربية). The interface updates immediately; Arabic switches the layout to right-to-left.

---

## 🌐 Connecting Your Device

### USB Connection (Recommended)
1. Plug your phone into your PC via USB.
2. A prompt will appear on your phone: "Allow USB Debugging?".
3. Check **Always allow from this computer** and tap **Allow**.
4. In OpenScrcpy, click the **Refresh** button in the sidebar's Device Hub if the device doesn't appear automatically.

### Wireless Connection (Android 11+)
1. Ensure both your Phone and PC are on the **same Wi-Fi network**.
2. In **Developer Options**, toggle ON **Wireless Debugging**.
3. Tap on the **Wireless Debugging** text to enter its settings.
4. In OpenScrcpy, click the **🌐 Wireless Connect** button in the sidebar.
5. Tap **Pair device with pairing code** on your phone.
6. Enter the **IP Address**, **Port**, and **Pairing Code** shown on your phone into OpenScrcpy.
7. Once paired, OpenScrcpy will remember your device for future one-click connections!

---

## 🎮 Feature Guide

### ⌨️ HID Keyboard & Mouse (OTG Mode)
OpenScrcpy features advanced hardware simulation (HID) for a lag-free experience.
- **HID Keyboard**: Simulates a real USB keyboard. This is the **only way** to fix issues with Polish accents, special characters, and international layouts.
- **HID Mouse**: Provides a high-precision, native cursor feel. Eliminates the "double cursor" or lag found in standard mirroring.
- **Pure HID (No Mirror)**: Perfect for when you only want to use your PC as a "controller" for your phone (e.g., typing long messages or playing games while looking at the phone screen).

### 📹 Pro Camera Mode (Webcam)
Turn your phone into a professional, hardware-controlled webcam.
1. Change **Capture Source** to **Camera**.
2. **Scan Lenses**: Click the **Refresh Lenses** button. OpenScrcpy will instantly scan your phone and populate a spacious dropdown with all physical camera lenses, native resolutions, and zoom capabilities.
3. **Select Camera**: Select your desired lens (e.g., Ultra-Wide, Front, or Main Back) from the list.
4. **Advanced Controls**:
   - **Camera Torch**: Toggle your device's physical flashlight on or off directly from the GUI.
   - **Camera Zoom**: Adjust the dynamic zoom level slider (1.0x to 5.0x) to frame your feed perfectly.
   - **Failsafe Resolution**: Standard high-megapixel phone lenses can crash the core engine if launched at their native 4:3 photo resolution (e.g., `4080x3060`) due to hardware video encoder limits. OpenScrcpy automatically maps your selected resolution and defaults to a safe 1080p standard size (`1920x1080`), ensuring a crash-free experience.
   - **FPS**: Set to **Auto** (recommended) to let your device run at its native capture frame rate, or pick any frame rate reported by the selected lens (device-supported values such as 15, 24, or 30 FPS; the list comes from the camera probe).
5. **OBS Integration**: Open **OBS Studio**, add a "Window Capture" source, and select the OpenScrcpy window. Use OBS's **Virtual Camera** to use your phone in Zoom, Teams, or Discord.

### 🖥️ Desktop Mode (Virtual Display)
Turn your Android device into a secondary workspace or virtual monitor.
1. Change **Capture Source** to **Desktop**.
2. **Display name**: Optional name shown for the virtual display. It is shown and forwarded only when the installed scrcpy reports `--vd-name` (scrcpy 5.1+); older builds hide the field and the option is stripped from the start arguments. Leave blank to keep scrcpy's default name.
3. **Desktop mode** (Android 17+ and scrcpy 5.2+): Enable **Desktop mode** to make the virtual display eligible for Android desktop mode (freeform windows and a taskbar). The switch is disabled on older Android versions, hidden on scrcpy builds without `--vd-desktop-mode`, and the flag is stripped from the effective start config when unsupported.
4. **Flex Display**: Toggle ON **Flex Display**. Dragging and resizing the mirror window borders on your computer will dynamically scale the resolution and aspect ratio of your phone's virtual display on the fly to fit your window perfectly with no black bars.
5. **Background Color**: Customize the window borders or letterbox border colors by typing in a hex value (e.g., `#2b2d42`) with a live preview swatch.
6. **Keep Active**: Enable **Keep Active** to simulate activity and prevent the virtual display from turning off or sleeping during mirroring sessions.

### 🔊 Audio Forwarding
The phone's audio is forwarded to the PC by default (scrcpy enables it since v2.0). In **Session Behavior** you can:

- **Forward audio**: turn device-audio capture on or off.
- **Audio codec**: leave it on **Automatic** (Opus with an automatic fallback to AAC/FLAC/raw), or force a codec if your device lacks an Opus encoder.
- **Require audio**: off by default. When on, the session stops with a visible error instead of silently mirroring video only if the device cannot capture audio. Useful when sound is essential, but it will prevent mirroring on devices that cannot capture audio at all.
- **Audio source** (Mirror mode): choose **Device output** (default; mutes the phone while mirroring), **Media playback** (Android 13+; apps can opt out), **Phone microphone**, **Voice call**, or **Voice performance** (microphone + playback). **Keep playing on device** duplicates the playback audio to the phone and only appears for **Media playback**; it requires Android 13+ and a scrcpy build with `--audio-dup`. If the selected source is not supported by the configured scrcpy binary, the app falls back to the device output and logs an `[AUDIO]` warning.

Audio capture has device-side requirements that the app cannot override:

- **Android 11+** only; on Android 10 or older, OpenScrcpy detects the SDK version and automatically starts the session without audio (the microphone bridge is rejected with a clear message).
- On **Android 11**, unlock the device before starting the session.
- On Wi-Fi/mDNS connections OpenScrcpy requests a larger audio buffer (`--audio-buffer=200`) to absorb network jitter; USB keeps scrcpy's low-latency default.
- Some apps (streaming services, DRM-protected content) opt out of capture, so their sound is not forwarded.
- The default source captures the whole device output and mutes the phone while mirroring.
- In **Camera** mode the source is the phone **microphone**. On **Linux**, enable **Forward audio** first (the **Virtual microphone** switch is hidden while it is off), then enable **Virtual microphone** in the camera panel to route that audio into the `Monitor of OpenScrcpy Mic` input (some apps label it just `OpenScrcpy Mic`), so OBS or Discord can select it as a recording device while the camera video stays in its own window. The audio then leaves the default output; this is one camera session, not a second microphone bridge. If `pactl` is missing or the sink cannot be created, routing is skipped, the audio stays on the default output, and the console logs an `[MIC]` warning. If a microphone bridge also runs on another device, both share the same sink, so their audio is mixed and noise suppression applies only when the bridge creates the sink. On Windows/macOS, capture the default output or use a system-provided virtual audio device.

When capture fails, the console logs an `[AUDIO]` warning and the **audio badge** next to the session state shows `Audio unavailable`. If every audio codec fails, it shows `Audio failed` while the video keeps running. When the session stops (for example with **Require audio** enabled), the error remains in the console.

### 🎙 Microphone Bridge
**Microphone** mode turns the phone microphone into a virtual **recording input** on the PC. It does not change the PC's default output or input by itself; choose `Monitor of OpenScrcpy Mic` in Discord, OBS or your recorder (some apps show `OpenScrcpy Mic`).

- Requires Android 11+; on Android 11 unlock the device before starting, and Android 12+ works out of the box. Allow microphone permission on the phone.
- Linux needs `pactl`/`parec` (usually `pulseaudio-utils` or the PipeWire equivalent). The sink is created when the bridge starts and removed when the last session using it stops.
- **Set as default microphone** (Linux, off by default): while the bridge runs, OpenScrcpy sets `Monitor of OpenScrcpy Mic` as the system default input and restores the previous default when it stops. Some apps keep their own selected device. A manual default change during the session wins over the restore. The setting applies to new sessions.
- If the app is force-killed, the system default may stay on the virtual source; select your normal microphone again or restart the app.
- If `pactl` is missing or the sink cannot be created, the bridge still starts but audio plays on the default output; the console logs an `[MIC]` warning.
- A camera virtual-mic session and a microphone bridge on different devices share the same sink, so their audio is mixed and the level meter shows the combined level.
- For long Wi-Fi bridges, enable **Anti-idle (v4)** in the microphone panel. scrcpy 5.1 aborts the server when the audio socket cannot be drained for 10 seconds (Wi-Fi sleep/Doze); that appears as `Audio socket send timeout` followed by `Device disconnected` (exit code 2).
- If the first launch after a wireless connect fails with `ERROR: Server connection failed`, OpenScrcpy retries the scrcpy connection automatically (up to two times) and keeps the session if a later attempt succeeds.

### 🖥 Graphics Renderer (Render API)
You can choose which graphics renderer the core engine should request for video display.

- **Auto**: Recommended default. Lets the engine choose the best renderer.
- **Manual Selection**: Options like Direct3D, OpenGL, OpenGL ES, Metal, or Software may appear.

Renderer choices are **capability-aware**:

- OpenScrcpy reads what your installed core build advertises.
- OpenScrcpy filters options by your host OS.
- Unsupported options are hidden automatically (e.g. Metal is only shown on macOS).

### 📂 File Transfers & APKs
- **Install Apps**: Just drag an `.apk` file from your PC and drop it anywhere into the OpenScrcpy window.
- **Transfer Files**: Drag any file into the window to automatically push it to your device's `/sdcard/Download/` folder.

### 🧪 Test Lab
Click the **flask icon** in the header to open the **Test Lab** for the active device:

- **Display & Debug**: toggle dark mode, TalkBack, bold text, color inversion, animations, layout bounds, show taps, pointer location, airplane mode, Wi-Fi and mobile data; adjust font scale and display scale (density).
- **Input & Capture**: send Back/Home/Recents/hide-keyboard keys, type single-line ASCII text, open deep links/URIs, and take screenshots saved to `Downloads/Android Captures`.
- **Emulator**: for `emulator-*` devices, apply network speed/delay profiles, rotate, set GPS coordinates, battery level and charging state, trigger fingerprint, incoming call and SMS, and save/load AVD snapshots.
- **Accessibility**: run a `uiautomator` audit of the current screen with TalkBack traversal, missing-label/NAF checks and 48 dp touch-target warnings; copy the report from the modal.

Actions run against the device selected in the sidebar and report status inline and in the system console. Emulator console actions are disabled on physical devices.

### 🪟 Background Mode and Tray

> **Linux only.** Background mode requires a system tray. On Windows and macOS,
> enabling **Keep running in the background** reports that the system tray is
> unavailable and leaves the setting off; closing the window quits the app.

Enable **Keep running in the background** in the **Application** card. Closing the
window then hides OpenScrcpy to the system tray (removing it from the taskbar),
leaving mirror, camera, desktop and microphone sessions running. Use the tray
menu to show the window again or to quit. On KDE Plasma this uses KWin
directly; on other X11 desktops it uses `xdotool` to hide/show the window.

- **Quit always stops the sessions.** Hiding the window does not.
- The tray icon is present while the setting is enabled; turning the setting off
  removes it and restores the normal "close exits" behavior.
- On **Linux**, the tray is a freedesktop StatusNotifierItem. KDE Plasma and
  most panels with a StatusNotifierItem host work out of the box; GNOME may
  need an AppIndicator/KStatusNotifierItem extension. If no host is available,
  OpenScrcpy turns the setting back off and explains instead of hiding a window
  you cannot restore.
- If the tray icon is not visible for any reason, launch OpenScrcpy again: the
  second launch brings the hidden window back.
- Background mode keeps the sessions alive only while the app is running.
  Logging out, quitting from the tray, or stopping the app still ends them.

### 🔔 Native Notifications

Enable **Native notifications** in the **Application** card. OpenScrcpy then
uses the system notification center for:

- a device being connected or disconnected;
- a session ending unexpectedly (a deliberate Stop does not notify);
- a new application update being available.

Device and update notices are suppressed while the OpenScrcpy window is
focused, so they do not duplicate what is already on screen. Unexpected session
ends are always reported. Notifications only arrive while the app is running;
on Linux, combine them with background mode if you want them after closing the
window.

- **Windows:** notifications work for installed builds. Development builds
  appear with the PowerShell name and icon.
- **macOS:** allow notifications for OpenScrcpy in System Settings if macOS
  asks or if you previously denied them.
- **Linux:** a notification daemon is required; KDE, GNOME and most desktop
  environments provide one.

---

## 🔧 Troubleshooting

- **Device not found?**: Try a different USB port or cable. Ensure "USB Debugging" is still active.
- **Laggy video?**: Lower the **Bitrate** (8M-12M is usually perfect) or the **Resolution**.
- **No audio?**: Check the `[AUDIO]` line in the console and the audio badge. Unlock the phone (Android 11), confirm it runs Android 11+, and try forcing the **AAC** codec. Some apps block audio capture; enable **Require audio** to make the failure explicit instead of silent.
- **ADB Error?**: If commands are failing, click the **Kill ADB** button in the sidebar. This resets the connection bridge without closing the app.
- **Binary Error?**: If the app says it cannot find the core binary, open the **gear icon in the top-right corner** and click **Install Core**, or click **Select Folder** to point to an existing scrcpy/adb installation.
- **Unsupported option?**: OpenScrcpy checks the configured scrcpy with `--help`. Camera, microphone and desktop modes stop with a clear message when a required option is missing; cosmetic options are skipped with a console warning. Update scrcpy or use Mirror mode.

---

*Found a bug or have a suggestion? Open an issue on [GitHub](https://github.com/yanhenrique-dev/OpenScrcpy/issues)!*
