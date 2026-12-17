//! Desktop notification backend for the GPUI shell, using the freedesktop
//! notification daemon through `notify-rust`.

use openscrcpy_core::notifications::NotificationBackend;

#[derive(Debug, Default)]
pub struct DesktopNotifications;

impl NotificationBackend for DesktopNotifications {
    fn is_permission_granted(&self) -> bool {
        // Freedesktop notifications are permissionless; if no daemon is
        // running, `send` returns an error and the policy layer logs it.
        true
    }

    fn request_permission(&self) -> bool {
        true
    }

    fn send(&self, title: &str, body: &str) -> Result<(), String> {
        notify_rust::Notification::new()
            .appname("OpenScrcpy")
            .summary(title)
            .body(body)
            .show()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}
