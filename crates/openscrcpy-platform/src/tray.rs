//! System tray controller and the "keep running in the background" policy.
//!
//! On Linux the tray is a freedesktop StatusNotifierItem implemented with
//! `ksni`, so it works on KDE, GNOME (AppIndicator extension) and any other
//! SNI host without linking libappindicator. Labels are localized by the UI
//! and validated with `validate::tray_label` before reaching this module.

#[cfg(target_os = "linux")]
use std::path::PathBuf;

use tokio::sync::mpsc::UnboundedSender;

pub const TRAY_ID: &str = "openscrcpy";

/// Bundled application icon exported as a real file so StatusNotifierItem hosts
/// that resolve `IconName` (including KDE Plasma and Ayatana-based panels) can
/// load it directly, with the generated ARGB pixmaps kept as a fallback.
#[cfg(target_os = "linux")]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../../packaging/appimage/openscrcpy.png");

#[cfg(target_os = "linux")]
fn write_private_png(path: &PathBuf) -> bool {
    use std::io::Write as _;
    let Some(parent) = path.parent() else {
        return false;
    };
    if !crate::single_instance::ensure_private_dir(parent) {
        return false;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = parent.join(format!(".tray-{nanos}.tmp"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let Ok(mut file) = options.open(&temp) else {
        return false;
    };
    if file.write_all(TRAY_ICON_PNG).is_err() || file.flush().is_err() {
        let _ = std::fs::remove_file(&temp);
        return false;
    }
    if std::fs::rename(&temp, path).is_err() {
        let _ = std::fs::remove_file(&temp);
        return false;
    }
    true
}

#[cfg(target_os = "linux")]
fn tray_icon_file() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        candidates.push(PathBuf::from(runtime).join("openscrcpy-tray.png"));
    }
    if let Some(cache) = std::env::var_os("XDG_CACHE_HOME") {
        candidates.push(PathBuf::from(cache).join("openscrcpy").join("tray.png"));
    }
    for path in candidates {
        if write_private_png(&path) {
            return Some(path);
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let fallback = std::env::temp_dir().join(format!(
        "openscrcpy-tray-{}-{}.png",
        std::process::id(),
        nanos
    ));
    if write_private_png(&fallback) {
        Some(fallback)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayLabels {
    pub show: String,
    pub quit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Show,
    Quit,
}

#[cfg(target_os = "linux")]
mod linux {
    use ksni::menu::StandardItem;
    use ksni::{Icon, MenuItem, Tray};
    use tokio::sync::mpsc::UnboundedSender;

    use super::{TRAY_ID, TrayEvent};

    pub struct OpenScrcpyTray {
        pub show_label: String,
        pub quit_label: String,
        pub icon_path: String,
        pub events: UnboundedSender<TrayEvent>,
    }

    fn icon(size: i32) -> Icon {
        // Simple rounded-square phone icon, ARGB32 network byte order.
        let mut data = vec![0u8; (size * size * 4) as usize];
        let s = size as f32;
        let radius = s * 0.18;
        let (bg_r, bg_g, bg_b) = (0x25u8, 0x8bu8, 0xe8u8);
        let (fg_r, fg_g, fg_b) = (0xffu8, 0xffu8, 0xffu8);
        let left = s * 0.31;
        let right = s * 0.69;
        let top = s * 0.14;
        let bottom = s * 0.86;
        for y in 0..size {
            for x in 0..size {
                let fx = x as f32 + 0.5;
                let fy = y as f32 + 0.5;
                let cx = fx.clamp(radius, s - radius);
                let cy = fy.clamp(radius, s - radius);
                let dist = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                if dist > radius {
                    continue;
                }
                let in_phone = fx >= left && fx <= right && fy >= top && fy <= bottom;
                let in_screen = in_phone && fy > s * 0.2 && fy < s * 0.76;
                let (a, r, g, b) = if in_screen {
                    (255u8, fg_r, fg_g, fg_b)
                } else if in_phone {
                    (255, bg_r / 2, bg_g / 2, bg_b / 2)
                } else {
                    (255, bg_r, bg_g, bg_b)
                };
                let idx = ((y * size + x) * 4) as usize;
                data[idx] = a;
                data[idx + 1] = r;
                data[idx + 2] = g;
                data[idx + 3] = b;
            }
        }
        Icon {
            width: size,
            height: size,
            data,
        }
    }

    impl Tray for OpenScrcpyTray {
        const MENU_ON_ACTIVATE: bool = false;

        fn id(&self) -> String {
            TRAY_ID.to_string()
        }

        fn title(&self) -> String {
            "OpenScrcpy".to_string()
        }

        fn icon_name(&self) -> String {
            self.icon_path.clone()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            vec![icon(22), icon(44)]
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: "OpenScrcpy".to_string(),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.events.send(TrayEvent::Show);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem {
                    label: self.show_label.clone(),
                    activate: Box::new(|tray: &mut OpenScrcpyTray| {
                        let _ = tray.events.send(TrayEvent::Show);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: self.quit_label.clone(),
                    activate: Box::new(|tray: &mut OpenScrcpyTray| {
                        let _ = tray.events.send(TrayEvent::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }
}

pub struct TrayController {
    #[cfg(target_os = "linux")]
    handle: Option<ksni::blocking::Handle<linux::OpenScrcpyTray>>,
}

impl Default for TrayController {
    fn default() -> Self {
        Self::new()
    }
}

impl TrayController {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            handle: None,
        }
    }

    pub fn is_visible(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.handle
                .as_ref()
                .is_some_and(|handle| !handle.is_closed())
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }

    /// Creates or updates the tray when `enabled`, and removes it otherwise.
    pub fn configure(
        &mut self,
        enabled: bool,
        labels: &TrayLabels,
        events: UnboundedSender<TrayEvent>,
    ) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        {
            use ksni::blocking::TrayMethods;
            if !enabled {
                if let Some(handle) = self.handle.take() {
                    let _ = handle.shutdown();
                }
                return Ok(());
            }
            let show = openscrcpy_core::validate::tray_label(&labels.show)?;
            let quit = openscrcpy_core::validate::tray_label(&labels.quit)?;
            if let Some(handle) = &self.handle
                && !handle.is_closed()
            {
                let updated = handle.update(|tray| {
                    tray.show_label = show.clone();
                    tray.quit_label = quit.clone();
                });
                if updated.is_some() {
                    return Ok(());
                }
                // The tray service stopped between is_closed and update;
                // respawn below with the fresh labels.
            }
            if let Some(handle) = self.handle.take() {
                let _ = handle.shutdown();
            }
            let tray = linux::OpenScrcpyTray {
                show_label: show,
                quit_label: quit,
                icon_path: tray_icon_file()
                    .map(|path| path.to_string_lossy().to_string())
                    .unwrap_or_else(|| TRAY_ID.to_string()),
                events,
            };
            let handle = tray
                .spawn()
                .map_err(|error| format!("system tray is unavailable: {error}"))?;
            self.handle = Some(handle);
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (labels, events);
            if enabled {
                Err("system tray is not implemented on this platform yet".to_string())
            } else {
                Ok(())
            }
        }
    }
}

/// True when the tray can be probed from the desktop environment. Used by the
/// UI to explain a rejected background-mode toggle.
pub fn tray_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // StatusNotifierWatcher is the standard SNI host on KDE/GNOME.
            let available = zbus::blocking::Connection::session()
                .and_then(|connection| {
                    connection.call_method(
                        Some("org.kde.StatusNotifierWatcher"),
                        "/StatusNotifierWatcher",
                        Some("org.freedesktop.DBus.Peer"),
                        "Ping",
                        &(),
                    )
                })
                .is_ok();
            let _ = tx.send(available);
        });
        rx.recv_timeout(std::time::Duration::from_secs(1))
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_validated_before_reaching_the_tray() {
        let mut tray = TrayController::new();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let labels = TrayLabels {
            show: "a\nb".into(),
            quit: "Quit".into(),
        };
        assert!(tray.configure(true, &labels, tx.clone()).is_err());
        // Disabling never depends on labels and never fails.
        assert!(tray.configure(false, &labels, tx).is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tray_icon_png_asset_is_valid() {
        assert!(TRAY_ICON_PNG.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(TRAY_ICON_PNG.len() > 1024);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tray_pixmap_fallback_is_valid_argb32() {
        use ksni::Tray as _;

        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let tray = linux::OpenScrcpyTray {
            show_label: "Show".into(),
            quit_label: "Quit".into(),
            icon_path: String::new(),
            events: tx,
        };
        let pixmaps = tray.icon_pixmap();
        assert_eq!(pixmaps.len(), 2);
        for pixmap in pixmaps {
            assert!(pixmap.width > 0);
            assert_eq!(pixmap.width, pixmap.height);
            assert_eq!(
                pixmap.data.len(),
                (pixmap.width * pixmap.height * 4) as usize
            );
            let center = ((pixmap.height / 2 * pixmap.width + pixmap.width / 2) * 4) as usize;
            assert!(
                pixmap.data[center..center + 4]
                    .iter()
                    .any(|&byte| byte != 0)
            );
        }
    }
}
