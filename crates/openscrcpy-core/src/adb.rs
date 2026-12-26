//! Pure parsers for `adb` output.

use std::collections::HashSet;

use crate::models::{DeviceListResult, MdnsDevice, UnavailableDevice};

/// Charging state reported by `dumpsys battery`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryState {
    Charging,
    Discharging,
    NotCharging,
    Full,
    Unknown,
}

/// Parsed battery snapshot for a connected Android device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryInfo {
    pub percent: u8,
    pub state: BatteryState,
    pub ac_powered: bool,
    pub usb_powered: bool,
    pub wireless_powered: bool,
    pub dock_powered: bool,
}

impl BatteryInfo {
    pub fn is_charging(&self) -> bool {
        self.state == BatteryState::Charging
    }

    pub fn is_plugged(&self) -> bool {
        self.ac_powered || self.usb_powered || self.wireless_powered || self.dock_powered
    }
}

fn dumpsys_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "1" | "yes"
    )
}

/// Parses `adb shell dumpsys battery` output. `Dock powered` only appears on
/// newer Android versions, so its absence is treated as false.
pub fn parse_dumpsys_battery(output: &str) -> Option<BatteryInfo> {
    let mut level: Option<u32> = None;
    let mut scale: Option<u32> = None;
    let mut status: Option<u32> = None;
    let mut ac_powered = false;
    let mut usb_powered = false;
    let mut wireless_powered = false;
    let mut dock_powered = false;
    for line in output.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "level" => level = value.trim().parse().ok(),
            "scale" => scale = value.trim().parse().ok(),
            "status" => status = value.trim().parse().ok(),
            "AC powered" => ac_powered = dumpsys_bool(value),
            "USB powered" => usb_powered = dumpsys_bool(value),
            "Wireless powered" => wireless_powered = dumpsys_bool(value),
            "Dock powered" => dock_powered = dumpsys_bool(value),
            _ => {}
        }
    }
    let scale = scale.filter(|scale| *scale > 0)?;
    let level = level?;
    let percent = ((level as f64 / scale as f64) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u8;
    let state = match status {
        Some(2) => BatteryState::Charging,
        Some(3) => BatteryState::Discharging,
        Some(4) => BatteryState::NotCharging,
        Some(5) => BatteryState::Full,
        _ => BatteryState::Unknown,
    };
    Some(BatteryInfo {
        percent,
        state,
        ac_powered,
        usb_powered,
        wireless_powered,
        dock_powered,
    })
}

/// ADB device states that can appear in the second column of `adb devices -l`.
const KNOWN_ADB_STATES: &[&str] = &[
    "device",
    "offline",
    "unauthorized",
    "authorizing",
    "unknown",
    "bootloader",
    "recovery",
    "sideload",
    "host",
    "connecting",
    "rescue",
];

/// Returns the ADB device state starting at `tokens[index]`, including the
/// two-word `"no permissions"` state.
fn adb_state_at(tokens: &[&str], index: usize) -> Option<String> {
    let token = tokens[index];
    if KNOWN_ADB_STATES.contains(&token) {
        return Some(token.to_string());
    }
    if token == "no"
        && tokens
            .get(index + 1)
            .is_some_and(|next| next.trim_end_matches(';') == "permissions")
    {
        return Some("no permissions".to_string());
    }
    None
}

/// Parses one data line of `adb devices -l` output into `(serial, state)`.
///
/// The serial and state are whitespace-separated, but the serial itself can
/// contain a space (mDNS conflict form `adb-SERIAL (2)._adb-tls-connect._tcp`).
/// This finds the first token that starts a known ADB state and treats
/// everything before it as the serial.
pub fn parse_adb_device_line(line: &str) -> Option<(String, String)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let (state_idx, state) = tokens
        .iter()
        .enumerate()
        .find_map(|(index, _)| adb_state_at(&tokens, index).map(|state| (index, state)))?;
    if state_idx == 0 {
        return None;
    }
    Some((tokens[..state_idx].join(" "), state))
}

/// Extracts the `model:` field from a `adb devices -l` line.
pub fn extract_device_model(line: &str) -> Option<String> {
    let model = line
        .split_whitespace()
        .find_map(|t| t.strip_prefix("model:"))?;
    if model.is_empty() {
        return None;
    }
    Some(model.replace('_', " "))
}

