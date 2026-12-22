//! Native notification policy: deduplication, suppression while focused and
//! plain-text sanitising. The platform backend only performs the actual send.

use std::collections::HashMap;
use std::sync::Arc;

use crate::i18n::I18n;

pub const DEDUP_MS: u64 = 30_000;
pub const SESSION_GRACE_MS: u64 = 15_000;

/// Native notifications render as plain text; strip control characters and
/// keep backend/device strings from producing multi-line or huge banners.
pub fn clean_text(value: &str, limit: usize) -> String {
    let replaced: String = value
        .chars()
        .map(|c| {
            let bidi_or_format = c.is_control()
                || matches!(
                    c,
                    '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{061C}'
                        | '\u{FEFF}'
                );
            if bidi_or_format { ' ' } else { c }
        })
        .collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(limit).collect()
}

/// Platform notification transport. Implementations must never panic;
/// returning an error only logs a warning.
pub trait NotificationBackend: Send + Sync {
    fn is_permission_granted(&self) -> bool {
        false
    }

    fn request_permission(&self) -> bool {
        false
    }

    fn send(&self, title: &str, body: &str) -> Result<(), String>;
}

/// Context needed to decide whether a notification may be delivered.
#[derive(Debug, Clone, Copy)]
pub struct NotifyContext {
    pub enabled: bool,
    pub in_background: bool,
    pub now_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notification {
    Enabled,
    SessionFailed,
    SessionEnded,
    DeviceAdded,
    DeviceRemoved,
    UpdateAvailable,
}

pub struct NotificationService {
    backend: Arc<dyn NotificationBackend>,
    last_sent: HashMap<String, u64>,
    session_ended_at: HashMap<String, u64>,
}

impl NotificationService {
    pub fn new(backend: Arc<dyn NotificationBackend>) -> Self {
        Self {
            backend,
            last_sent: HashMap::new(),
            session_ended_at: HashMap::new(),
        }
    }

    pub fn reset(&mut self) {
        self.last_sent.clear();
        self.session_ended_at.clear();
    }

    pub fn ensure_permission(&self) -> bool {
        if self.backend.is_permission_granted() {
            return true;
        }
        self.backend.request_permission()
    }

    pub fn notify(
        &mut self,
        notification: Notification,
        device: &str,
        version: &str,
        i18n: &I18n,
        ctx: NotifyContext,
    ) -> bool {
        self.notify_labeled(notification, device, device, version, i18n, ctx)
    }

