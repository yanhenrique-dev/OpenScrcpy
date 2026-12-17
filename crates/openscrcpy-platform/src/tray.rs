//! System tray controller and the "keep running in the background" policy.
//!
//! On Linux the tray is a freedesktop StatusNotifierItem implemented with
//! `ksni`, so it works on KDE, GNOME (AppIndicator extension) and any other
//! SNI host without linking libappindicator. Labels are localized by the UI
//! and validated with `validate::tray_label` before reaching this module.

use tokio::sync::mpsc::UnboundedSender;

pub const TRAY_ID: &str = "openscrcpy";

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

        fn icon_pixmap(&self) -> Vec<Icon> {
            vec![icon(22), icon(44)]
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
            self.handle.is_some()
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
            if let Some(handle) = &self.handle {
                handle.update(|tray| {
                    tray.show_label = show;
                    tray.quit_label = quit;
                });
                return Ok(());
            }
            let tray = linux::OpenScrcpyTray {
                show_label: show,
                quit_label: quit,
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
            let _ = (enabled, labels, events);
            Err("system tray is not implemented on this platform yet".to_string())
        }
    }
}

/// True when the tray can be probed from the desktop environment. Used by the
/// UI to explain a rejected background-mode toggle.
pub fn tray_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        // StatusNotifierWatcher is the standard SNI host on KDE/GNOME.
        zbus::blocking::Connection::session()
            .and_then(|connection| {
                connection.call_method(
                    Some("org.kde.StatusNotifierWatcher"),
                    "/StatusNotifierWatcher",
                    Some("org.freedesktop.DBus.Peer"),
                    "Ping",
                    &(),
                )
            })
            .is_ok()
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
}
