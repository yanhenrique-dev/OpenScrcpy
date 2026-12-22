//! ADB-based device test actions and UI accessibility audit.
//!
//! Pure command builders and parsers for the Test Lab panel, adapted from the
//! workflows of Oh My Android to OpenScrcpy's cross-platform Rust core.

use std::fmt::Write as _;

pub const STATE_SEPARATOR: &str = "@@OPENSCRCPY_TOOLS@@";
pub const TEST_PHONE_NUMBER: &str = "5551234567";
pub const SNAPSHOT_NAME: &str = "openscrcpy_clean";
pub const MIN_TOUCH_TARGET_DP: f32 = 48.0;

pub const FONT_SCALES: &[f32] = &[0.85, 1.0, 1.15, 1.3, 1.5, 1.8, 2.0];
pub const DISPLAY_SCALES: &[f32] = &[0.8, 0.9, 1.0, 1.1, 1.2, 1.35, 1.5];

pub const TALKBACK_SERVICE: &str =
    "com.google.android.marvin.talkback/com.google.android.marvin.talkback.TalkBackService";

/// Whether `serial` is an Android emulator managed by the emulator console.
pub fn is_emulator_serial(serial: &str) -> bool {
    serial.starts_with("emulator-")
        && serial
            .strip_prefix("emulator-")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolToggle {
    DarkMode,
    TalkBack,
    BoldText,
    InvertColors,
    AnimationsOff,
    LayoutBounds,
    ShowTaps,
    PointerLocation,
    AirplaneMode,
    Wifi,
    MobileData,
}

impl ToolToggle {
    pub const ALL: [ToolToggle; 11] = [
        ToolToggle::DarkMode,
        ToolToggle::TalkBack,
        ToolToggle::BoldText,
        ToolToggle::InvertColors,
        ToolToggle::AnimationsOff,
        ToolToggle::LayoutBounds,
        ToolToggle::ShowTaps,
        ToolToggle::PointerLocation,
        ToolToggle::AirplaneMode,
        ToolToggle::Wifi,
        ToolToggle::MobileData,
    ];

    pub fn read_command(self) -> &'static str {
        match self {
            ToolToggle::DarkMode => "cmd uimode night",
            ToolToggle::TalkBack => "settings get secure enabled_accessibility_services",
            ToolToggle::BoldText => "settings get secure font_weight_adjustment",
            ToolToggle::InvertColors => {
                "settings get secure accessibility_display_inversion_enabled"
            }
            ToolToggle::AnimationsOff => "settings get global animator_duration_scale",
            ToolToggle::LayoutBounds => "getprop debug.layout",
            ToolToggle::ShowTaps => "settings get system show_touches",
            ToolToggle::PointerLocation => "settings get system pointer_location",
            ToolToggle::AirplaneMode => "cmd connectivity airplane-mode",
            ToolToggle::Wifi => "settings get global wifi_on",
            ToolToggle::MobileData => "settings get global mobile_data",
        }
    }

    pub fn parse(self, output: &str) -> bool {
        let trimmed = output.trim();
        let lower = trimmed.to_ascii_lowercase();
        match self {
            ToolToggle::DarkMode => lower.contains("yes"),
            ToolToggle::TalkBack => lower.contains("talkback"),
            ToolToggle::BoldText => trimmed.parse::<i32>().is_ok_and(|value| value > 0),
            ToolToggle::InvertColors => trimmed == "1",
            ToolToggle::AnimationsOff => trimmed.parse::<f32>().is_ok_and(|value| value == 0.0),
            ToolToggle::LayoutBounds => trimmed.eq_ignore_ascii_case("true"),
            ToolToggle::ShowTaps | ToolToggle::PointerLocation => trimmed == "1",
            ToolToggle::AirplaneMode => lower == "enabled",
            ToolToggle::Wifi => matches!(trimmed, "1" | "2"),
            ToolToggle::MobileData => {
                !trimmed.is_empty()
                    && trimmed != "0"
                    && !lower.contains("error")
                    && !lower.contains("null")
            }
        }
    }

    pub fn set_command(self, enabled: bool) -> String {
        match self {
            ToolToggle::DarkMode => {
                format!("cmd uimode night {}", if enabled { "yes" } else { "no" })
            }
            ToolToggle::TalkBack => talkback_command(enabled),
            ToolToggle::BoldText => {
                format!(
                    "settings put secure font_weight_adjustment {}",
                    if enabled { "300" } else { "0" }
                )
            }
            ToolToggle::InvertColors => {
                format!(
                    "settings put secure accessibility_display_inversion_enabled {}",
                    if enabled { "1" } else { "0" }
                )
            }
            ToolToggle::AnimationsOff => {
                let value = if enabled { "0" } else { "1" };
                format!(
                    "settings put global window_animation_scale {value}; \
                     settings put global transition_animation_scale {value}; \
                     settings put global animator_duration_scale {value}"
                )
            }
            ToolToggle::LayoutBounds => {
                let value = if enabled { "true" } else { "false" };
                format!(
                    "setprop debug.layout {value} && service call activity 1599295570 >/dev/null"
                )
            }
            ToolToggle::ShowTaps => {
                format!(
                    "settings put system show_touches {}",
                    if enabled { "1" } else { "0" }
                )
            }
            ToolToggle::PointerLocation => {
                format!(
                    "settings put system pointer_location {}",
                    if enabled { "1" } else { "0" }
                )
            }
            ToolToggle::AirplaneMode => format!(
                "cmd connectivity airplane-mode {}",
                if enabled { "enable" } else { "disable" }
            ),
            ToolToggle::Wifi => format!("svc wifi {}", if enabled { "enable" } else { "disable" }),
            ToolToggle::MobileData => {
                format!("svc data {}", if enabled { "enable" } else { "disable" })
            }
        }
    }
}