    /// Like [`Self::notify`], but separates the stable notification key
    /// (`device_key`, e.g. the adb serial) from the text shown to the user
    /// (`device_label`, e.g. the friendly model name).
    pub fn notify_labeled(
        &mut self,
        notification: Notification,
        device_key: &str,
        device_label: &str,
        version: &str,
        i18n: &I18n,
        ctx: NotifyContext,
    ) -> bool {
        let (key, title, body, force) = match notification {
            Notification::Enabled => (
                "enabled".to_string(),
                i18n.t("notifications.enabledTitle"),
                i18n.t("notifications.enabledBody"),
                true,
            ),
            Notification::SessionFailed => (
                format!("session-start:{device_key}"),
                i18n.t("notifications.sessionFailedTitle"),
                i18n.tf(
                    "notifications.sessionFailedBody",
                    &[("device", device_label)],
                ),
                true,
            ),
            Notification::SessionEnded => (
                format!("session-end:{device_key}"),
                i18n.t("notifications.sessionEndedTitle"),
                i18n.tf(
                    "notifications.sessionEndedBody",
                    &[("device", device_label)],
                ),
                true,
            ),
            Notification::DeviceAdded => (
                format!("device-added:{device_key}"),
                i18n.t("notifications.deviceConnectedTitle"),
                i18n.tf(
                    "notifications.deviceConnectedBody",
                    &[("device", device_label)],
                ),
                false,
            ),
            Notification::DeviceRemoved => {
                // Unplugging a mirrored device already produced a session
                // ended notification; do not repeat the same event twice.
                if self
                    .session_ended_at
                    .get(device_key)
                    .is_some_and(|ended_at| ctx.now_ms.saturating_sub(*ended_at) < SESSION_GRACE_MS)
                {
                    return false;
                }
                (
                    format!("device-removed:{device_key}"),
                    i18n.t("notifications.deviceDisconnectedTitle"),
                    i18n.tf(
                        "notifications.deviceDisconnectedBody",
                        &[("device", device_label)],
                    ),
                    false,
                )
            }
            Notification::UpdateAvailable => (
                format!("update:{version}"),
                i18n.t("notifications.updateTitle"),
                i18n.tf("notifications.updateBody", &[("version", version)]),
                false,
            ),
        };

        if !ctx.enabled {
            return false;
        }
        if !force && !ctx.in_background {
            return false;
        }
        if let Some(previous) = self.last_sent.get(&key)
            && ctx.now_ms.saturating_sub(*previous) < DEDUP_MS
        {
            if notification == Notification::SessionEnded {
                self.session_ended_at
                    .insert(device_key.to_string(), ctx.now_ms);
            }
            return false;
        }
        let title = clean_text(&title, 80);
        let body = clean_text(&body, 180);
        match self.backend.send(&title, &body) {
            Ok(()) => {
                if notification == Notification::SessionEnded {
                    self.session_ended_at
                        .insert(device_key.to_string(), ctx.now_ms);
                }
                self.last_sent.insert(key, ctx.now_ms);
                true
            }
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockBackend {
        granted: Mutex<bool>,
        request_result: Mutex<bool>,
        sent: Mutex<Vec<(String, String)>>,
        fail: Mutex<bool>,
    }

    impl NotificationBackend for MockBackend {
        fn is_permission_granted(&self) -> bool {
            *self.granted.lock().unwrap()
        }

        fn request_permission(&self) -> bool {
            *self.request_result.lock().unwrap()
        }

        fn send(&self, title: &str, body: &str) -> Result<(), String> {
            if *self.fail.lock().unwrap() {
                return Err("no notification daemon".into());
            }
            self.sent
                .lock()
                .unwrap()
                .push((title.to_string(), body.to_string()));
            Ok(())
        }
    }

    fn ctx(enabled: bool, in_background: bool, now_ms: u64) -> NotifyContext {
        NotifyContext {
            enabled,
            in_background,
            now_ms,
        }
    }

    #[test]
    fn disabled_notifications_do_nothing() {
        let backend = Arc::new(MockBackend::default());
        let mut service = NotificationService::new(backend.clone());
        let i18n = I18n::new(Locale::En);
        assert!(!service.notify(
            Notification::DeviceAdded,
            "phone",
            "",
            &i18n,
            ctx(false, true, 1_000_000)
        ));
        assert!(backend.sent.lock().unwrap().is_empty());
    }

    #[test]
    fn suppresses_device_events_while_focused_but_not_session_errors() {
        let backend = Arc::new(MockBackend::default());
        let mut service = NotificationService::new(backend.clone());
        let i18n = I18n::new(Locale::En);
        let focused = ctx(true, false, 1_000_000);

        assert!(!service.notify(Notification::DeviceAdded, "phone", "", &i18n, focused));
        assert!(service.notify(Notification::SessionEnded, "phone", "", &i18n, focused));
        assert!(service.notify(Notification::SessionFailed, "phone", "", &i18n, focused));
        let sent = backend.sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].0, "Session ended");
        assert_eq!(sent[0].1, "The session on phone ended unexpectedly.");
    }

    #[test]
    fn clean_text_strips_c1_controls_and_suppresses_grace_only_after_send() {
        assert_eq!(clean_text("a\u{0085}b\u{0000}c", 50), "a b c");

        let backend = Arc::new(MockBackend::default());
        *backend.granted.lock().unwrap() = true;
        let mut service = NotificationService::new(backend.clone());
        let i18n = I18n::new(Locale::En);
        let disabled = NotifyContext {
            enabled: false,
            in_background: true,
            now_ms: 100_000,
        };
        assert!(!service.notify(Notification::SessionEnded, "serial-1", "", &i18n, disabled));
        let background = NotifyContext {
            enabled: true,
            in_background: true,
            now_ms: 200_000,
        };
        assert!(service.notify_labeled(
            Notification::DeviceRemoved,
            "serial-1",
            "Phone",
            "",
            &i18n,
            background
        ));
    }

