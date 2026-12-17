//! Internal event bus replacing Tauri's `emit`/`listen` bridge.
//!
//! The Tauri frontend listened for four events (`scrcpy-status`,
//! `scrcpy-window-pos`, `scrcpy-audio-status`, `scrcpy-log`) plus the
//! microphone sidecars (`mic-route`, `mic-level`). The GPUI shell subscribes
//! to this typed bus once and fans out to the stores.

use openscrcpy_core::SessionStatusEvent;
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
pub enum AppEvent {
    /// One log line (may contain embedded newlines from stderr output).
    Log(String),
    /// Shared status channel: download progress and session lifecycle.
    Status(SessionStatusEvent),
    /// Per-device audio badge (`ok`, `warning`, `error`, `off`).
    AudioStatus { device: String, status: String },
    /// Resolved and persisted mirror window position.
    WindowPos { device: String, x: i32, y: i32 },
    /// Microphone route description for the bridge panel.
    MicRoute {
        device: String,
        text: String,
        in_virtual: bool,
    },
    /// Live microphone level in dB (-60..0) plus optional route text.
    MicLevel {
        device: String,
        db: f64,
        route: Option<String>,
        in_virtual: Option<bool>,
    },
}

/// Broadcast hub. Cloning is cheap and returns the same channel.
#[derive(Clone, Debug)]
pub struct EventBus {
    tx: broadcast::Sender<AppEvent>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(512);
        Self { tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.tx.subscribe()
    }

    /// Emits an event; with no subscribers the event is dropped silently.
    pub fn emit(&self, event: AppEvent) {
        let _ = self.tx.send(event);
    }

    pub fn log(&self, line: impl Into<String>) {
        self.emit(AppEvent::Log(line.into()));
    }

    pub fn status(&self, status: SessionStatusEvent) {
        self.emit(AppEvent::Status(status));
    }

    pub fn audio_status(&self, device: &str, status: &str) {
        self.emit(AppEvent::AudioStatus {
            device: device.to_string(),
            status: status.to_string(),
        });
    }

    pub fn window_pos(&self, device: &str, x: i32, y: i32) {
        self.emit(AppEvent::WindowPos {
            device: device.to_string(),
            x,
            y,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn delivers_events_to_subscribers_and_ignores_no_receivers() {
        let bus = EventBus::new();
        bus.log("nobody listening");
        let mut rx = bus.subscribe();
        bus.log("hello");
        match rx.recv().await.unwrap() {
            AppEvent::Log(line) => assert_eq!(line, "hello"),
            other => panic!("unexpected event: {other:?}"),
        }
        bus.audio_status("dev", "ok");
        match rx.recv().await.unwrap() {
            AppEvent::AudioStatus { device, status } => {
                assert_eq!(device, "dev");
                assert_eq!(status, "ok");
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