fn talkback_command(enabled: bool) -> String {
    let others = "settings get secure enabled_accessibility_services | tr ':' '\\n' | grep -v -i -e talkback -e '^null$' -e '^$' | tr '\\n' ':' | sed 's/:$//'";
    if enabled {
        format!(
            "s=$({others}); settings put secure enabled_accessibility_services \"${{s:+$s:}}{TALKBACK_SERVICE}\"; settings put secure accessibility_enabled 1"
        )
    } else {
        format!(
            "s=$({others}); if [ -n \"$s\" ]; then settings put secure enabled_accessibility_services \"$s\"; else settings delete secure enabled_accessibility_services >/dev/null; settings put secure accessibility_enabled 0; fi"
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceToolState {
    pub dark_mode: bool,
    pub talkback: bool,
    pub bold_text: bool,
    pub invert_colors: bool,
    pub animations_off: bool,
    pub layout_bounds: bool,
    pub show_taps: bool,
    pub pointer_location: bool,
    pub airplane_mode: bool,
    pub wifi: bool,
    pub mobile_data: bool,
    pub font_scale: f32,
    pub display_scale: f32,
    pub density: u32,
}

impl Default for DeviceToolState {
    fn default() -> Self {
        Self {
            dark_mode: false,
            talkback: false,
            bold_text: false,
            invert_colors: false,
            animations_off: false,
            layout_bounds: false,
            show_taps: false,
            pointer_location: false,
            airplane_mode: false,
            wifi: false,
            mobile_data: false,
            font_scale: 1.0,
            display_scale: 1.0,
            density: 160,
        }
    }
}

impl DeviceToolState {
    pub fn toggle(&self, toggle: ToolToggle) -> bool {
        match toggle {
            ToolToggle::DarkMode => self.dark_mode,
            ToolToggle::TalkBack => self.talkback,
            ToolToggle::BoldText => self.bold_text,
            ToolToggle::InvertColors => self.invert_colors,
            ToolToggle::AnimationsOff => self.animations_off,
            ToolToggle::LayoutBounds => self.layout_bounds,
            ToolToggle::ShowTaps => self.show_taps,
            ToolToggle::PointerLocation => self.pointer_location,
            ToolToggle::AirplaneMode => self.airplane_mode,
            ToolToggle::Wifi => self.wifi,
            ToolToggle::MobileData => self.mobile_data,
        }
    }
}

pub fn read_state_script() -> String {
    let mut commands: Vec<&str> = ToolToggle::ALL
        .iter()
        .map(|toggle| toggle.read_command())
        .collect();
    commands.push("settings get system font_scale");
    commands.push("wm density");
    let mut script = String::new();
    for (index, command) in commands.iter().enumerate() {
        if index > 0 {
            let _ = write!(script, "; echo '{STATE_SEPARATOR}'; ");
        }
        script.push_str(command);
    }
    script
}

pub fn parse_tool_state(output: &str) -> Result<DeviceToolState, String> {
    let sections: Vec<&str> = output.split(STATE_SEPARATOR).collect();
    if sections.len() < 13 {
        return Err(format!(
            "Incomplete device state ({} of 13 sections).",
            sections.len()
        ));
    }
    let parsed = |index: usize, toggle: ToolToggle| toggle.parse(sections[index]);
    let font_scale = sections[11]
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|scale| *scale > 0.0)
        .unwrap_or(1.0);
    let density = parse_wm_density(sections[12]);
    let display_scale = density
        .as_ref()
        .and_then(|density| {
            let physical = density.physical?;
            if physical == 0 {
                None
            } else {
                Some(density.override_density.unwrap_or(physical) as f32 / physical as f32)
            }
        })
        .unwrap_or(1.0);
    Ok(DeviceToolState {
        dark_mode: parsed(0, ToolToggle::DarkMode),
        talkback: parsed(1, ToolToggle::TalkBack),
        bold_text: parsed(2, ToolToggle::BoldText),
        invert_colors: parsed(3, ToolToggle::InvertColors),
        animations_off: parsed(4, ToolToggle::AnimationsOff),
        layout_bounds: parsed(5, ToolToggle::LayoutBounds),
        show_taps: parsed(6, ToolToggle::ShowTaps),
        pointer_location: parsed(7, ToolToggle::PointerLocation),
        airplane_mode: parsed(8, ToolToggle::AirplaneMode),
        wifi: parsed(9, ToolToggle::Wifi),
        mobile_data: parsed(10, ToolToggle::MobileData),
        font_scale,
        display_scale,
        density: density
            .and_then(|density| density.override_density.or(density.physical))
            .unwrap_or(160),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WmDensity {
    pub physical: Option<u32>,
    pub override_density: Option<u32>,
}

pub fn parse_wm_density(output: &str) -> Option<WmDensity> {
    let mut physical = None;
    let mut override_density = None;
    for line in output.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let parsed = value.trim().parse::<u32>().ok();
        match key.trim() {
            "Physical density" => physical = parsed,
            "Override density" => override_density = parsed,
            _ => {}
        }
    }
    if physical.is_none() && override_density.is_none() {
        return None;
    }
    Some(WmDensity {
        physical,
        override_density,
    })
}

pub fn next_scale(current: f32, delta: i32, steps: &[f32]) -> f32 {
    if steps.is_empty() {
        return current;
    }
    let index = steps
        .iter()
        .enumerate()
        .min_by(|(_, left), (_, right)| {
            (*left - current).abs().total_cmp(&(*right - current).abs())
        })
        .map(|(index, _)| index)
        .unwrap_or(0) as i32;
    let target = (index + delta).clamp(0, steps.len().saturating_sub(1) as i32) as usize;
    steps[target]
}

pub fn set_font_scale_command(scale: f32) -> Result<String, String> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err("Font scale must be positive.".to_string());
    }
    Ok(format!("settings put system font_scale {scale:.2}"))
}

pub fn set_display_scale_command(scale: f32, wm_output: &str) -> Result<String, String> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err("Display scale must be positive.".to_string());
    }
    if (scale - 1.0).abs() < 0.001 {
        return Ok("wm density reset".to_string());
    }
    let density = parse_wm_density(wm_output).ok_or("Could not read the display density.")?;
    let physical = density
        .physical
        .filter(|value| *value > 0)
        .ok_or("Could not read the physical display density.")?;
    let target = (physical as f32 * scale).round().max(1.0) as u32;
    Ok(format!("wm density {target}"))
}

pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn type_text_command(text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err("Enter text to type.".to_string());
    }
    if !text.is_ascii() || text.chars().any(char::is_control) {
        return Err("adb can type printable ASCII only, on one line.".to_string());
    }
    if text.contains("%s") {
        return Err("adb input text cannot type the literal sequence %s.".to_string());
    }
    let payload = text.replace(' ', "%s");
    Ok(format!("input text {}", shell_quote(&payload)))
}

pub fn deep_link_command(url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("Enter a URL.".to_string());
    }
    if url.chars().any(|c| c.is_control()) {
        return Err("The URL cannot contain line breaks or control characters.".to_string());
    }
    Ok(format!(
        "am start -W -a android.intent.action.VIEW -d {}",
        shell_quote(url)
    ))
}

/// `am start` prints `Error: ...` lines on failure; matching "Error" anywhere
/// would also match activity names such as `.ErrorReportActivity`.
pub fn check_am_start(output: &str) -> Result<(), String> {
    let errors: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("Error"))
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavKey {
    Back,
    Home,
    Recents,
    HideKeyboard,
}

impl NavKey {
    pub fn command(self) -> &'static str {
        match self {
            NavKey::Back => "input keyevent 4",
            NavKey::Home => "input keyevent 3",
            NavKey::Recents => "input keyevent 187",
            NavKey::HideKeyboard => "input keyevent 111",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkProfile {
    pub id: &'static str,
    pub delay: &'static str,
}

pub const NETWORK_PROFILES: &[NetworkProfile] = &[
    NetworkProfile {
        id: "full",
        delay: "none",
    },
    NetworkProfile {
        id: "lte",
        delay: "30:60",
    },
    NetworkProfile {
        id: "hsdpa",
        delay: "80:150",
    },
    NetworkProfile {
        id: "umts",
        delay: "umts",
    },
    NetworkProfile {
        id: "edge",
        delay: "edge",
    },
    NetworkProfile {
        id: "gprs",
        delay: "gprs",
    },
    NetworkProfile {
        id: "gsm",
        delay: "600:1200",
    },
];

pub fn network_profile(id: &str) -> Option<NetworkProfile> {
    NETWORK_PROFILES
        .iter()
        .copied()
        .find(|profile| profile.id == id)
}

#[derive(Debug, Clone, PartialEq)]
pub enum EmulatorAction {
    Rotate,
    Gps { lat: f64, lon: f64 },
    Battery(u8),
    Charging(bool),
    Fingerprint,
    IncomingCall,
    Sms(String),
    SaveSnapshot(String),
    LoadSnapshot(String),
}

impl EmulatorAction {
    pub fn console_commands(&self) -> Result<Vec<Vec<String>>, String> {
        let args =
            |items: &[&str]| -> Vec<String> { items.iter().map(|s| (*s).to_string()).collect() };
        match self {
            EmulatorAction::Rotate => Ok(vec![args(&["rotate"])]),
            EmulatorAction::Gps { lat, lon } => {
                if !lat.is_finite()
                    || !lon.is_finite()
                    || !(-90.0..=90.0).contains(lat)
                    || !(-180.0..=180.0).contains(lon)
                {
                    return Err("Latitude must be -90..90 and longitude -180..180.".to_string());
                }
                Ok(vec![vec![
                    "geo".to_string(),
                    "fix".to_string(),
                    format!("{lon:.5}"),
                    format!("{lat:.5}"),
                ]])
            }
            EmulatorAction::Battery(level) => {
                if *level > 100 {
                    return Err("Battery level must be 0..100.".to_string());
                }
                Ok(vec![args(&["power", "capacity", &level.to_string()])])
            }
            EmulatorAction::Charging(on) => Ok(vec![
                args(&["power", "ac", if *on { "on" } else { "off" }]),
                args(&[
                    "power",
                    "status",
                    if *on { "charging" } else { "discharging" },
                ]),
            ]),
            EmulatorAction::Fingerprint => Ok(vec![args(&["finger", "touch", "1"])]),
            EmulatorAction::IncomingCall => Ok(vec![args(&["gsm", "call", TEST_PHONE_NUMBER])]),
            EmulatorAction::Sms(text) => {
                let text = text.trim();
                if text.is_empty() {
                    return Err("Enter the SMS message text.".to_string());
                }
                if text.chars().any(|c| c.is_control()) {
                    return Err(
                        "Emulator console text cannot contain control characters.".to_string()
                    );
                }
                Ok(vec![vec![
                    "sms".to_string(),
                    "send".to_string(),
                    TEST_PHONE_NUMBER.to_string(),
                    text.to_string(),
                ]])
            }
            EmulatorAction::SaveSnapshot(name) => Ok(vec![snapshot_args("save", name)?]),
            EmulatorAction::LoadSnapshot(name) => Ok(vec![snapshot_args("load", name)?]),
        }
    }
}

fn snapshot_args(action: &str, name: &str) -> Result<Vec<String>, String> {
    let name = if name.trim().is_empty() {
        SNAPSHOT_NAME
    } else {
        name.trim()
    };
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err("Snapshot names may use letters, digits, _ . - only.".to_string());
    }
    Ok(vec![
        "avd".to_string(),
        "snapshot".to_string(),
        action.to_string(),
        name.to_string(),
    ])
}

pub fn parse_lat_lon(text: &str) -> Result<(f64, f64), String> {
    let numbers: Vec<f64> = text
        .split([',', ' ', '\t', '\n'])
        .filter(|part| !part.trim().is_empty())
        .map(|part| {
            part.trim()
                .parse::<f64>()
                .map_err(|_| "Use: latitude, longitude".to_string())
        })
        .collect::<Result<_, _>>()?;
    if numbers.len() != 2 {
        return Err("Use: latitude, longitude".to_string());
    }
    let (lat, lon) = (numbers[0], numbers[1]);
    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
    {
        return Err("Latitude must be -90..90 and longitude -180..180.".to_string());
    }
    Ok((lat, lon))
}

pub fn extract_png(bytes: &[u8]) -> Option<&[u8]> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes
        .windows(SIGNATURE.len())
        .position(|window| window == SIGNATURE)
        .map(|start| &bytes[start..])
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct UiRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl UiRect {
    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }
    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }
    pub fn mid_x(self) -> f32 {
        (self.left + self.right) / 2.0
    }
    pub fn mid_y(self) -> f32 {
        (self.top + self.bottom) / 2.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiNode {
    pub id: usize,
    pub class: String,
    pub resource_id: String,
    pub text: String,
    pub content_description: String,
    pub bounds: UiRect,
    pub clickable: bool,
    pub long_clickable: bool,
    pub focusable: bool,
    pub enabled: bool,
    pub checkable: bool,
    pub checked: bool,
    pub selected: bool,
    pub scrollable: bool,
    pub password: bool,
    pub naf: bool,
    pub children: Vec<UiNode>,
}

impl UiNode {
    pub fn short_class(&self) -> &str {
        self.class.rsplit('.').next().unwrap_or(&self.class)
    }
    pub fn short_resource_id(&self) -> &str {
        self.resource_id
            .rsplit('/')
            .next()
            .unwrap_or(&self.resource_id)
    }
    pub fn is_actionable(&self) -> bool {
        self.clickable || self.long_clickable || self.focusable || self.checkable
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiHierarchy {
    pub root: UiNode,
    pub density: f32,
}

impl UiHierarchy {
    pub fn dp(&self, pixels: f32) -> f32 {
        pixels * 160.0
            / if self.density > 0.0 {
                self.density
            } else {
                160.0
            }
    }
    pub fn screen_dp(&self) -> (f32, f32) {
        (
            self.dp(self.root.bounds.width()),
            self.dp(self.root.bounds.height()),
        )
    }
}

fn decode_xml_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let entity = &after[1..end];
        let replacement = match entity {
            "amp" => Some("&".to_string()),
            "lt" => Some("<".to_string()),
            "gt" => Some(">".to_string()),
            "quot" => Some("\"".to_string()),
            "apos" => Some("'".to_string()),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
            }
            _ if entity.starts_with('#') => entity[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string()),
            _ => None,
        };
        if let Some(replacement) = replacement {
            out.push_str(&replacement);
        } else {
            out.push_str(&after[..=end]);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn find_tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (index, ch) in text.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '>' => return Some(index),
            _ => {}
        }
    }
    None
}

