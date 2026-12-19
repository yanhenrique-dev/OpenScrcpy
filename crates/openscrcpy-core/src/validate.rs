//! Allowlist validation for values that become process arguments.
//!
//! The frontend is not a trust boundary: a stale localStorage entry or a
//! modified webview can send any string. Validate here, before it reaches
//! `adb` or `scrcpy`, and keep the accepted values in one place.

pub const VIDEO_CODECS: &[&str] = &["h264", "h265", "av1"];
pub const AUDIO_CODECS: &[&str] = &["auto", "opus", "aac", "flac", "raw"];
/// Mirror-mode audio sources exposed in the UI. Keep this aligned with
/// `MirrorAudioSource` in the frontend and with `--audio-source` values
/// understood by the supported scrcpy versions.
pub const MIRROR_AUDIO_SOURCES: &[&str] = &[
    "output",
    "playback",
    "mic",
    "voice-call",
    "voice-performance",
];
// scrcpy names the VOICE_COMMUNICATION source "mic-voice-communication".
// "voice-communication" is the value persisted by older OpenScrcpy builds;
// it stays accepted here and is normalized before it reaches the command
// line, so users with an old localStorage entry keep working.
pub const MIC_SOURCES: &[&str] = &["mic", "mic-voice-communication", "voice-communication"];
pub const MIC_CODECS: &[&str] = &["opus", "aac"];
pub const ROTATIONS: &[&str] = &["0", "90", "180", "270"];
pub const CAMERA_FACINGS: &[&str] = &["front", "back", "external"];
pub const RENDER_DRIVERS: &[&str] = &[
    "auto",
    "direct3d",
    "opengl",
    "opengles2",
    "opengles",
    "metal",
    "software",
    "vulkan",
];
pub const RESOLUTIONS: &[&str] = &["0", "3840", "2560", "1920", "1600", "1280", "1024", "800"];
pub const LIST_OPTIONS: &[&str] = &[
    "--list-cameras",
    "--list-camera-sizes",
    "--list-displays",
    "--list-encoders",
    "--list-apps",
];

// UI sliders: bitrate 1..50 Mbps, fps 30..120. The backend range is wider so
// a config written by an older build still works.
pub const FPS_RANGE: std::ops::RangeInclusive<u32> = 1..=240;
pub const BITRATE_RANGE: std::ops::RangeInclusive<u32> = 1..=100;
pub const VD_WIDTH_RANGE: std::ops::RangeInclusive<u32> = 160..=7680;
pub const VD_HEIGHT_RANGE: std::ops::RangeInclusive<u32> = 120..=4320;
pub const VD_DPI_RANGE: std::ops::RangeInclusive<u32> = 72..=1000;
pub const MIC_BITRATE_RANGE: std::ops::RangeInclusive<u32> = 32..=256;
pub const CAMERA_ZOOM_RANGE: std::ops::RangeInclusive<f32> = 1.0..=10.0;
pub const VIRTUAL_DISPLAY_NAME_MAX_CHARS: usize = 64;
pub const CAMERA_AR_MAX_LEN: usize = 16;

fn allowlisted(field: &str, value: Option<&str>, allowed: &[&str]) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!("Invalid {}: {:?}", field, value))
    }
}

pub fn video_codec(value: Option<&str>) -> Result<(), String> {
    allowlisted("video codec", value, VIDEO_CODECS)
}

pub fn audio_codec(value: Option<&str>) -> Result<(), String> {
    allowlisted("audio codec", value, AUDIO_CODECS)
}

pub fn mirror_audio_source(value: Option<&str>) -> Result<(), String> {
    allowlisted("mirror audio source", value, MIRROR_AUDIO_SOURCES)
}

pub fn mic_source(value: Option<&str>) -> Result<(), String> {
    allowlisted("microphone source", value, MIC_SOURCES)
}

/// Map the value saved by older builds to the source name scrcpy expects.
/// Everything else is returned unchanged (validation is responsible for
/// rejecting unknown values).
pub fn normalize_mic_source(value: &str) -> &str {
    match value {
        "voice-communication" => "mic-voice-communication",
        other => other,
    }
}

