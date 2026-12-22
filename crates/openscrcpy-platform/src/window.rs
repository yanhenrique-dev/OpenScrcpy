//! scrcpy window tracking, recentring, child termination and ADB helpers
//! shared by the session manager and microphone sidecars.

use std::process::{Command as StdCommand, Output, Stdio};
use std::time::{Duration, Instant};

/// Runs a short helper (`xdotool`/`osascript`/etc.) with a bounded wait and
/// kills its process group on timeout so a stuck desktop helper cannot block
/// the session monitor forever.
fn command_output_timeout(mut cmd: StdCommand, timeout: Duration) -> Option<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().ok()?;
    #[cfg(unix)]
    let pid = child.id();
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    child.wait_with_output().ok()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const WINDOW_HELPER_TIMEOUT: Duration = Duration::from_secs(3);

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
        let mut cmd = StdCommand::new("xdotool");
        cmd.args(["search", "--pid", &pid_str, "getwindowgeometry", "--shell"]);
        if let Some(output) = command_output_timeout(cmd, WINDOW_HELPER_TIMEOUT)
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
        let mut cmd = StdCommand::new("osascript");
        cmd.args(["-e", &script]);
        let output = command_output_timeout(cmd, WINDOW_HELPER_TIMEOUT)?;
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
                "set screenX to (item 1 of screenBounds)\n",
                "set screenY to (item 2 of screenBounds)\n",
                "set screenW to (item 3 of screenBounds) - screenX\n",
                "set screenH to (item 4 of screenBounds) - screenY\n",
                "set position of win to {{screenX + ((screenW - winW) / 2), screenY + ((screenH - winH) / 2)}}\n",
                "set frontmost of proc to true\n",
                "end try\n",
                "end tell"
            ),
            pid
        );
        let mut cmd = StdCommand::new("osascript");
        cmd.args(["-e", &script]);
        let _ = command_output_timeout(cmd, WINDOW_HELPER_TIMEOUT);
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
fn parse_xrandr_monitors(text: &str) -> Vec<(i32, i32, i32, i32)> {
    let mut monitors = Vec::new();
    for line in text.lines() {
        let Some(geometry) = line.split_whitespace().find(|part| part.contains('/')) else {
            continue;
        };
        // 1920/344x1080/193+0+0
        let Some((width_part, rest)) = geometry.split_once('x') else {
            continue;
        };
        let Ok(width) = width_part.split('/').next().unwrap_or("").parse::<i32>() else {
            continue;
        };
        let height = rest.split('/').next().unwrap_or("").parse::<i32>();
        let Ok(height) = height else {
            continue;
        };
        let Some(first_plus) = rest.find('+') else {
            continue;
        };
        let coords = &rest[first_plus..];
        let mut nums = coords.split('+').filter(|part| !part.is_empty());
        let (Some(x), Some(y)) = (
            nums.next().and_then(|v| v.parse::<i32>().ok()),
            nums.next().and_then(|v| v.parse::<i32>().ok()),
        ) else {
            continue;
        };
        monitors.push((x, y, width, height));
    }
    monitors
}

#[cfg(target_os = "linux")]
fn recenter_window_xdotool(pid: u32) -> bool {
    let pid_str = pid.to_string();
    let mut search_cmd = StdCommand::new("xdotool");
    search_cmd.args(["search", "--pid", &pid_str]);
    let Some(search_out) = command_output_timeout(search_cmd, WINDOW_HELPER_TIMEOUT) else {
        return false;
    };
    let Some(window_id) = String::from_utf8_lossy(&search_out.stdout)
        .lines()
        .next()
        .map(str::to_string)
    else {
        return false;
    };
    let mut geom_cmd = StdCommand::new("xdotool");
    geom_cmd.args(["getwindowgeometry", "--shell", &window_id]);
    let Some(geom_out) = command_output_timeout(geom_cmd, WINDOW_HELPER_TIMEOUT) else {
        return false;
    };
    let geom_text = String::from_utf8_lossy(&geom_out.stdout);
    let (Some(w), Some(h)) = (
        parse_shell_var_int(&geom_text, "WIDTH"),
        parse_shell_var_int(&geom_text, "HEIGHT"),
    ) else {
        return false;
    };
    let cur_x = parse_shell_var_int(&geom_text, "X").unwrap_or(0);
    let cur_y = parse_shell_var_int(&geom_text, "Y").unwrap_or(0);
    let mut monitor = None;
    let mut xrandr = StdCommand::new("xrandr");
    xrandr.arg("--listmonitors");
    if let Some(out) = command_output_timeout(xrandr, WINDOW_HELPER_TIMEOUT) {
        let monitors = parse_xrandr_monitors(&String::from_utf8_lossy(&out.stdout));
        let center_x = cur_x + w / 2;
        let center_y = cur_y + h / 2;
        monitor = monitors
            .iter()
            .copied()
            .find(|(mx, my, mw, mh)| {
                center_x >= *mx && center_x <= mx + mw && center_y >= *my && center_y <= my + mh
            })
            .or_else(|| monitors.first().copied());
    }
    let (mx, my, screen_w, screen_h) = match monitor {
        Some((mx, my, mw, mh)) => (mx, my, mw, mh),
        None => {
            let mut display_cmd = StdCommand::new("xdotool");
            display_cmd.arg("getdisplaygeometry");
            let Some(display_out) = command_output_timeout(display_cmd, WINDOW_HELPER_TIMEOUT)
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
            (0, 0, screen_w, screen_h)
        }
    };
    let x = (mx + (screen_w - w).max(0) / 2).to_string();
    let y = (my + (screen_h - h).max(0) / 2).to_string();
    let mut move_cmd = StdCommand::new("xdotool");
    move_cmd.args(["windowmove", &window_id, &x, &y]);
    let _ = command_output_timeout(move_cmd, WINDOW_HELPER_TIMEOUT);
    let mut activate = StdCommand::new("xdotool");
    activate.args(["windowactivate", &window_id]);
    let _ = command_output_timeout(activate, WINDOW_HELPER_TIMEOUT);
    true
}

/// Asks the child to exit, waits `grace`, then forces it. Returns whether the
/// graceful path was enough.
pub async fn terminate_child(child: &mut tokio::process::Child, grace: Duration) -> bool {
    #[cfg(target_os = "windows")]
    if let Some(pid) = child.id() {
        let mut cmd = StdCommand::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T"]);
        let _ = command_output_timeout(cmd, Duration::from_secs(1));
    }
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // Ignore failure and fall back to `start_kill` below.
        unsafe {
            libc::kill(pid as i32, libc::SIGTERM);
        }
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
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        if let Ok(handle) = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
            let _ = unsafe { TerminateProcess(handle, 1) };
            let _ = unsafe { CloseHandle(handle) };
        }
    }
    #[cfg(unix)]
    {
        unsafe {
            libc::kill(pid as i32, libc::SIGKILL);
        }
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
