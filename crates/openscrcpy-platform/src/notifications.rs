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
        let title = title.to_string();
        let body = body.to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = notify_rust::Notification::new()
                .appname("OpenScrcpy")
                .summary(&title)
                .body(&body)
                .show()
                .map(|_| ())
                .map_err(|error| error.to_string());
            let _ = tx.send(result);
        });
        match rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                eprintln!("[SYSTEM] Desktop notification failed: {error}");
                Err(error)
            }
            Err(_) => {
                let error = "Desktop notification timed out".to_string();
                eprintln!("[SYSTEM] {error}");
                Err(error)
            }
        }
    }
}
