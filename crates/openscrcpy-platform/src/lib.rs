//! Host services shared by the GPUI shell and (during the migration) the
//! Tauri backend: binaries, adb, sessions, downloads and system integrations.

pub mod binaries;
pub mod devices;
pub mod events;
pub mod http;
#[cfg(target_os = "linux")]
pub mod mic;
pub mod notifications;
pub mod paths;
pub mod session;
pub mod shortcuts;
pub mod single_instance;
pub mod state;
pub mod storage;
pub mod tray;
pub mod updater;
pub mod window;

#[cfg(target_os = "linux")]
pub mod kwin;

pub use events::{AppEvent, EventBus};
pub use paths::HostPaths;
pub use state::{ScrcpyState, SessionHandle};
