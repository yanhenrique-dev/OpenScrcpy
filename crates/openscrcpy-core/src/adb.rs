//! Pure parsers for `adb` output.

use std::collections::HashSet;

use crate::models::{DeviceListResult, MdnsDevice, UnavailableDevice};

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

/// Parses `adb mdns services` output into unique discovery records.
pub fn parse_mdns_services(output: &str) -> Vec<MdnsDevice> {
    let mut services = Vec::new();
    let mut seen = HashSet::new();
    for line in output.lines().skip(1) {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let name = parts[0].trim();
        let service = parts[1].trim();
        let address = parts[2].trim();
        let key = format!("{}|{}|{}", name, service, address);
        if seen.insert(key) {
            services.push(MdnsDevice {
                name: name.to_string(),
                service: service.to_string(),
                address: address.to_string(),
            });
        }
    }
    services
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
        let segs: Vec<&str> = candidate.split('.').collect();
        let is_v4 = segs.len() == 4
            && segs
                .iter()
                .all(|s| !s.is_empty() && s.len() <= 3 && s.chars().all(|c| c.is_ascii_digit()));
        if is_v4 {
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
    fn finds_wlan_ipv4() {
        assert_eq!(
            find_wlan_ipv4("inet 10.0.0.5/24 brd 10.0.0.255 scope global wlan0 src"),
            Some("10.0.0.5".into())
        );
        assert_eq!(find_wlan_ipv4("inet fe80::1/64 src ::1"), None);
        assert_eq!(find_wlan_ipv4(""), None);
        assert_eq!(find_wlan_ipv4("src"), None);
    }
}
