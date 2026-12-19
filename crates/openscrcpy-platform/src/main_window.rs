//! Hide and restore the OpenScrcpy main window for background/tray mode.
//!
//! GPUI 0.3 only exposes `minimize_window()`, which keeps the window in the
//! taskbar. Background mode promises to hide the window to the tray instead,
//! so on Linux this uses the compositor integration available: KWin scripting
//! on KDE Wayland (skip taskbar/pager/switcher + minimize) and `xdotool`
//! unmap/map on X11 sessions.

#[cfg(target_os = "linux")]
use std::process::Command;

/// Hides the main window owned by `pid` from the screen/taskbar while keeping
/// the process, its tray icon and any running sessions alive.
pub fn hide(pid: u32) {
    #[cfg(target_os = "linux")]
    {
        if pid == 0 {
            return;
        }
        if crate::kwin::is_kde() {
            crate::kwin::hide(pid);
            return;
        }
        if std::env::var_os("DISPLAY").is_some() {
            std::thread::spawn(move || {
                if let Some(window) = find_x11_window(pid) {
                    let _ = Command::new("xdotool")
                        .args(["windowunmap", &window.to_string()])
                        .status();
                }
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = pid;
}

/// Restores and focuses the main window after [`hide`].
pub fn restore(pid: u32) {
    #[cfg(target_os = "linux")]
    {
        if pid == 0 {
            return;
        }
        if crate::kwin::is_kde() {
            crate::kwin::present(pid);
            return;
        }
        if std::env::var_os("DISPLAY").is_some() {
            std::thread::spawn(move || {
                if let Some(window) = find_x11_window(pid) {
                    let id = window.to_string();
                    let _ = Command::new("xdotool").args(["windowmap", &id]).status();
                    let _ = Command::new("xdotool")
                        .args(["windowactivate", &id])
                        .status();
                }
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = pid;
}

#[cfg(target_os = "linux")]
fn find_x11_window(pid: u32) -> Option<u32> {
    let output = Command::new("xdotool")
        .args(["search", "--pid", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.trim().parse::<u32>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_pid_is_a_noop() {
        hide(0);
        restore(0);
    }
}
