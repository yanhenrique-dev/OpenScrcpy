//! Shared backend state for platform services and the GPUI shell.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use openscrcpy_core::session::{StopRequest, WindowPositionSamples};
use tokio::sync::{Notify, oneshot};

use crate::events::EventBus;
use crate::paths::HostPaths;
use crate::window;

/// One running session. The monitor task owns the child; the registry keeps
/// the PID to target, a channel to ask the task to stop, and a notification
/// that it finished.
pub struct SessionHandle {
    pub generation: u64,
    /// Whether this session owns the persisted mirror-window position.
    pub track_position: bool,
    pub pid: Arc<AtomicU32>,
    pub stop: oneshot::Sender<StopRequest>,
    pub done: Arc<Notify>,
    pub window_samples: Arc<Mutex<WindowPositionSamples>>,
}

/// A session whose child is still being stopped or replaced. Kept visible so
/// another start and app teardown cannot spawn a duplicate or lose the child.
#[derive(Clone)]
pub struct StoppingSession {
    pub generation: u64,
    pub pid: Arc<AtomicU32>,
    pub done: Arc<Notify>,
}

pub struct ScrcpyState {
    pub sessions: Mutex<HashMap<String, SessionHandle>>,
    pub stopping_devices: Mutex<HashMap<String, StoppingSession>>,
    pub starting_devices: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub binary_swap: tokio::sync::Mutex<()>,
    pub download_lock: tokio::sync::Mutex<()>,
    pub mic_sink_lock: tokio::sync::Mutex<()>,
    pub mic_sink_users: AtomicUsize,
    pub mic_default_source_users: AtomicUsize,
    pub mic_previous_default_source: Mutex<Option<String>>,
    pub session_generations: Mutex<HashMap<String, u64>>,
    pub active_device: Mutex<Option<String>>,
    pub background_mode: AtomicBool,
    pub teardown_complete: AtomicBool,
    pub events: EventBus,
    pub paths: HostPaths,
}

impl ScrcpyState {
    pub fn new(paths: HostPaths) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            stopping_devices: Mutex::new(HashMap::new()),
            starting_devices: Mutex::new(HashMap::new()),
            binary_swap: tokio::sync::Mutex::new(()),
            download_lock: tokio::sync::Mutex::new(()),
            mic_sink_lock: tokio::sync::Mutex::new(()),
            mic_sink_users: AtomicUsize::new(0),
            mic_default_source_users: AtomicUsize::new(0),
            mic_previous_default_source: Mutex::new(None),
            session_generations: Mutex::new(HashMap::new()),
            active_device: Mutex::new(None),
            background_mode: AtomicBool::new(false),
            teardown_complete: AtomicBool::new(false),
            events: EventBus::new(),
            paths,
        }
    }

    pub fn set_active_device(&self, device: Option<String>) {
        *self.active_device.lock().unwrap_or_else(|e| e.into_inner()) = device;
    }

    /// Re-centres the running mirror window for `device`.
    pub fn recenter_device(&self, device: &str) {
        let pid = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(device)
            .map(|s| s.pid.load(Ordering::Relaxed))
            .filter(|pid| *pid != 0);
        if let Some(pid) = pid {
            window::recenter_window(pid);
        }
    }

    /// Re-centres the currently active device's mirror window (global shortcut).
    pub fn recenter_active_device(&self) {
        let device = self
            .active_device
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(device) = device {
            self.recenter_device(&device);
        }
    }

    pub fn background_mode(&self) -> bool {
        self.background_mode.load(Ordering::Relaxed)
    }

    pub fn set_background_mode(&self, enabled: bool) {
        self.background_mode.store(enabled, Ordering::Relaxed);
    }
}