    #[test]
    fn deduplicates_for_30_seconds_and_grace_after_session_end() {
        let backend = Arc::new(MockBackend::default());
        let mut service = NotificationService::new(backend.clone());
        let i18n = I18n::new(Locale::En);
        let background = |now| ctx(true, true, now);

        assert!(service.notify(
            Notification::DeviceAdded,
            "phone",
            "",
            &i18n,
            background(1_000_000)
        ));
        assert!(!service.notify(
            Notification::DeviceAdded,
            "phone",
            "",
            &i18n,
            background(1_001_000)
        ));
        assert!(service.notify(
            Notification::DeviceAdded,
            "phone",
            "",
            &i18n,
            background(1_030_001)
        ));

        assert!(service.notify(
            Notification::SessionEnded,
            "phone",
            "",
            &i18n,
            background(2_000_000)
        ));
        // Immediately removed: suppressed by grace period.
        assert!(!service.notify(
            Notification::DeviceRemoved,
            "phone",
            "",
            &i18n,
            background(2_000_100)
        ));
        assert!(service.notify(
            Notification::DeviceRemoved,
            "phone",
            "",
            &i18n,
            background(2_015_001)
        ));
    }

    #[test]
    fn backend_failure_returns_false_without_panicking() {
        let backend = Arc::new(MockBackend::default());
        *backend.fail.lock().unwrap() = true;
        let mut service = NotificationService::new(backend);
        let i18n = I18n::new(Locale::En);
        assert!(!service.notify(
            Notification::DeviceAdded,
            "phone",
            "",
            &i18n,
            ctx(true, true, 1_000_000)
        ));
    }

    #[test]
    fn permission_check_and_clean_text() {
        let backend = Arc::new(MockBackend::default());
        let service = NotificationService::new(backend.clone());
        *backend.request_result.lock().unwrap() = false;
        assert!(!service.ensure_permission());
        *backend.granted.lock().unwrap() = true;
        assert!(service.ensure_permission());

        assert_eq!(clean_text("  a\nb\tc  ", 20), "a b c");
        assert_eq!(clean_text(&"x".repeat(200), 10).chars().count(), 10);
        assert_eq!(clean_text("a\u{0000}b", 20), "a b");
    }
    #[test]
    fn clean_text_strips_bidi_and_format_controls() {
        assert_eq!(clean_text("safe\u{202E}txet\u{2066}ok", 50), "safe txet ok");
        assert_eq!(clean_text("a\u{200B}b\u{061C}c", 50), "a b c");
    }

    #[test]
    fn failed_session_end_does_not_start_grace_period() {
        let backend = Arc::new(MockBackend::default());
        let mut service = NotificationService::new(backend.clone());
        let i18n = I18n::new(Locale::En);
        *backend.fail.lock().unwrap() = true;
        assert!(!service.notify(
            Notification::SessionEnded,
            "phone",
            "",
            &i18n,
            ctx(true, true, 1_000_000)
        ));
        *backend.fail.lock().unwrap() = false;
        assert!(service.notify_labeled(
            Notification::DeviceRemoved,
            "phone",
            "Phone",
            "",
            &i18n,
            ctx(true, true, 1_000_100)
        ));
    }

    #[test]
    fn grace_period_does_not_treat_missing_entry_as_timestamp_zero() {
        let backend = Arc::new(MockBackend::default());
        let mut service = NotificationService::new(backend.clone());
        let i18n = I18n::new(Locale::En);
        assert!(service.notify_labeled(
            Notification::DeviceRemoved,
            "phone",
            "Phone",
            "",
            &i18n,
            ctx(true, true, 5)
        ));
    }
}