pub fn mic_codec(value: Option<&str>) -> Result<(), String> {
    allowlisted("microphone codec", value, MIC_CODECS)
}

pub fn rotation(value: Option<&str>) -> Result<(), String> {
    allowlisted("rotation", value, ROTATIONS)
}

pub fn camera_facing(value: Option<&str>) -> Result<(), String> {
    allowlisted("camera facing", value, CAMERA_FACINGS)
}

pub fn resolution(value: Option<&str>) -> Result<(), String> {
    allowlisted("resolution", value, RESOLUTIONS)
}

pub fn list_option(value: &str) -> Result<(), String> {
    allowlisted("list option", Some(value), LIST_OPTIONS)
}

pub fn render_driver(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    allowlisted("render driver", Some(value), RENDER_DRIVERS)?;
    if value != "auto"
        && !crate::render::is_driver_allowed_on_os(value, crate::render::detect_host_os())
    {
        return Err(format!(
            "Render driver {:?} is not supported on this OS",
            value
        ));
    }
    Ok(())
}

/// Camera ids are numeric on most devices but some OEMs use short names.
pub fn camera_id(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    if value.is_empty() {
        return Ok(());
    }
    if value.len() > 128
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
    {
        return Err(format!("Invalid camera id: {:?}", value));
    }
    Ok(())
}

/// `--camera-ar` accepts "sensor", "<num>:<den>", or a decimal value.
pub fn camera_aspect_ratio(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    if value == "0" || value == "sensor" || is_ratio_or_decimal(value) {
        return Ok(());
    }
    Err(format!("Invalid camera aspect ratio: {:?}", value))
}

pub fn is_ratio_or_decimal(value: &str) -> bool {
    if value.is_empty() || value.len() > CAMERA_AR_MAX_LEN {
        return false;
    }
    if let Some((num, den)) = value.split_once(':') {
        return !num.is_empty()
            && !den.is_empty()
            && num.chars().all(|c| c.is_ascii_digit())
            && den.chars().all(|c| c.is_ascii_digit())
            && num.parse::<u32>().is_ok_and(|v| v > 0)
            && den.parse::<u32>().is_ok_and(|v| v > 0);
    }
    let mut parts = value.split('.');
    let (Some(int), Some(frac), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !int.is_empty()
        && !frac.is_empty()
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.chars().all(|c| c.is_ascii_digit())
        && value.parse::<f32>().is_ok_and(|v| v > 0.0)
}

/// scrcpy accepts `#RGB` or `#RRGGBB`.
pub fn background_color(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    let Some(hex) = value.strip_prefix('#') else {
        return Err(format!("Invalid background color: {:?}", value));
    };
    if !matches!(hex.len(), 3 | 6) || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Invalid background color: {:?}", value));
    }
    Ok(())
}