fn parse_attributes(tag: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut rest = tag
        .trim_start()
        .strip_prefix("node")
        .unwrap_or("")
        .trim_start();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() || rest.starts_with('/') {
            break;
        }
        let Some(eq) = rest.find('=') else {
            break;
        };
        let name = rest[..eq].trim().to_string();
        let after = rest[eq + 1..].trim_start();
        let mut chars = after.chars();
        let Some(quote) = chars.next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let value_part = &after[quote.len_utf8()..];
        let Some(end) = value_part.find(quote) else {
            break;
        };
        attrs.push((name, decode_xml_entities(&value_part[..end])));
        rest = &value_part[end + quote.len_utf8()..];
    }
    attrs
}

fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> &'a str {
    attrs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
        .unwrap_or("")
}

fn parse_bounds(text: &str) -> UiRect {
    let numbers: Vec<f32> = text
        .split(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.'))
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    if numbers.len() >= 4 {
        UiRect {
            left: numbers[0],
            top: numbers[1],
            right: numbers[2],
            bottom: numbers[3],
        }
    } else {
        UiRect::default()
    }
}

fn node_from_attrs(attrs: &[(String, String)], id: usize) -> UiNode {
    let flag = |key: &str| attr(attrs, key) == "true";
    UiNode {
        id,
        class: attr(attrs, "class").to_string(),
        resource_id: attr(attrs, "resource-id").to_string(),
        text: attr(attrs, "text").to_string(),
        content_description: attr(attrs, "content-desc").to_string(),
        bounds: parse_bounds(attr(attrs, "bounds")),
        clickable: flag("clickable"),
        long_clickable: flag("long-clickable"),
        focusable: flag("focusable"),
        enabled: attr(attrs, "enabled") != "false",
        checkable: flag("checkable"),
        checked: flag("checked"),
        selected: flag("selected"),
        scrollable: flag("scrollable"),
        password: flag("password"),
        naf: flag("NAF"),
        children: Vec::new(),
    }
}

fn attach_node(node: UiNode, stack: &mut [UiNode], root: &mut Option<UiNode>) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.is_none() {
        *root = Some(node);
    }
}

