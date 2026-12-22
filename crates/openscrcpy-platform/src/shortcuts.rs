//! Cross-platform global OS shortcuts.
//!
//! Ctrl+Alt+Shift+C re-centres the active device's mirror window. A true
//! OS-level global shortcut, so it works regardless of which window has
//! keyboard focus.

use std::sync::Arc;

use crate::state::ScrcpyState;

#[cfg(target_os = "linux")]
mod platform {
    use std::sync::Arc;

    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

    use super::ScrcpyState;

    pub struct GlobalShortcuts {
        _manager: GlobalHotKeyManager,
    }

    pub fn register(state: Arc<ScrcpyState>) -> Result<GlobalShortcuts, String> {
        let manager = GlobalHotKeyManager::new().map_err(|error| format!("{error:?}"))?;
        let recenter = HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
            Code::KeyC,
        );
        manager
            .register(recenter)
            .map_err(|error| format!("{error:?}"))?;
        let recenter_id = recenter.id();
        std::thread::spawn(move || {
            let receiver = GlobalHotKeyEvent::receiver();
            while let Ok(event) = receiver.recv() {
                if event.id() == recenter_id && event.state() == HotKeyState::Pressed {
                    state.recenter_active_device();
                }
            }
        });
        Ok(GlobalShortcuts { _manager: manager })
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    pub struct GlobalShortcuts;

    pub fn register(_state: std::sync::Arc<super::ScrcpyState>) -> Result<GlobalShortcuts, String> {
        Err("global shortcuts are not implemented on this platform".to_string())
    }
}

pub use platform::{GlobalShortcuts, register};

/// Registers the global shortcuts for the lifetime of the app. Non-fatal:
/// without X11/Wayland hotkey support the in-app recentre button still works.
pub fn register_with_logging(state: Arc<ScrcpyState>) -> Option<GlobalShortcuts> {
    match register(state) {
        Ok(shortcuts) => Some(shortcuts),
        Err(error) => {
            eprintln!("[shortcuts] failed to register global shortcuts: {error}");
            None
        }
    }
}