/// Parses the complete `adb devices -l` output. Only the exact `device`
/// state is usable; every other state is reported as unavailable so the UI
/// can explain an unauthorized or offline phone.
pub fn parse_adb_devices(output: &str) -> DeviceListResult {
    let mut result = DeviceListResult::default();
    for line in output.lines().skip(1) {
        let Some((serial, state)) = parse_adb_device_line(line) else {
            continue;
        };
        if state != "device" {
            result.unavailable.push(UnavailableDevice {
                serial,
                state,
                model: extract_device_model(line),
            });
            continue;
        }
        if let Some(model) = extract_device_model(line) {
            result.device_models.insert(serial.clone(), model);
        }
        result.devices.push(serial);
    }
    result
}

const MAX_MDNS_SERVICES: usize = 64;
const MAX_MDNS_FIELD_CHARS: usize = 256;

/// Parses `adb mdns services` output into bounded unique discovery records.
pub fn parse_mdns_services(output: &str) -> Vec<MdnsDevice> {
    let mut services = Vec::new();
    let mut seen = HashSet::new();
    for line in output.lines().skip(1) {
        if services.len() >= MAX_MDNS_SERVICES {
            break;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let clean = |value: &str| -> Option<String> {
            let trimmed = value.trim();
            if trimmed.is_empty()
                || trimmed.chars().count() > MAX_MDNS_FIELD_CHARS
                || trimmed.chars().any(char::is_control)
            {
                None
            } else {
                Some(trimmed.to_string())
            }
        };
        let (Some(name), Some(service), Some(address)) =
            (clean(parts[0]), clean(parts[1]), clean(parts[2]))
        else {
            continue;
        };
        let key = format!("{name}|{service}|{address}");
        if seen.insert(key) {
            services.push(MdnsDevice {
                name,
                service,
                address,
            });
        }
    }
    services
}

/// Classifies the output of `adb connect`.
///
/// Recent adb versions often exit `0` even when the connection failed (for
/// example `failed to authenticate to ...`), so both stdout and stderr must be
/// inspected. Returns the human-readable detail on both success and failure.
pub fn parse_adb_connect_result(
    success_exit: bool,
    stdout: &str,
    stderr: &str,
) -> Result<String, String> {
    let out = stdout.trim();
    let err = stderr.trim();
    let combined = match (out.is_empty(), err.is_empty()) {
        (true, true) => String::new(),
        (false, true) => out.to_string(),
        (true, false) => err.to_string(),
        (false, false) => format!("{out}\n{err}"),
    };
    let lower = combined.to_ascii_lowercase();
    // Match failure *phrases*, not bare words: a legitimate hostname such as
    // `offline-phone.local:5555` or `timeout-device:5555` appears in the
    // success line `connected to ...`.
    const FAILURE_PHRASES: &[&str] = &[
        "failed to connect",
        "failed to authenticate",
        "cannot connect",
        "unable to connect",
        "could not connect",
        "couldn't connect",
        "connection refused",
        "no route to host",
        "timed out",
        "protocol fault",
        "device offline",
        "device unauthorized",
    ];
    let failed_line = combined.lines().any(|line| {
        let line = line.trim_start().to_ascii_lowercase();
        line.starts_with("failed")
            || line.starts_with("error:")
            || line.starts_with("adb: error")
            || line.starts_with("adb: failed")
    });
    let failed = !success_exit
        || combined.is_empty()
        || failed_line
        || FAILURE_PHRASES.iter().any(|needle| lower.contains(needle));
    if failed {
        return Err(if combined.is_empty() {
            "adb connect failed".to_string()
        } else {
            combined
        });
    }
    Ok(combined)
}

/// Pulls the first dotted-quad after `src`/`inet` out of `ip` output,
/// skipping IPv6 candidates.
pub fn find_wlan_ipv4(text: &str) -> Option<String> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        if *tok != "src" && *tok != "inet" {
            continue;
        }
        let Some(raw) = tokens.get(i + 1) else {
            continue;
        };
        let candidate = raw.split('/').next().unwrap_or("");
        if candidate.parse::<std::net::Ipv4Addr>().is_ok() {
            return Some(candidate.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_device_lines() {
        assert_eq!(
            parse_adb_device_line("ZY22MGW35T device"),
            Some(("ZY22MGW35T".into(), "device".into()))
        );
        assert_eq!(
            parse_adb_device_line("192.168.1.50:5555 device"),
            Some(("192.168.1.50:5555".into(), "device".into()))
        );
        assert_eq!(
            parse_adb_device_line("adb-ZY22MGW35T-Z3uXXq._adb-tls-connect._tcp device"),
            Some((
                "adb-ZY22MGW35T-Z3uXXq._adb-tls-connect._tcp".into(),
                "device".into()
            ))
        );
        assert_eq!(
            parse_adb_device_line("adb-ZY22MGW35T-Z3uXXq (2)._adb-tls-connect._tcp device"),
            Some((
                "adb-ZY22MGW35T-Z3uXXq (2)._adb-tls-connect._tcp".into(),
                "device".into()
            ))
        );
        assert_eq!(
            parse_adb_device_line(
                "ZY22MGW35T device usb:1-1 product:foo model:bar device:baz transport_id:1"
            ),
            Some(("ZY22MGW35T".into(), "device".into()))
        );
        assert_eq!(parse_adb_device_line(""), None);
        assert_eq!(parse_adb_device_line("List of devices attached"), None);
        assert_eq!(
            parse_adb_device_line("ZY22MGW35T no permissions;"),
            Some(("ZY22MGW35T".into(), "no permissions".into()))
        );
        assert_eq!(
            parse_adb_device_line("adb-ZY22MGW35T (2)._adb-tls-connect._tcp no permissions"),
            Some((
                "adb-ZY22MGW35T (2)._adb-tls-connect._tcp".into(),
                "no permissions".into()
            ))
        );
    }

    #[test]
    fn extracts_models() {
        assert_eq!(
            extract_device_model(
                "ZY22MGW35T device usb:1-1 product:foo model:SM_S911B device:baz transport_id:1"
            ),
            Some("SM S911B".into())
        );
        assert_eq!(extract_device_model("ZY22MGW35T device"), None);
    }

    #[test]
    fn parses_the_full_device_list() {
        let output = "List of devices attached\n\
             ZY22MGW35T device usb:1-1 product:foo model:SM_S911B transport_id:1\n\
             192.168.1.50:5555 device product:foo model:bar transport_id:2\n\
             emulator-5554 offline\n\
             0123456789ABCDEF unauthorized\n";
        let result = parse_adb_devices(output);
        assert_eq!(
            result.devices,
            vec!["ZY22MGW35T".to_string(), "192.168.1.50:5555".to_string()]
        );
        assert_eq!(
            result.device_models.get("ZY22MGW35T").map(String::as_str),
            Some("SM S911B")
        );
        assert_eq!(result.unavailable.len(), 2);
        assert_eq!(result.unavailable[0].serial, "emulator-5554");
        assert_eq!(result.unavailable[0].state, "offline");
        assert_eq!(result.unavailable[1].state, "unauthorized");
    }

    #[test]
    fn parses_mdns_services_and_deduplicates() {
        let output = "List of discovered mdns services\n\
             adb-Phone\t_adb-tls-connect._tcp\t192.168.0.5:5555\n\
             adb-Phone\t_adb-tls-connect._tcp\t192.168.0.5:5555\n\
             adb-Pair\t_adb-tls-pairing._tcp\t192.168.0.5:37099\n";
        let services = parse_mdns_services(output);
        assert_eq!(services.len(), 2);
        assert_eq!(services[0].name, "adb-Phone");
        assert_eq!(services[1].address, "192.168.0.5:37099");
    }

    #[test]
    fn mdns_parser_caps_entries_and_field_sizes() {
        let mut output = String::from("List of discovered mdns services\n");
        for index in 0..100 {
            output.push_str(&format!(
                "adb-{index}\t_adb-tls-connect._tcp\t192.168.0.{}:5555\n",
                index % 250
            ));
        }
        assert_eq!(parse_mdns_services(&output).len(), MAX_MDNS_SERVICES);

        let long = "x".repeat(MAX_MDNS_FIELD_CHARS + 1);
        let output = format!(
            "List\n{long}\t_adb-tls-connect._tcp\t192.168.0.5:5555\nok\t_adb-tls-connect._tcp\t192.168.0.6:5555\n"
        );
        let parsed = parse_mdns_services(&output);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "ok");
    }

    #[test]
    fn finds_wlan_ipv4() {
        assert_eq!(
            find_wlan_ipv4("inet 10.0.0.5/24 brd 10.0.0.255 scope global wlan0 src"),
            Some("10.0.0.5".into())
        );
        assert_eq!(find_wlan_ipv4("inet fe80::1/64 src ::1"), None);
        assert_eq!(find_wlan_ipv4(""), None);
        assert_eq!(find_wlan_ipv4("src"), None);
    }

    #[test]
    fn parses_dumpsys_battery_status_and_power_sources() {
        let output = "Current Battery Service state:\n\
            AC powered: false\n\
            USB powered: true\n\
            Wireless powered: false\n\
            status: 2\n\
            health: 2\n\
            present: true\n\
            level: 85\n\
            scale: 100\n\
            voltage: 4300\n\
            temperature: 280\n";
        let info = parse_dumpsys_battery(output).expect("battery info");
        assert_eq!(info.percent, 85);
        assert_eq!(info.state, BatteryState::Charging);
        assert!(info.is_charging());
        assert!(info.usb_powered);
        assert!(!info.ac_powered);
        assert!(!info.dock_powered);
        assert!(info.is_plugged());

        let full =
            parse_dumpsys_battery("status: 5\nlevel: 100\nscale: 100\nAC powered: true\n").unwrap();
        assert_eq!(full.state, BatteryState::Full);
        assert!(!full.is_charging());
        assert!(full.is_plugged());

        let scaled =
            parse_dumpsys_battery("status: 3\nlevel: 42\nscale: 200\nDock powered: true\n")
                .unwrap();
        assert_eq!(scaled.percent, 21);
        assert_eq!(scaled.state, BatteryState::Discharging);
        assert!(scaled.dock_powered);
    }

    #[test]
    fn rejects_incomplete_or_invalid_battery_dumps() {
        assert!(parse_dumpsys_battery("").is_none());
        assert!(parse_dumpsys_battery("level: 50\n").is_none());
        assert!(parse_dumpsys_battery("level: 50\nscale: 0\n").is_none());
        let clamped = parse_dumpsys_battery("level: 150\nscale: 100\n").unwrap();
        assert_eq!(clamped.percent, 100);
        assert_eq!(clamped.state, BatteryState::Unknown);
    }
    #[test]
    fn classifies_adb_connect_output_and_auth_failures() {
        assert_eq!(
            parse_adb_connect_result(true, "connected to 192.168.1.20:5555", ""),
            Ok("connected to 192.168.1.20:5555".to_string())
        );
        assert_eq!(
            parse_adb_connect_result(true, "already connected to 192.168.1.20:5555", ""),
            Ok("already connected to 192.168.1.20:5555".to_string())
        );
        assert!(
            parse_adb_connect_result(true, "", "failed to authenticate to 192.168.1.20:5555")
                .unwrap_err()
                .contains("failed to authenticate")
        );
        assert!(
            parse_adb_connect_result(
                true,
                "cannot connect to 192.168.1.20:5555: Connection refused",
                ""
            )
            .is_err()
        );
        assert!(
            parse_adb_connect_result(
                true,
                "connected to 192.168.1.20:5555",
                "failed to authenticate"
            )
            .is_err(),
            "stderr failures must invalidate a success-looking stdout"
        );
        assert!(parse_adb_connect_result(false, "connected to 192.168.1.20:5555", "").is_err());
        assert!(parse_adb_connect_result(false, "", "").is_err());
        assert_eq!(
            parse_adb_connect_result(true, "connected to offline-phone.local:5555", ""),
            Ok("connected to offline-phone.local:5555".to_string())
        );
        assert_eq!(
            parse_adb_connect_result(true, "connected to timeout-device:5555", ""),
            Ok("connected to timeout-device:5555".to_string())
        );
        assert!(
            parse_adb_connect_result(
                true,
                "adb: failed to connect to 'offline-phone.local:5555': Connection refused",
                ""
            )
            .is_err()
        );
    }
    #[test]
    fn connect_result_rejects_empty_and_adb_failed_output() {
        assert!(parse_adb_connect_result(true, "", "").is_err());
        assert!(
            parse_adb_connect_result(true, "adb: failed to connect to 1.2.3.4:5555", "").is_err()
        );
        assert_eq!(
            parse_adb_connect_result(true, "connected to 1.2.3.4:5555", "").unwrap(),
            "connected to 1.2.3.4:5555"
        );
    }

    #[test]
    fn adb_devices_reports_rescue_state_as_unavailable() {
        let list = parse_adb_devices("List of devices attached\nSERIAL1 rescue\n");
        assert!(list.devices.is_empty());
        assert!(
            list.unavailable
                .iter()
                .any(|u| u.serial == "SERIAL1" && u.state == "rescue")
        );
    }
}