/// Maximum XML nesting accepted from `uiautomator dump`; deeper trees are
/// rejected instead of risking recursive traversal stack overflow.
pub const MAX_UI_HIERARCHY_DEPTH: usize = 256;

pub fn parse_ui_hierarchy(xml: &str, density: f32) -> Result<UiHierarchy, String> {
    let mut rest = xml;
    let mut stack = Vec::new();
    let mut root = None;
    let mut next_id = 0usize;
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        if let Some(comment) = after.strip_prefix("!--") {
            let Some(end) = comment.find("-->") else {
                break;
            };
            rest = &comment[end + 3..];
            continue;
        }
        if let Some(cdata) = after.strip_prefix("![CDATA[") {
            let Some(end) = cdata.find("]]>") else { break };
            rest = &cdata[end + 3..];
            continue;
        }
        let Some(end) = find_tag_end(after) else {
            break;
        };
        let tag = &after[..end];
        rest = &after[end + 1..];
        if let Some(close) = tag.strip_prefix('/') {
            if close.trim_start().starts_with("node") {
                let Some(node) = stack.pop() else { continue };
                attach_node(node, &mut stack, &mut root);
            }
            continue;
        }
        let trimmed = tag.trim_start();
        if trimmed == "node"
            || trimmed.starts_with("node ")
            || trimmed.starts_with("node\t")
            || trimmed.starts_with("node\n")
            || trimmed.starts_with("node\r")
        {
            let attrs = parse_attributes(tag);
            let node = node_from_attrs(&attrs, next_id);
            next_id += 1;
            if tag.trim_end().ends_with('/') {
                attach_node(node, &mut stack, &mut root);
            } else {
                if stack.len() >= MAX_UI_HIERARCHY_DEPTH {
                    return Err("View hierarchy is nested too deeply.".to_string());
                }
                stack.push(node);
            }
        }
    }
    let root = root.ok_or_else(|| "Could not read the view hierarchy.".to_string())?;
    Ok(UiHierarchy {
        root,
        density: if density > 0.0 { density } else { 160.0 },
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditItem {
    pub order: usize,
    pub node_id: usize,
    pub role: String,
    pub spoken: String,
    pub issues: Vec<String>,
    pub bounds_dp: [f32; 4],
}

impl AuditItem {
    pub fn has_issues(&self) -> bool {
        !self.issues.is_empty()
    }
}

pub fn accessibility_audit(hierarchy: &UiHierarchy) -> Vec<AuditItem> {
    let mut items = Vec::new();
    let viewport = hierarchy.root.bounds;
    visit_audit(&hierarchy.root, hierarchy, viewport, &mut items);
    items
}

fn visit_audit(
    node: &UiNode,
    hierarchy: &UiHierarchy,
    viewport: UiRect,
    items: &mut Vec<AuditItem>,
) {
    let has_area = node.bounds.width() > 0.0 && node.bounds.height() > 0.0;
    if has_area {
        if node.is_actionable() {
            let merged = merged_text(node);
            items.push(audit_item(
                node,
                merged,
                hierarchy,
                viewport,
                items.len() + 1,
            ));
            return;
        }
        if !node.text.is_empty() || !node.content_description.is_empty() {
            let own = own_text(node);
            items.push(audit_item(node, own, hierarchy, viewport, items.len() + 1));
        }
    }
    let inner = if node.scrollable {
        node.bounds
    } else {
        viewport
    };
    let row_tolerance = 16.0 * hierarchy.density / 160.0;
    let mut children: Vec<&UiNode> = node.children.iter().collect();
    children.sort_by(|a, b| {
        let dy = (a.bounds.mid_y() - b.bounds.mid_y()).abs();
        if dy > row_tolerance {
            a.bounds.mid_y().total_cmp(&b.bounds.mid_y())
        } else {
            a.bounds.left.total_cmp(&b.bounds.left)
        }
    });
    for child in children {
        visit_audit(child, hierarchy, inner, items);
    }
}

fn own_text(node: &UiNode) -> String {
    if node.password {
        return "password field".to_string();
    }
    if node.content_description.is_empty() {
        node.text.clone()
    } else {
        node.content_description.clone()
    }
}

fn merged_text(node: &UiNode) -> String {
    let own = own_text(node);
    if !own.is_empty() {
        return own;
    }
    node.children
        .iter()
        .map(merged_text)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn audit_role(node: &UiNode) -> String {
    let class = node.short_class();
    if class.contains("EditText") || class.contains("AutoComplete") {
        "Edit field".into()
    } else if class.contains("CheckBox") {
        "Checkbox".into()
    } else if class.contains("Switch") || class.contains("ToggleButton") {
        "Switch".into()
    } else if class.contains("RadioButton") {
        "Radio button".into()
    } else if class.contains("Button") {
        "Button".into()
    } else if class.contains("SeekBar") || class.contains("Slider") {
        "Slider".into()
    } else if class.contains("Spinner") {
        "Dropdown".into()
    } else if class.contains("ImageView") {
        "Image".into()
    } else if class.contains("TextView") {
        if node.clickable {
            "Button".into()
        } else {
            "Text".into()
        }
    } else if class.contains("RecyclerView")
        || class.contains("ListView")
        || class.contains("ScrollView")
        || class.contains("ViewPager")
    {
        "List".into()
    } else if class.contains("WebView") {
        "Web view".into()
    } else if class.contains("Tab") {
        "Tab".into()
    } else if node.checkable {
        "Checkbox".into()
    } else if node.clickable {
        "Button".into()
    } else if node.scrollable {
        "List".into()
    } else if node.text.is_empty() && node.content_description.is_empty() {
        String::new()
    } else {
        "Text".into()
    }
}

fn audit_item(
    node: &UiNode,
    merged_text: String,
    hierarchy: &UiHierarchy,
    viewport: UiRect,
    order: usize,
) -> AuditItem {
    let role = audit_role(node);
    let mut parts = Vec::new();
    if !merged_text.is_empty() {
        parts.push(merged_text.clone());
    }
    if node.checkable {
        parts.push(
            if node.checked {
                "checked"
            } else {
                "not checked"
            }
            .into(),
        );
    }
    if node.selected {
        parts.push("selected".into());
    }
    if !node.enabled {
        parts.push("disabled".into());
    }
    if !role.is_empty() && role != "Text" {
        parts.push(role.clone());
    }
    if node.clickable && node.enabled {
        parts.push("double-tap to activate".into());
    }
    let mut issues = Vec::new();
    if node.is_actionable() && merged_text.is_empty() {
        issues.push(format!(
            "No label: TalkBack says only \"{}\".",
            if role.is_empty() { "unlabeled" } else { &role }
        ));
    }
    if node.naf {
        issues.push("NAF: actionable without accessible text.".into());
    }
    if role == "Image"
        && node.content_description.is_empty()
        && node.text.is_empty()
        && !node.is_actionable()
    {
        issues.push("Image without description (fine only if decorative).".into());
    }
    if node.clickable {
        let width_dp = hierarchy.dp(node.bounds.width());
        let height_dp = hierarchy.dp(node.bounds.height());
        let cut_vertically = node.bounds.top < viewport.top || node.bounds.bottom > viewport.bottom;
        let cut_horizontally =
            node.bounds.left < viewport.left || node.bounds.right > viewport.right;
        if (width_dp < MIN_TOUCH_TARGET_DP && !cut_horizontally)
            || (height_dp < MIN_TOUCH_TARGET_DP && !cut_vertically)
        {
            issues.push(format!(
                "Touch target {} x {} dp, minimum 48 x 48.",
                width_dp.round() as i32,
                height_dp.round() as i32
            ));
        }
    }
    AuditItem {
        order,
        node_id: node.id,
        role,
        spoken: parts.join(", "),
        issues,
        bounds_dp: [
            hierarchy.dp(node.bounds.left),
            hierarchy.dp(node.bounds.top),
            hierarchy.dp(node.bounds.width()),
            hierarchy.dp(node.bounds.height()),
        ],
    }
}

pub fn format_accessibility_audit(hierarchy: &UiHierarchy) -> String {
    let items = accessibility_audit(hierarchy);
    let issues: Vec<&AuditItem> = items.iter().filter(|item| item.has_issues()).collect();
    let (width, height) = hierarchy.screen_dp();
    let mut lines = vec![format!(
        "Screen {}x{} dp @ {} dpi: {} TalkBack stops, {} with problems.",
        width.round() as i32,
        height.round() as i32,
        hierarchy.density.round() as i32,
        items.len(),
        issues.len()
    )];
    if issues.is_empty() {
        lines.push("No accessibility issues found.".to_string());
        return lines.join("\n");
    }
    for item in issues {
        lines.push(format!(
            "{}. {} [{}] {}x{} @ {}",
            item.order,
            if item.spoken.is_empty() {
                "(silent)".to_string()
            } else {
                item.spoken.clone()
            },
            item.node_id,
            item.bounds_dp[2].round() as i32,
            item.bounds_dp[3].round() as i32,
            item.role
        ));
        for issue in &item.issues {
            lines.push(format!("   ! {issue}"));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_emulator_serials() {
        assert!(is_emulator_serial("emulator-5554"));
        assert!(!is_emulator_serial("emulator-"));
        assert!(!is_emulator_serial("emulator-abc"));
        assert!(!is_emulator_serial("192.168.1.2:5555"));
    }

    #[test]
    fn quotes_shell_arguments() {
        assert_eq!(shell_quote("hello world"), "'hello world'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn toggle_commands_and_parsers_match_adb_output() {
        assert!(ToolToggle::DarkMode.parse("Night mode: yes\n"));
        assert!(!ToolToggle::DarkMode.parse("Night mode: no\n"));
        assert_eq!(
            ToolToggle::DarkMode.set_command(true),
            "cmd uimode night yes"
        );
        assert!(
            ToolToggle::TalkBack
                .parse("com.foo/.A:com.google.android.marvin.talkback.TalkBackService")
        );
        let on = ToolToggle::TalkBack.set_command(true);
        assert!(on.contains("enabled_accessibility_services"));
        assert!(on.contains("accessibility_enabled 1"));
        let off = ToolToggle::TalkBack.set_command(false);
        assert!(off.contains("settings delete secure enabled_accessibility_services"));
        assert!(ToolToggle::AnimationsOff.parse("0"));
        let anim = ToolToggle::AnimationsOff.set_command(true);
        assert!(anim.contains("window_animation_scale 0"));
        assert!(anim.contains("animator_duration_scale 0"));
        assert!(ToolToggle::LayoutBounds.parse("true"));
        assert!(
            ToolToggle::LayoutBounds
                .set_command(true)
                .contains("service call activity")
        );
        assert!(ToolToggle::Wifi.parse("2"));
        assert!(!ToolToggle::Wifi.parse("0"));
        assert!(ToolToggle::AirplaneMode.parse("enabled"));
        assert!(
            ToolToggle::MobileData
                .set_command(false)
                .contains("svc data disable")
        );
    }

    #[test]
    fn reads_and_parses_batched_device_state() {
        let script = read_state_script();
        assert!(script.contains(STATE_SEPARATOR));
        let mut output = String::new();
        let values = [
            "Night mode: yes",
            "com.example/.Other:com.google.android.marvin.talkback.TalkBackService",
            "300",
            "1",
            "0",
            "true",
            "1",
            "0",
            "enabled",
            "2",
            "1",
            "1.30",
            "Physical density: 420\nOverride density: 504",
        ];
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                output.push_str(STATE_SEPARATOR);
            }
            output.push_str(value);
        }
        let state = parse_tool_state(&output).expect("state");
        assert!(state.dark_mode);
        assert!(state.talkback);
        assert!(state.bold_text);
        assert!(state.invert_colors);
        assert!(state.animations_off);
        assert!(state.layout_bounds);
        assert!(state.show_taps);
        assert!(!state.pointer_location);
        assert!(state.airplane_mode);
        assert!(state.wifi);
        assert!(state.mobile_data);
        assert_eq!(state.font_scale, 1.3);
        assert!((state.display_scale - 1.2).abs() < 0.001);
        assert_eq!(state.density, 504);
        assert!(parse_tool_state("only one section").is_err());
    }

    #[test]
    fn scales_step_and_build_density_commands() {
        assert_eq!(next_scale(1.0, 1, FONT_SCALES), 1.15);
        assert_eq!(next_scale(1.3, -1, FONT_SCALES), 1.15);
        assert_eq!(next_scale(9.0, 1, FONT_SCALES), 2.0);
        assert_eq!(next_scale(0.1, -1, FONT_SCALES), 0.85);
        assert_eq!(
            set_font_scale_command(1.3).unwrap(),
            "settings put system font_scale 1.30"
        );
        let wm = "Physical density: 420\n";
        assert_eq!(
            set_display_scale_command(1.2, wm).unwrap(),
            "wm density 504"
        );
        assert_eq!(
            set_display_scale_command(1.0, wm).unwrap(),
            "wm density reset"
        );
        assert!(set_display_scale_command(1.2, "garbage").is_err());
    }

    #[test]
    fn builds_input_and_link_commands() {
        assert_eq!(
            type_text_command("hello world").unwrap(),
            "input text 'hello%sworld'"
        );
        assert!(type_text_command("olá").is_err());
        assert!(type_text_command("a\nb").is_err());
        let link = deep_link_command("myapp://path?q=1").unwrap();
        assert!(link.contains("android.intent.action.VIEW"));
        assert!(link.contains("'myapp://path?q=1'"));
        assert!(deep_link_command("  ").is_err());
        assert!(check_am_start("Starting: Intent\nError: Activity not started").is_err());
        assert!(check_am_start("Activity: com.example/.ErrorReportActivity\nStatus: ok").is_ok());
        assert_eq!(NavKey::Back.command(), "input keyevent 4");
        assert_eq!(NavKey::HideKeyboard.command(), "input keyevent 111");
    }

    #[test]
    fn validates_emulator_actions() {
        assert_eq!(
            parse_lat_lon("59.3293, 18.0686").unwrap(),
            (59.3293, 18.0686)
        );
        assert!(parse_lat_lon("95, 10").is_err());
        assert!(parse_lat_lon("1").is_err());
        let gps = EmulatorAction::Gps {
            lat: 59.3293,
            lon: 18.0686,
        }
        .console_commands()
        .unwrap();
        assert_eq!(gps[0], vec!["geo", "fix", "18.06860", "59.32930"]);
        let charging = EmulatorAction::Charging(true).console_commands().unwrap();
        assert_eq!(charging.len(), 2);
        assert_eq!(charging[0], vec!["power", "ac", "on"]);
        assert!(EmulatorAction::Battery(101).console_commands().is_err());
        assert!(
            EmulatorAction::Sms("line\nbreak".into())
                .console_commands()
                .is_err()
        );
        let sms = EmulatorAction::Sms("code 123456".into())
            .console_commands()
            .unwrap();
        assert_eq!(
            sms[0],
            vec!["sms", "send", TEST_PHONE_NUMBER, "code 123456"]
        );
        let snapshot = EmulatorAction::SaveSnapshot(String::new())
            .console_commands()
            .unwrap();
        assert_eq!(snapshot[0], vec!["avd", "snapshot", "save", SNAPSHOT_NAME]);
        assert!(
            EmulatorAction::LoadSnapshot("../bad".into())
                .console_commands()
                .is_err()
        );
        assert!(network_profile("edge").is_some());
        assert!(network_profile("unknown").is_none());
    }

    #[test]
    fn extracts_png_after_screencap_warning() {
        let mut bytes = b"WARNING: multiple displays\n".to_vec();
        let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3];
        bytes.extend_from_slice(&png);
        assert_eq!(extract_png(&bytes).unwrap(), png);
        assert!(extract_png(b"no image").is_none());
    }

    #[test]
    fn parses_hierarchy_and_audits_accessibility() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>
<hierarchy rotation="0">
  <node index="0" text="" resource-id="" class="android.widget.FrameLayout" content-desc="" clickable="false" enabled="true" focusable="false" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[0,0][1080,2400]">
    <node index="0" text="Settings" resource-id="com.example:id/title" class="android.widget.TextView" content-desc="" clickable="false" enabled="true" focusable="false" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[40,80][600,180]" />
    <node index="1" text="" resource-id="com.example:id/save" class="android.widget.Button" content-desc="" clickable="true" enabled="true" focusable="true" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[800,300][860,360]" />
    <node index="2" text="Save" resource-id="com.example:id/save_label" class="android.widget.Button" content-desc="Save &amp; close" clickable="true" enabled="true" focusable="true" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[100,300][300,480]" />
    <node index="3" text="" resource-id="com.example:id/avatar" class="android.widget.ImageView" content-desc="" clickable="false" enabled="true" focusable="false" scrollable="false" long-clickable="false" password="false" selected="false" bounds="[40,500][200,660]" />
  </node>
</hierarchy>"#;
        let hierarchy = parse_ui_hierarchy(xml, 420.0).expect("hierarchy");
        // 420 dpi: 1080 px = 411 dp wide, 2400 px = 914 dp tall.
        let (width, height) = hierarchy.screen_dp();
        assert!((width - 411.4).abs() < 0.5);
        assert!((height - 914.3).abs() < 0.5);
        let items = accessibility_audit(&hierarchy);
        assert_eq!(items.len(), 3);
        assert!(items[0].spoken.contains("Settings"));
        assert!(
            items[1].has_issues(),
            "unlabeled 60x60 px (23dp) button must be flagged: {:?}",
            items[1]
        );
        assert!(
            items[1]
                .issues
                .iter()
                .any(|issue| issue.contains("No label"))
        );
        assert!(
            items[1]
                .issues
                .iter()
                .any(|issue| issue.contains("Touch target"))
        );
        assert!(items[2].spoken.contains("Save & close"));
        let report = format_accessibility_audit(&hierarchy);
        assert!(report.contains("TalkBack stops"));
        assert!(report.contains("No label"));
        assert!(parse_ui_hierarchy("<hierarchy/>", 420.0).is_err());
    }
    #[test]
    fn font_scale_and_empty_scale_steps_are_safe() {
        assert!(set_font_scale_command(f32::NAN).is_err());
        assert!(set_font_scale_command(-1.0).is_err());
        assert!(set_font_scale_command(f32::INFINITY).is_err());
        assert_eq!(next_scale(1.0, 1, &[]), 1.0);
        assert!(ToolToggle::AnimationsOff.parse("0.0"));
        assert!(!ToolToggle::AnimationsOff.parse("1.0"));
    }

    #[test]
    fn snapshot_dot_names_and_text_controls_are_rejected() {
        assert!(snapshot_args("save", ".").is_err());
        assert!(snapshot_args("load", "..").is_err());
        assert!(snapshot_args("save", "snapshot_1").is_ok());
        assert!(type_text_command("bad\u{1b}").is_err());
        assert!(type_text_command("100%s").is_err());
        assert_eq!(type_text_command("a b").unwrap(), "input text 'a%sb'");
    }

    #[test]
    fn accessibility_audit_keeps_zero_bounds_children_and_edge_targets() {
        let xml = r#"<?xml version="1.0"?><hierarchy rotation="0">
          <node index="0" text="" content-desc="" clickable="false" bounds="[0,0][1080,1920]">
            <node index="0" text="" content-desc="" clickable="false" bounds="[0,0][0,0]">
              <node index="0" text="Go" content-desc="" clickable="true" bounds="[0,0][20,20]" />
            </node>
          </node>
        </hierarchy>"#;
        let hierarchy = parse_ui_hierarchy(xml, 160.0).expect("hierarchy");
        let items = accessibility_audit(&hierarchy);
        assert!(items.iter().any(|item| item.spoken.contains("Go")));
        assert!(items.iter().any(|item| item.has_issues()));
        let deep = format!(
            "<hierarchy>{}{}",
            "<node bounds=\"[0,0][1,1]\">".repeat(MAX_UI_HIERARCHY_DEPTH + 1),
            "</node>".repeat(MAX_UI_HIERARCHY_DEPTH + 1)
        );
        assert!(parse_ui_hierarchy(&deep, 160.0).is_err());
    }
}
