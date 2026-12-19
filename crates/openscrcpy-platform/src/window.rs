//! scrcpy window tracking, recentring, child termination and ADB helpers
//! shared by the session manager and microphone sidecars.

use std::process::Command as StdCommand;
use std::time::Duration;

#[cfg(all(test, unix))]
use std::process::Stdio;

use openscrcpy_core::process::{create_command, output_with_timeout};
use openscrcpy_core::session::{
    ADB_WAKE_TIMEOUT_SECS, DISPLAY_POWER_QUERY_TIMEOUT_SECS, DISPLAY_WAKE_POLL_INTERVAL_MS,
    DISPLAY_WAKE_SETTLE_TIMEOUT_SECS, display_power_is_on, parse_android_sdk,
};
#[cfg(target_os = "linux")]
use openscrcpy_core::terminal::parse_shell_var_int;

use crate::events::EventBus;

#[cfg(target_os = "linux")]
use crate::kwin;

/// Queries the on-screen position of the scrcpy SDL window owned by `pid`,
/// returning the client-area top-left in screen pixels.
pub fn try_capture_window_pos(pid: u32) -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsZoomed};

        if let Some(hwnd) = find_window_by_pid(pid) {
            let special = unsafe { IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() };
            if !special {
                let mut pt = POINT { x: 0, y: 0 };
                if unsafe { ClientToScreen(hwnd, &mut pt) }.as_bool() {
                    return Some((pt.x, pt.y));
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let pid_str = pid.to_string();
        if let Ok(output) = StdCommand::new("xdotool")
            .args(["search", "--pid", &pid_str, "getwindowgeometry", "--shell"])
            .output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if let (Some(x), Some(y)) = (
                parse_shell_var_int(&text, "X"),
                parse_shell_var_int(&text, "Y"),
            ) {
                return Some((x, y));
            }
        }
        if let Some(position) = kwin::cached_position(pid) {
            return Some(position);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            concat!(
                "tell application \"System Events\"\n",
                "try\n",
                "set proc to first process whose unix id is {}\n",
                "set pos to position of first window of proc\n",
                "((item 1 of pos) as string) & \" \" & ((item 2 of pos) as string)\n",
                "end try\n",
                "end tell"
            ),
            pid
        );
        let output = StdCommand::new("osascript")
            .args(["-e", &script])
            .output()
            .ok()?;
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            let mut parts = text.split_whitespace();
            let x: i32 = parts.next()?.parse().ok()?;
            let y: i32 = parts.next()?.parse().ok()?;
            return Some((x, y));
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let _ = pid;
    None
}

/// Moves the scrcpy mirror window owned by `pid` to the centre of the primary
/// screen and brings it to the front.
pub fn recenter_window(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, GetWindowRect, IsIconic, IsZoomed, SM_CXSCREEN, SM_CYSCREEN,
            SW_RESTORE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
        };
        let Some(hwnd) = find_window_by_pid(pid) else {
            return;
        };
        if unsafe { IsZoomed(hwnd) }.as_bool() {
            return;
        }
        if unsafe { IsIconic(hwnd) }.as_bool() {
            let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
        }
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return;
        }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let (screen_w, screen_h) =
            unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                None,
                (screen_w - w) / 2,
                (screen_h - h) / 2,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER,
            )
        };
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }
    #[cfg(target_os = "linux")]
    {
        if !recenter_window_xdotool(pid) {
            kwin::recenter(pid);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            concat!(
                "tell application \"System Events\"\n",
                "try\n",
                "set proc to first process whose unix id is {}\n",
                "set win to first window of proc\n",
                "set {{winW, winH}} to size of win\n",
                "tell application \"Finder\" to set screenBounds to bounds of window of desktop\n",
                "set screenW to (item 3 of screenBounds)\n",
                "set screenH to (item 4 of screenBounds)\n",
                "set position of win to {{((screenW - winW) / 2), ((screenH - winH) / 2)}}\n",
                "set frontmost of proc to true\n",
                "end try\n",
                "end tell"
            ),
            pid
        );
        let _ = StdCommand::new("osascript").args(["-e", &script]).output();
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let _ = pid;
}

#[cfg(target_os = "windows")]
fn find_window_by_pid(pid: u32) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows::core::BOOL;

    struct Search {
        target_pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(lparam.0 as *mut Search);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            if GetWindow(hwnd, GW_OWNER)
                .map(|o| !o.0.is_null())
                .unwrap_or(false)
            {
                return BOOL(1);
            }
            let mut wnd_pid: u32 = 0;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut wnd_pid as *mut u32));
            if wnd_pid == search.target_pid {
                search.found = hwnd;
                return BOOL(0);
            }
            BOOL(1)
        }
    }

    let mut search = Search {
        target_pid: pid,
        found: HWND::default(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut search as *mut Search as isize));
    }
    (!search.found.0.is_null()).then_some(search.found)
}

