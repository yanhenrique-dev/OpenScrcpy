//! Shared data shapes exchanged between the platform services and the UI.
//!
//! Field names stay camelCase so JSON payloads remain wire compatible with
//! existing storage and event consumers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Payload of the shared `scrcpy-status` event. Download progress and session
/// state share the channel; only one group of fields is present at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStatusEvent {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub running: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Set when reason is "exited"; false means scrcpy failed or was killed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl SessionStatusEvent {
    pub fn downloading(message: impl Into<String>) -> Self {
        Self {
            kind: Some("downloading".into()),
            success: Some(true),
            message: Some(message.into()),
            ..Self::default()
        }
    }

    pub fn download_progress(percent: u64) -> Self {
        Self {
            kind: Some("download-progress".into()),
            percent: Some(percent),
            ..Self::default()
        }
    }

    pub fn download_complete(message: impl Into<String>) -> Self {
        Self {
            kind: Some("download-complete".into()),
            success: Some(true),
            message: Some(message.into()),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MdnsDevice {
    pub name: String,
    pub service: String,
    pub address: String,
}

/// True when an mDNS discovery entry matches a serial currently reported by
/// `adb devices` (either its plain address or one of its mDNS transport
/// serial names, including the `(2)` conflict form).
pub fn is_mdns_device_connected(dev: &MdnsDevice, devices: &[String]) -> bool {
    let mut serials = Vec::new();
    let service = dev.service.trim_matches('.');
    if !service.is_empty() {
        let suffix = format!(".{service}");
        serials.push(format!("{}{}", dev.name, suffix));
        serials.push(format!("{} (2){}", dev.name, suffix));
        serials.push(format!("{}{} (2)", dev.name, suffix));
    }
    for suffix in ["._adb-tls-connect._tcp", "._adb-tls-connect._udp"] {
        serials.push(format!("{}{}", dev.name, suffix));
        serials.push(format!("{} (2){}", dev.name, suffix));
        serials.push(format!("{}{} (2)", dev.name, suffix));
    }
    devices.contains(&dev.address) || devices.iter().any(|d| serials.contains(d))
}

/// ADB reports wireless devices either as mDNS names (containing dots) or as
/// `ip:port` serials (containing a colon).
pub fn is_wireless_serial(serial: &str) -> bool {
    serial.contains('.') || serial.contains(':')
}

/// Strips the port from an `ip:port` / `[ipv6]:port` address while keeping
/// bracketed IPv6 and bare IPv6 values intact.
pub fn mdns_host_ip(address: &str) -> String {
    let value = address.trim();
    if value.starts_with('[') {
        return match value.find(']') {
            Some(close) if close > 0 => value[..=close].to_string(),
            _ => value.to_string(),
        };
    }
    let Some(last_colon) = value.rfind(':') else {
        return value.to_string();
    };
    if last_colon == 0 {
        return value.to_string();
    }
    let host = &value[..last_colon];
    if host.contains(':') {
        return value.to_string();
    }
    host.to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommandResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnavailableDevice {
    pub serial: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceListResult {
    #[serde(default)]
    pub error: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default)]
    pub devices: Vec<String>,
    #[serde(default)]
    pub device_models: BTreeMap<String, String>,
    #[serde(default)]
    pub unavailable: Vec<UnavailableDevice>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MdnsDevicesResult {
    #[serde(default)]
    pub error: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default)]
    pub services: Vec<MdnsDevice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadStatus {
    pub found: bool,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderDriverOption {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderDriverSupport {
    pub host_os: String,
    pub supports_render_driver: bool,
    pub supported_drivers: Vec<RenderDriverOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceGroup {
    pub name: String,
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    Light,
    Dark,
    System,
}

impl ColorMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" => Some(Self::System),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowPosition {
    pub x: f64,
    pub y: f64,
}

/// Per-device remembered scrcpy window positions (keyed by serial).
pub type WindowPositions = BTreeMap<String, WindowPosition>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdns_helpers_match_the_frontend() {
        let device = MdnsDevice {
            name: "adb-Phone".into(),
            service: "_adb-tls-connect._tcp".into(),
            address: "192.168.0.5:5555".into(),
        };
        assert!(is_mdns_device_connected(
            &device,
            &["192.168.0.5:5555".to_string()]
        ));
        assert!(is_mdns_device_connected(
            &device,
            &["adb-Phone._adb-tls-connect._tcp".to_string()]
        ));
        assert!(is_mdns_device_connected(
            &device,
            &["adb-Phone._adb-tls-connect._tcp (2)".to_string()]
        ));
        assert!(is_mdns_device_connected(
            &device,
            &["adb-Phone (2)._adb-tls-connect._tcp".to_string()]
        ));
        assert!(!is_mdns_device_connected(
            &device,
            &["192.168.0.6:5555".to_string()]
        ));
    }

    #[test]
    fn wireless_serial_detection() {
        assert!(is_wireless_serial("192.168.0.5:5555"));
        assert!(is_wireless_serial("adb-Phone._adb-tls-connect._tcp"));
        assert!(!is_wireless_serial("ZY22MGW35T"));
    }

    #[test]
    fn mdns_host_ip_handles_ipv4_ipv6_and_brackets() {
        assert_eq!(mdns_host_ip("192.168.0.5:5555"), "192.168.0.5");
        assert_eq!(mdns_host_ip("[fe80::1]:42657"), "[fe80::1]");
        assert_eq!(mdns_host_ip("fe80::1"), "fe80::1");
        assert_eq!(mdns_host_ip("::1"), "::1");
        assert_eq!(mdns_host_ip("[fe80::1]"), "[fe80::1]");
    }

    #[test]
    fn device_list_result_serializes_like_tauri_payloads() {
        let mut result = DeviceListResult::default();
        result.devices.push("ZY22MGW35T".into());
        result
            .device_models
            .insert("ZY22MGW35T".into(), "SM S911B".into());
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(value["error"], false);
        assert_eq!(value["devices"][0], "ZY22MGW35T");
        assert_eq!(value["deviceModels"]["ZY22MGW35T"], "SM S911B");
    }
}