/// scrcpy accepts `#RGB` or `#RRGGBB`; empty means the scrcpy default.
pub fn is_valid_background_color(value: &str) -> bool {
    let trimmed = value.trim();
    let Some(hex) = trimmed.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn normalize_background_color(value: Option<&str>) -> String {
    let trimmed = value.unwrap_or("").trim();
    if is_valid_background_color(trimmed) {
        trimmed.to_string()
    } else {
        String::new()
    }
}

/// Normalize the display name like the frontend validator: strip control chars
/// (C0, DEL and C1) and cap at 64 Unicode code points.
pub fn normalize_virtual_display_name(value: Option<&str>) -> String {
    let cleaned: String = value
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    trimmed
        .chars()
        .take(VIRTUAL_DISPLAY_NAME_MAX_CHARS)
        .collect()
}

/// Custom scrcpy folder supplied by the UI or persisted config. Empty/None is
/// valid (automatic resolution); anything else must be an absolute path with
/// no control characters so a stored value cannot silently redirect binary
/// resolution to a relative location.
pub fn scrcpy_path(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.chars().any(char::is_control) || trimmed.len() > 4096 {
        return Err("Invalid custom scrcpy path".to_string());
    }
    if !std::path::Path::new(trimmed).is_absolute() {
        return Err("Custom scrcpy path must be absolute".to_string());
    }
    Ok(())
}

/// Name of the virtual display created by `--new-display` (scrcpy 5.1+).
pub fn virtual_display_name(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    let name = value.trim();
    if name.is_empty() {
        return Ok(());
    }
    if name.chars().count() > VIRTUAL_DISPLAY_NAME_MAX_CHARS || name.chars().any(char::is_control) {
        return Err(format!("Invalid virtual display name: {:?}", value));
    }
    Ok(())
}

/// Hosts the UI is allowed to hand to the system browser. Keeping this list
/// in Rust means a compromised webview cannot open arbitrary URLs.
pub const EXTERNAL_URL_HOSTS: &[&str] = &["github.com", "obsproject.com", "liberapay.com"];

pub fn external_url(value: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 2048
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(format!("Invalid external URL: {:?}", value));
    }
    let Some(rest) = value.strip_prefix("https://") else {
        return Err(format!("External URL must use HTTPS: {:?}", value));
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Userinfo (`user@host`) and backslashes let browsers reinterpret the
    // authority; never accept them even when the prefix looks like an
    // allowlisted host.
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return Err(format!("Invalid external URL authority: {:?}", value));
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((host, after)) = bracketed.split_once(']') else {
            return Err(format!("Invalid external URL host: {:?}", value));
        };
        let port = if after.is_empty() {
            None
        } else {
            Some(
                after
                    .strip_prefix(':')
                    .ok_or_else(|| format!("Invalid external URL port: {:?}", value))?,
            )
        };
        (host, port)
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    if let Some(port) = port
        && (port.is_empty()
            || !port.chars().all(|c| c.is_ascii_digit())
            || port.parse::<u16>().map_or(true, |p| p == 0))
    {
        return Err(format!("Invalid external URL port: {:?}", value));
    }
    if host.is_empty()
        || !EXTERNAL_URL_HOSTS
            .iter()
            .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err(format!("External URL host not allowed: {:?}", value));
    }
    Ok(())
}

fn in_range(
    field: &str,
    value: Option<u32>,
    range: &std::ops::RangeInclusive<u32>,
) -> Result<(), String> {
    match value {
        Some(value) if !range.contains(&value) => Err(format!("Invalid {}: {}", field, value)),
        _ => Ok(()),
    }
}

pub fn virtual_display(
    width: Option<u32>,
    height: Option<u32>,
    dpi: Option<u32>,
) -> Result<(), String> {
    in_range("virtual display width", width, &VD_WIDTH_RANGE)?;
    in_range("virtual display height", height, &VD_HEIGHT_RANGE)?;
    in_range("virtual display dpi", dpi, &VD_DPI_RANGE)
}

pub fn fps(value: Option<u32>) -> Result<(), String> {
    match value {
        Some(value) if !FPS_RANGE.contains(&value) => Err(format!("Invalid fps: {}", value)),
        _ => Ok(()),
    }
}

pub fn bitrate(value: Option<u32>) -> Result<(), String> {
    match value {
        Some(value) if !BITRATE_RANGE.contains(&value) => {
            Err(format!("Invalid bitrate: {}", value))
        }
        _ => Ok(()),
    }
}

pub fn mic_bitrate(value: Option<u32>) -> Result<(), String> {
    in_range("mic bitrate", value, &MIC_BITRATE_RANGE)
}

pub fn camera_zoom(value: Option<f32>) -> Result<(), String> {
    match value {
        Some(value) if !value.is_finite() || !CAMERA_ZOOM_RANGE.contains(&value) => {
            Err(format!("Invalid camera zoom: {}", value))
        }
        _ => Ok(()),
    }
}

/// Tray menu labels come from the webview (localized strings), so they are
/// untrusted like any other IPC payload. Keep them single-line and short
/// enough for native menus without rejecting non-Latin scripts.
pub fn tray_label(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 64 || trimmed.chars().any(char::is_control) {
        return Err("Invalid tray label".to_string());
    }
    Ok(trimmed.to_string())
}