/// X11/XWayland recentre via xdotool. Returns false when the window is not
/// visible to X11 (native Wayland), so the caller can try KWin instead.
#[cfg(target_os = "linux")]
fn recenter_window_xdotool(pid: u32) -> bool {
    let pid_str = pid.to_string();
    let Ok(search_out) = StdCommand::new("xdotool")
        .args(["search", "--pid", &pid_str])
        .output()
    else {
        return false;
    };
    let Some(window_id) = String::from_utf8_lossy(&search_out.stdout)
        .lines()
        .next()
        .map(str::to_string)
    else {
        return false;
    };
    let Ok(geom_out) = StdCommand::new("xdotool")
        .args(["getwindowgeometry", "--shell", &window_id])
        .output()
    else {
        return false;
    };
    let geom_text = String::from_utf8_lossy(&geom_out.stdout);
    let (Some(w), Some(h)) = (
        parse_shell_var_int(&geom_text, "WIDTH"),
        parse_shell_var_int(&geom_text, "HEIGHT"),
    ) else {
        return false;
    };
    let Ok(display_out) = StdCommand::new("xdotool")
        .arg("getdisplaygeometry")
        .output()
    else {
        return false;
    };
    let display_text = String::from_utf8_lossy(&display_out.stdout);
    let mut parts = display_text.split_whitespace();
    let (Some(Ok(screen_w)), Some(Ok(screen_h))) = (
        parts.next().map(str::parse::<i32>),
        parts.next().map(str::parse::<i32>),
    ) else {
        return false;
    };
    let x = ((screen_w - w).max(0) / 2).to_string();
    let y = ((screen_h - h).max(0) / 2).to_string();
    let _ = StdCommand::new("xdotool")
        .args(["windowmove", &window_id, &x, &y])
        .output();
    let _ = StdCommand::new("xdotool")
        .args(["windowactivate", &window_id])
        .output();
    true
}

/// Asks the child to exit, waits `grace`, then forces it. Returns whether the
/// graceful path was enough.
pub async fn terminate_child(child: &mut tokio::process::Child, grace: Duration) -> bool {
    #[cfg(target_os = "windows")]
    if let Some(pid) = child.id() {
        let _ = StdCommand::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T"])
            .output();
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(pid) = child.id() {
        let _ = StdCommand::new("kill").arg(pid.to_string()).output();
    }
    match tokio::time::timeout(grace, child.wait()).await {
        Ok(Ok(_)) => true,
        Ok(Err(_)) | Err(_) => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            false
        }
    }
}

/// Last-resort kill used when the monitor task cannot run or misses the
/// deadline. SIGKILL/TerminateProcess cannot be ignored, so no wait is needed.
pub fn force_kill_pid(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = StdCommand::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = StdCommand::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }
}

/// Reads the device API level so old Android versions can skip audio before
/// spawning scrcpy. Any adb failure is treated as "unknown".
pub async fn detect_android_sdk(adb_exe_path: &str, device: &str) -> Option<u32> {
    let mut cmd = create_command(adb_exe_path);
    cmd.args(["-s", device, "shell", "getprop", "ro.build.version.sdk"]);
    let output = output_with_timeout(cmd, Duration::from_secs(3))
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_android_sdk(&String::from_utf8_lossy(&output.stdout))
}

pub async fn read_display_power_state(adb_exe_path: &str, device: &str) -> bool {
    let mut cmd = create_command(adb_exe_path);
    cmd.args(["-s", device, "shell", "dumpsys", "power"]);
    match output_with_timeout(cmd, Duration::from_secs(DISPLAY_POWER_QUERY_TIMEOUT_SECS)).await {
        Ok(output) if output.status.success() => {
            display_power_is_on(&String::from_utf8_lossy(&output.stdout))
        }
        _ => false,
    }
}

/// Wakes the device display before starting a screen-off session.
pub async fn wake_display_before_screen_off(events: &EventBus, adb_exe_path: &str, device: &str) {
    events.log("[SYSTEM] Screen off requested: waking the device display...");
    let mut wake = create_command(adb_exe_path);
    wake.args(["-s", device, "shell", "input", "keyevent", "224"]);
    let wake_ok = output_with_timeout(wake, Duration::from_secs(ADB_WAKE_TIMEOUT_SECS))
        .await
        .map(|output| output.status.success())
        .unwrap_or(false);
    if !wake_ok {
        events.log("[SYSTEM] Could not wake the device display; scrcpy will try to power it on.");
        return;
    }
    let deadline =
        tokio::time::Instant::now() + Duration::from_secs(DISPLAY_WAKE_SETTLE_TIMEOUT_SECS);
    while tokio::time::Instant::now() < deadline {
        if read_display_power_state(adb_exe_path, device).await {
            events.log("[SYSTEM] Device display is awake.");
            return;
        }
        tokio::time::sleep(Duration::from_millis(DISPLAY_WAKE_POLL_INTERVAL_MS)).await;
    }
    events.log("[SYSTEM] Device display did not report as awake; scrcpy will try to power it on.");
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[cfg(unix)]
    async fn pid_is_alive(pid: u32) -> bool {
        StdCommand::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn terminate_child_escalates_when_sigterm_is_ignored() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        // `exec` keeps the ignored SIGTERM disposition, so only the forced
        // kill can end this process. The readiness line proves the trap is
        // installed before the test signals.
        let mut child = tokio::process::Command::new("sh")
            .args(["-c", "trap '' TERM; echo ready; exec sleep 30"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn");
        let pid = child.id().expect("pid");
        let stdout = child.stdout.take().expect("stdout");
        let mut line = String::new();
        BufReader::new(stdout)
            .read_line(&mut line)
            .await
            .expect("readiness line");
        assert_eq!(line.trim(), "ready");

        let graceful = terminate_child(&mut child, Duration::from_millis(300)).await;
        assert!(!graceful);
        for _ in 0..20 {
            if !pid_is_alive(pid).await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("child {pid} survived the timeout");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn force_kill_pid_terminates_the_process() {
        let mut child = tokio::process::Command::new("sleep")
            .arg("30")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn");
        let pid = child.id().expect("pid");
        force_kill_pid(pid);
        let status = tokio::time::timeout(Duration::from_secs(3), child.wait())
            .await
            .expect("wait")
            .expect("status");
        assert!(!status.success());
        assert!(!pid_is_alive(pid).await);
    }
}