/// Device serials become the argument after `-s`. A leading `-` would let a
/// value be parsed as another adb/scrcpy flag.
pub fn device(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.trim().is_empty()
        || value.trim() != value
        || value.len() > 256
        || value.chars().any(char::is_control)
        || value.starts_with('-')
    {
        Err("Invalid device serial".to_string())
    } else {
        Ok(())
    }
}

pub const WINDOW_COORDINATE_LIMIT: i32 = 1_000_000;

pub fn window_coordinate(value: Option<i32>) -> Result<(), String> {
    if let Some(value) = value
        && (value as i64).abs() > WINDOW_COORDINATE_LIMIT as i64
    {
        return Err(format!("Invalid window position: {value}"));
    }
    Ok(())
}

pub fn record_path(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    if value.len() > 4096 || value.chars().any(char::is_control) {
        return Err("Invalid record path".to_string());
    }
    Ok(())
}

/// `adb connect`/`adb pair` accept an IPv4 address, optionally with a port,
/// or a hostname with a port. Whitespace and leading flags are rejected.
pub fn adb_address(value: &str) -> Result<(), String> {
    if value.is_empty() || value.chars().any(char::is_whitespace) || value.starts_with('-') {
        return Err("Invalid ADB address".to_string());
    }

    // Bracketed IPv6 literal with an explicit port: `[fe80::1]:5555`.
    if let Some(rest) = value.strip_prefix('[') {
        let Some((host, after)) = rest.split_once(']') else {
            return Err("Invalid ADB address".to_string());
        };
        let Some(port) = after.strip_prefix(':') else {
            return Err("Invalid ADB port".to_string());
        };
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("Invalid ADB address".to_string());
        }
        if port.is_empty()
            || !port.chars().all(|c| c.is_ascii_digit())
            || port.parse::<u16>().map_or(true, |p| p == 0)
        {
            return Err("Invalid ADB port".to_string());
        }
        return Ok(());
    }

    let Some((host, port)) = value.rsplit_once(':') else {
        return match value.parse::<std::net::Ipv4Addr>() {
            Ok(_) => Ok(()),
            Err(_) => Err("Invalid ADB address".to_string()),
        };
    };

    if port.is_empty()
        || !port.chars().all(|c| c.is_ascii_digit())
        || port.parse::<u16>().map_or(true, |p| p == 0)
    {
        return Err("Invalid ADB port".to_string());
    }

    let host_is_ipv4 = host.parse::<std::net::Ipv4Addr>().is_ok();
    let host_is_name = !host.is_empty()
        && host.len() <= 253
        && host.chars().any(|c| c.is_ascii_alphabetic())
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });

    if host_is_ipv4 || host_is_name {
        Ok(())
    } else {
        Err("Invalid ADB address".to_string())
    }
}

/// `adb pair` requires the six-digit code shown on the device.
pub fn pairing_code(value: &str) -> Result<(), String> {
    if value.len() == 6 && value.chars().all(|c| c.is_ascii_digit()) {
        Ok(())
    } else {
        Err("Invalid pairing code".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlists_accept_the_ui_values() {
        for codec in VIDEO_CODECS {
            assert!(video_codec(Some(codec)).is_ok(), "{codec}");
        }
        for codec in AUDIO_CODECS {
            assert!(audio_codec(Some(codec)).is_ok(), "{codec}");
        }
        for source in MIRROR_AUDIO_SOURCES {
            assert!(mirror_audio_source(Some(source)).is_ok(), "{source}");
        }
        for source in MIC_SOURCES {
            assert!(mic_source(Some(source)).is_ok(), "{source}");
        }
        for codec in MIC_CODECS {
            assert!(mic_codec(Some(codec)).is_ok(), "{codec}");
        }
        for value in ROTATIONS {
            assert!(rotation(Some(value)).is_ok(), "{value}");
        }
        assert!(fps(Some(1)).is_ok());
        assert!(fps(Some(240)).is_ok());
        assert!(bitrate(Some(1)).is_ok());
        assert!(bitrate(Some(100)).is_ok());
        assert!(video_codec(None).is_ok());
    }

    #[test]
    fn allowlists_reject_unknown_empty_and_uppercase_values() {
        assert!(video_codec(Some("vp9")).is_err());
        assert!(video_codec(Some("H264")).is_err());
        assert!(video_codec(Some("")).is_err());
        assert!(audio_codec(Some("AAC")).is_err());
        assert!(audio_codec(Some("")).is_err());
        assert!(mirror_audio_source(Some("speaker")).is_err());
        assert!(mirror_audio_source(Some("playback")).is_ok());
        assert!(mirror_audio_source(Some("voice-performance")).is_ok());
        assert!(mic_source(Some("speaker")).is_err());
        assert!(mic_source(Some("mic-voice-communication")).is_ok());
        assert_eq!(
            normalize_mic_source("voice-communication"),
            "mic-voice-communication"
        );
        assert_eq!(normalize_mic_source("mic"), "mic");
        assert!(mic_codec(Some("flac")).is_err());
        assert!(rotation(Some("45")).is_err());
        assert!(fps(Some(0)).is_err());
        assert!(fps(Some(241)).is_err());
        assert!(bitrate(Some(0)).is_err());
        assert!(bitrate(Some(101)).is_err());
    }

    #[test]
    fn device_rejects_leading_flag() {
        assert!(device("emulator-5554").is_ok());
        assert!(device("adb-ZY22MGW35T (2)._adb-tls-connect._tcp").is_ok());
        assert!(device("-s").is_err());
        assert!(device("--serial").is_err());
        assert!(device("").is_err());
        assert!(device("   ").is_err());
        assert!(device("bad\nserial").is_err());
        assert!(device(&"x".repeat(257)).is_err());
    }

    #[test]
    fn adb_address_accepts_ipv4_and_host_with_port() {
        assert!(adb_address("192.168.1.50").is_ok());
        assert!(adb_address("192.168.1.50:5555").is_ok());
        assert!(adb_address("adb.local:5555").is_ok());
    }

    #[test]
    fn adb_address_rejects_flags_spaces_and_bad_ports() {
        assert!(adb_address("-s").is_err());
        assert!(adb_address("192.168.1.50:5555 --help").is_err());
        assert!(adb_address(" 192.168.1.50:5555").is_err());
        assert!(adb_address("192.168.1.50:0").is_err());
        assert!(adb_address("192.168.1.50:65536").is_err());
        assert!(adb_address("192.168.1.50:").is_err());
        assert!(adb_address("not-an-ip").is_err());
        assert!(adb_address("-bad.local:5555").is_err());
        assert!(adb_address("[fe80::1]:5555").is_ok());
        assert!(adb_address("192.168.1.50").is_ok());
        assert!(adb_address("[fe80::1]").is_err());
        assert!(adb_address("[fe80::1]:0").is_err());
        assert!(adb_address("[not-ipv6]:5555").is_err());
    }

    #[test]
    fn pairing_code_requires_six_digits() {
        assert!(pairing_code("123456").is_ok());
        assert!(pairing_code("12345").is_err());
        assert!(pairing_code("1234567").is_err());
        assert!(pairing_code("12345a").is_err());
        assert!(pairing_code(" 123456").is_err());
    }

    #[test]
    fn tray_label_accepts_localized_text() {
        assert_eq!(
            tray_label("  Mostrar OpenScrcpy  ").unwrap(),
            "Mostrar OpenScrcpy"
        );
        assert!(tray_label("إظهار OpenScrcpy").is_ok());
        assert!(tray_label(&"x".repeat(64)).is_ok());
    }

    #[test]
    fn tray_label_rejects_empty_control_and_long_text() {
        assert!(tray_label("").is_err());
        assert!(tray_label("   ").is_err());
        assert!(tray_label("a\nb").is_err());
        assert!(tray_label("a\0b").is_err());
        assert!(tray_label(&"x".repeat(65)).is_err());
    }

    #[test]
    fn scrcpy_path_requires_absolute_paths_without_controls() {
        assert!(scrcpy_path(None).is_ok());
        assert!(scrcpy_path(Some("")).is_ok());
        assert!(scrcpy_path(Some("   ")).is_ok());
        let absolute = std::env::temp_dir().join("scrcpy");
        assert!(scrcpy_path(Some(absolute.to_str().unwrap())).is_ok());
        assert!(scrcpy_path(Some("relative/scrcpy")).is_err());
        let control = absolute.join("bad\npath");
        assert!(scrcpy_path(Some(control.to_str().unwrap())).is_err());
    }

    #[test]
    fn virtual_display_name_accepts_empty_unicode_and_the_limit() {
        assert!(virtual_display_name(None).is_ok());
        assert!(virtual_display_name(Some("")).is_ok());
        assert!(virtual_display_name(Some("   ")).is_ok());
        assert!(virtual_display_name(Some("Área de Trabalho")).is_ok());
        assert!(virtual_display_name(Some(&"x".repeat(64))).is_ok());
    }

    #[test]
    fn virtual_display_name_rejects_control_and_overlong_text() {
        assert!(virtual_display_name(Some("a\nb")).is_err());
        assert!(virtual_display_name(Some("a\0b")).is_err());
        assert!(virtual_display_name(Some(&"x".repeat(65))).is_err());
    }

    #[test]
    fn validates_new_scrcpy_argument_fields() {
        assert!(camera_facing(Some("front")).is_ok());
        assert!(camera_facing(Some("sideways")).is_err());
        assert!(resolution(Some("1920")).is_ok());
        assert!(resolution(Some("--flag")).is_err());
        assert!(camera_aspect_ratio(Some("16:9")).is_ok());
        assert!(camera_aspect_ratio(Some("1.6")).is_ok());
        assert!(camera_aspect_ratio(Some("sensor")).is_ok());
        assert!(camera_aspect_ratio(Some("16:9 --flag")).is_err());
        assert!(render_driver(Some("opengl")).is_ok());
        assert!(render_driver(Some("auto")).is_ok());
        assert!(render_driver(Some("evil")).is_err());
        assert!(render_driver(Some("")).is_ok());
        assert!(background_color(Some("#fff")).is_ok());
        assert!(background_color(Some("#1a1a1a")).is_ok());
        assert!(background_color(Some("red")).is_err());
        assert!(background_color(Some("#12345")).is_err());
        assert!(background_color(Some("")).is_ok());
        assert!(virtual_display(Some(1920), Some(1080), Some(420)).is_ok());
        assert!(virtual_display(Some(0), None, None).is_err());
        assert!(virtual_display(None, None, Some(5000)).is_err());
        assert!(mic_bitrate(Some(128)).is_ok());
        assert!(mic_bitrate(Some(8)).is_err());
        assert!(camera_zoom(Some(1.5)).is_ok());
        assert!(camera_zoom(Some(f32::NAN)).is_err());
        assert!(camera_zoom(Some(0.5)).is_err());
        assert!(list_option("--list-displays").is_ok());
        assert!(list_option("--record=/tmp/x").is_err());
    }

    #[test]
    fn external_url_allows_https_known_hosts_only() {
        assert!(external_url("https://github.com/Genymobile/scrcpy/releases/latest").is_ok());
        assert!(external_url("https://obsproject.com/").is_ok());
        assert!(external_url("https://liberapay.com/mryofc/donate").is_ok());
        assert!(external_url("https://github.com:443/path").is_ok());
        assert!(external_url("http://github.com/").is_err());
        assert!(external_url("https://github.com.evil.example/").is_err());
        assert!(external_url("https://github.com@evil.example/").is_err());
        assert!(external_url("https://github.com:443@evil.example/").is_err());
        assert!(external_url("https://github.com:evil@evil.example/").is_err());
        assert!(external_url("https://github.com:99999/").is_err());
        assert!(external_url("https://github.com:/").is_err());
        assert!(external_url("https://github.com\\@evil.example/").is_err());
        assert!(external_url("https://evil.example/").is_err());
        assert!(external_url("file:///etc/passwd").is_err());
        assert!(external_url("https://github.com/a b").is_err());
        assert!(external_url("https://github.com/a\nb").is_err());
        assert!(external_url("").is_err());
    }
}
