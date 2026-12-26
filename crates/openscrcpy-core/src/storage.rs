//! Defensive storage helpers and diagnostic redaction.
//!
//! Storage can fail in private mode, when the quota is full, or when the
//! backing file is unreadable; none of those may break the UI. The host
//! supplies the actual key/value backend via [`KeyValueStore`].

use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::sync::Mutex;

use regex::Regex;
use serde_json::{Map, Value};

use crate::models::{WindowPosition, WindowPositions};

pub const CONFIG_KEY: &str = "scrcpy_config";
pub const HISTORY_KEY: &str = "scrcpy_history";
pub const LOCALE_KEY: &str = "scrcpy_locale";
pub const COLOR_MODE_KEY: &str = "scrcpy_color_mode";
pub const BACKGROUND_MODE_KEY: &str = "scrcpy_background_mode";
pub const NOTIFICATIONS_KEY: &str = "scrcpy_notifications";
pub const WINDOW_POSITIONS_KEY: &str = "scrcpy_window_positions";
pub const MIC_DEVICE_KEY: &str = "scrcpy_mic_device";
pub const WINDOW_STATE_KEY: &str = "openscrcpy_window_state";
pub const LEGACY_WINDOW_STATE_KEY: &str = "opensrcpy_window_state";

/// Minimal persistent key/value interface. Hosts provide a webview
/// in-memory test store or a JSON file on disk
/// (GPUI). All methods are best-effort and never panic.
pub trait KeyValueStore: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str);
    fn remove(&self, key: &str);
    fn keys(&self) -> Vec<String>;
}

/// In-memory store used by tests and as a fallback when persistence fails.
#[derive(Debug, Default)]
pub struct MemoryStore {
    entries: Mutex<BTreeMap<String, String>>,
    blocked: Mutex<bool>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Simulates a storage backend that rejects writes (quota exceeded /
    /// private mode).
    pub fn set_blocked(&self, blocked: bool) {
        *self.blocked.lock().unwrap_or_else(|e| e.into_inner()) = blocked;
    }
}

impl KeyValueStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn set(&self, key: &str, value: &str) {
        if *self.blocked.lock().unwrap_or_else(|e| e.into_inner()) {
            return;
        }
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string(), value.to_string());
    }

    fn remove(&self, key: &str) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
    }

    fn keys(&self) -> Vec<String> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }
}

pub fn load_stored_json(store: &dyn KeyValueStore, key: &str) -> Option<Value> {
    let raw = store.get(key)?;
    serde_json::from_str(&raw).ok()
}

pub fn load_stored_string_array(
    store: &dyn KeyValueStore,
    key: &str,
    fallback: &[String],
) -> Vec<String> {
    match load_stored_json(store, key) {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter_map(|entry| entry.as_str().map(str::to_string))
            .collect(),
        _ => fallback.to_vec(),
    }
}

fn is_prototype_key(key: &str) -> bool {
    matches!(key, "__proto__" | "constructor" | "prototype")
}

const MAX_WINDOW_POSITION: f64 = 1_000_000.0;

/// Rebuilds per-device window positions from untrusted storage, dropping
/// malformed entries and prototype-pollution keys.
pub fn sanitize_window_positions(value: &Value) -> WindowPositions {
    let mut out = WindowPositions::new();
    let Some(obj) = value.as_object() else {
        return out;
    };
    for (key, pos) in obj {
        if is_prototype_key(key) {
            continue;
        }
        let Some(pos) = pos.as_object() else {
            continue;
        };
        let x = pos
            .get("x")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && v.abs() <= MAX_WINDOW_POSITION);
        let y = pos
            .get("y")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && v.abs() <= MAX_WINDOW_POSITION);
        if let (Some(x), Some(y)) = (x, y) {
            out.insert(key.clone(), WindowPosition { x, y });
        }
    }
    out
}

fn replace_all(
    pattern: &Regex,
    input: &str,
    replacement: &str,
    filter: impl Fn(&str) -> bool,
) -> String {
    pattern
        .replace_all(input, |caps: &regex::Captures| {
            let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            if filter(matched) {
                replacement.to_string()
            } else {
                matched.to_string()
            }
        })
        .into_owned()
}

/// Redact identifiers that can leak through diagnostic text: IPv4/IPv6
/// addresses, mDNS/ADB serials, Android serials and personal filesystem paths.
pub fn redact_diagnostic_text(text: &str) -> String {
    static IPV4: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}(?::\d{1,5})?\b").expect("ipv4 regex")
    });
    static IPV6: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\[[0-9a-f:]+(?:%[a-z0-9_.-]+)?\](?::\d{1,5})?|(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}|(?:[0-9a-f]{1,4}:){1,7}:(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4})*)?|::(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4})*)?(?:%[a-z0-9_.-]+)?",
        )
        .expect("ipv6 regex")
    });
    static ADB_SERIAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"adb-[A-Za-z0-9._-]+").expect("adb serial regex"));
    static EMULATOR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"emulator-\d+").expect("emulator regex"));
    static QUOTED_PATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(^|[^A-Za-z0-9])("(?:/(?:home|Users|tmp|var|opt|mnt|media|root|etc|usr|private|sdcard|storage)/|[A-Za-z]:[\\/])[^"\r\n]+"|'(?:/(?:home|Users|tmp|var|opt|mnt|media|root|etc|usr|private|sdcard|storage)/|[A-Za-z]:[\\/])[^'\r\n]+')"#,
        )
        .expect("quoted path regex")
    });
    static WINDOWS_PATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(^|[^A-Za-z0-9])((?:[A-Za-z]:[\\/]|\\\\[A-Za-z0-9_.-]+\\)[^\s"'`\r\n,;]+(?:\s+(?:[^\s"'`\r\n,;]*[\\/._-][^\s"'`\r\n,;]*|[A-Z][^\s"'`\r\n,;]*))*)"#,
        )
        .expect("windows path regex")
    });
    static UNIX_PATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(^|[^A-Za-z0-9/])(/(?:home|Users|tmp|var|opt|mnt|media|root|etc|usr|private|sdcard|storage)/[^\s"'`\r\n,;]*(?:\s+(?:[^\s"'`\r\n,;]*[\\/._-][^\s"'`\r\n,;]*|[A-Z][^\s"'`\r\n,;]*))*)"#,
        )
        .expect("unix path regex")
    });
    static SERIAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b[A-Z0-9]{8,}\b").expect("serial regex"));

    let text = replace_all(&IPV4, text, "<redacted-ip>", |_| true);
    let text = replace_all(&IPV6, &text, "<redacted-ip>", |_| true);
    let text = replace_all(&ADB_SERIAL, &text, "<redacted-device>", |_| true);
    let text = replace_all(&EMULATOR, &text, "<redacted-device>", |_| true);
    let redact_path = |caps: &regex::Captures| {
        let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        format!("{prefix}<redacted-path>")
    };
    let text = QUOTED_PATH.replace_all(&text, redact_path).into_owned();
    let text = WINDOWS_PATH.replace_all(&text, redact_path).into_owned();
    let text = UNIX_PATH.replace_all(&text, redact_path).into_owned();
    replace_all(&SERIAL, &text, "<redacted-device>", |matched| {
        matched.chars().any(|c| c.is_ascii_digit())
    })
}

/// Remove device identifiers and personal paths from a diagnostics value.
/// Only `scrcpy_config` needs field-level redaction: the config shape is kept
/// so support can still see settings.
fn redact_stored_value(key: &str, value: &str) -> String {
    if key == MIC_DEVICE_KEY {
        return "<redacted-device>".to_string();
    }
    if key != CONFIG_KEY {
        return value.to_string();
    }
    let Ok(Value::Object(mut config)) = serde_json::from_str::<Value>(value) else {
        return "<redacted-config>".to_string();
    };
    for field in ["device", "scrcpyPath", "recordPath"] {
        if config.contains_key(field) {
            config.insert(field.to_string(), Value::String("<redacted>".into()));
        }
    }
    serde_json::to_string(&Value::Object(config))
        .unwrap_or_else(|_| "<redacted-config>".to_string())
}

/// Snapshot for diagnostics. Device history is never included, and sensitive
/// fields of the config (serial, custom paths) are redacted.
pub fn storage_snapshot(
    store: &dyn KeyValueStore,
    allowlist: Option<&[String]>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    match allowlist {
        Some(keys) => {
            for key in keys {
                if key == HISTORY_KEY || key == WINDOW_POSITIONS_KEY {
                    continue;
                }
                if let Some(value) = store.get(key) {
                    out.insert(key.clone(), redact_stored_value(key, &value));
                }
            }
        }
        None => {
            for key in store.keys() {
                if key.is_empty() || key == HISTORY_KEY || key == WINDOW_POSITIONS_KEY {
                    continue;
                }
                if let Some(value) = store.get(&key) {
                    out.insert(key.clone(), redact_stored_value(&key, &value));
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct MainWindowState {
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub maximized: bool,
}

pub const MIN_WINDOW_WIDTH: f64 = 600.0;
pub const MIN_WINDOW_HEIGHT: f64 = 400.0;
pub const MAX_WINDOW_DIMENSION: f64 = 65_536.0;
pub const MAX_WINDOW_OFFSET: f64 = 1_000_000.0;

impl MainWindowState {
    fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let number = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
        };
        let (width, height, x, y) = (
            number("width")?,
            number("height")?,
            number("x")?,
            number("y")?,
        );
        if !(MIN_WINDOW_WIDTH..=MAX_WINDOW_DIMENSION).contains(&width)
            || !(MIN_WINDOW_HEIGHT..=MAX_WINDOW_DIMENSION).contains(&height)
            || x.abs() > MAX_WINDOW_OFFSET
            || y.abs() > MAX_WINDOW_OFFSET
        {
            return None;
        }
        Some(Self {
            width,
            height,
            x,
            y,
            maximized: object.get("maximized") == Some(&Value::Bool(true)),
        })
    }

    /// True when the saved rectangle intersects any connected monitor.
    pub fn is_on_any_monitor(&self, monitors: &[(f64, f64, f64, f64)]) -> bool {
        if monitors.is_empty() {
            return false;
        }
        let right = self.x + self.width;
        let bottom = self.y + self.height;
        monitors.iter().any(|(mx, my, mw, mh)| {
            let monitor_right = mx + mw;
            let monitor_bottom = my + mh;
            let visible_width = right.min(monitor_right) - self.x.max(*mx);
            let visible_height = bottom.min(monitor_bottom) - self.y.max(*my);
            visible_width >= 64.0 && visible_height >= 64.0
        })
    }
}

/// Loads the persisted main window geometry, migrating the legacy misspelled
/// key once. Malformed or too-small geometry is rejected.
pub fn load_main_window_state(store: &dyn KeyValueStore) -> Option<MainWindowState> {
    let current = load_stored_json(store, WINDOW_STATE_KEY)
        .and_then(|value| MainWindowState::from_value(&value));
    if let Some(state) = current {
        if store.get(LEGACY_WINDOW_STATE_KEY).is_some() {
            store.remove(LEGACY_WINDOW_STATE_KEY);
        }
        return Some(state);
    }
    let legacy = load_stored_json(store, LEGACY_WINDOW_STATE_KEY)
        .and_then(|value| MainWindowState::from_value(&value))?;
    save_main_window_state(store, &legacy);
    let persisted = load_stored_json(store, WINDOW_STATE_KEY)
        .and_then(|value| MainWindowState::from_value(&value));
    if persisted == Some(legacy.clone()) {
        store.remove(LEGACY_WINDOW_STATE_KEY);
    }
    Some(legacy)
}

pub fn save_main_window_state(store: &dyn KeyValueStore, state: &MainWindowState) {
    let value = serde_json::json!({
        "width": state.width,
        "height": state.height,
        "x": state.x,
        "y": state.y,
        "maximized": state.maximized,
    });
    store.set(WINDOW_STATE_KEY, &value.to_string());
}

/// Helper used by the legacy webview bridge: parses a raw JSON map from
/// storage without touching the backend.
pub fn map_to_pretty_json(map: &Map<String, Value>) -> String {
    serde_json::to_string(map).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn memory_store_round_trips_and_respects_blocking() {
        let store = MemoryStore::new();
        store.set("key", "value");
        assert_eq!(store.get("key").as_deref(), Some("value"));
        store.remove("key");
        assert_eq!(store.get("key"), None);

        store.set_blocked(true);
        store.set("key", "blocked");
        assert_eq!(store.get("key"), None);
    }

    #[test]
    fn falls_back_when_json_is_corrupt() {
        let store = MemoryStore::new();
        store.set("broken", "{not-json");
        assert_eq!(load_stored_json(&store, "broken"), None);
    }

    #[test]
    fn string_arrays_reject_non_string_entries_and_non_arrays() {
        let store = MemoryStore::new();
        store.set("mixed", r#"["a", 1, "b", null]"#);
        assert_eq!(
            load_stored_string_array(&store, "mixed", &[]),
            vec!["a".to_string(), "b".to_string()]
        );
        store.set("obj", r#"{"not":"an array"}"#);
        assert_eq!(
            load_stored_string_array(&store, "obj", &["fallback".to_string()]),
            vec!["fallback".to_string()]
        );
    }

    #[test]
    fn snapshot_redacts_config_and_skips_history() {
        let store = MemoryStore::new();
        store.set(HISTORY_KEY, r#"["192.168.0.5:5555"]"#);
        store.set(WINDOW_POSITIONS_KEY, r#"{"serial-abc":{"x":1,"y":2}}"#);
        store.set(
            CONFIG_KEY,
            &json!({
                "device": "emulator-5554",
                "scrcpyPath": "/home/alice/scrcpy",
                "recordPath": "/home/alice/Videos",
                "bitrate": 8
            })
            .to_string(),
        );
        store.set("other", "secret");

        let allow = storage_snapshot(&store, Some(&[CONFIG_KEY.to_string()]));
        assert_eq!(allow.len(), 1);
        let exported: Value = serde_json::from_str(&allow[CONFIG_KEY]).unwrap();
        assert_eq!(exported["device"], "<redacted>");
        assert_eq!(exported["scrcpyPath"], "<redacted>");
        assert_eq!(exported["recordPath"], "<redacted>");
        assert_eq!(exported["bitrate"], 8);

        let full = storage_snapshot(&store, None);
        assert!(!full.contains_key(HISTORY_KEY));
        assert!(!full.contains_key(WINDOW_POSITIONS_KEY));
        assert!(full.contains_key("other"));
        let config: Value = serde_json::from_str(&full[CONFIG_KEY]).unwrap();
        assert_eq!(config["device"], "<redacted>");
    }

    #[test]
    fn redact_diagnostic_text_hides_bare_ipv6_and_serials() {
        let redacted = redact_diagnostic_text(
            "link fe80::1 and 2001:db8::42 and 2001:db8:1:2:3:4:5:6 serial ABCDEFGH12",
        );
        assert!(!redacted.contains("fe80::1"));
        assert!(!redacted.contains("2001:db8::42"));
        assert!(!redacted.contains("2001:db8:1:2:3:4:5:6"));
        assert!(!redacted.contains("ABCDEFGH12"));
    }

    #[test]
    fn sanitize_window_positions_drops_malformed_and_prototype_keys() {
        let value = json!({
            "good": { "x": 10, "y": 20 },
            "bad": { "x": "ten", "y": 20 },
            "nil": null,
            "__proto__": { "x": 1, "y": 2 }
        });
        let positions = sanitize_window_positions(&value);
        assert_eq!(positions.len(), 1);
        assert_eq!(positions["good"], WindowPosition { x: 10.0, y: 20.0 });
        assert!(sanitize_window_positions(&json!(null)).is_empty());
        assert!(sanitize_window_positions(&json!([])).is_empty());
    }

    #[test]
    fn redacts_addresses_serials_and_personal_paths() {
        let text = "connect 192.168.0.5:5555 via adb-R5CT1234ABCD, emulator-5554, [2001:db8::1]:5555, serial R5CT1234ABCD at /home/alice/Videos and C:\\Users\\alice\\secret.txt";
        let redacted = redact_diagnostic_text(text);
        assert!(!redacted.contains("192.168.0.5"));
        assert!(!redacted.contains("adb-R5CT1234ABCD"));
        assert!(!redacted.contains("emulator-5554"));
        assert!(!redacted.contains("2001:db8::1"));
        assert!(!redacted.contains("R5CT1234ABCD"));
        assert!(!redacted.contains("/home/alice/Videos"));
        assert!(!redacted.contains("C:\\Users\\alice\\secret.txt"));
        assert!(redacted.contains("<redacted-ip>"));
        assert!(redacted.contains("<redacted-device>"));
        assert!(redacted.contains("<redacted-path>"));
    }

    #[test]
    fn redaction_preserves_urls_and_text_after_paths() {
        let url = redact_diagnostic_text("Visit https://github.com/Genymobile/scrcpy for help");
        assert_eq!(url, "Visit https://github.com/Genymobile/scrcpy for help");
        let after_unix = redact_diagnostic_text("opened /home/alice/file.mp4 successfully");
        assert_eq!(after_unix, "opened <redacted-path> successfully");
        let after_win = redact_diagnostic_text("opened C:\\Users\\alice\\file.txt successfully");
        assert_eq!(after_win, "opened <redacted-path> successfully");
        let spaced = redact_diagnostic_text(
            "path /home/alice/My Documents/secret.txt and C:\\Users\\Alice Smith\\a.txt end",
        );
        assert!(!spaced.contains("alice"));
        assert!(!spaced.contains("Alice"));
        assert!(!spaced.contains("secret"));
        assert!(
            spaced.ends_with("and <redacted-path> end")
                || spaced.contains("and <redacted-path> end")
        );

        let multiword = redact_diagnostic_text(
            "file /home/alice/report HIV-positive.txt and C:\\Users\\Alice\\report HIV-positive.txt",
        );
        assert!(!multiword.contains("HIV-positive"), "{multiword}");
        assert!(!multiword.contains("alice"), "{multiword}");
        let quoted = redact_diagnostic_text(
            "report \"/home/alice/My Secret Report.txt\" and 'C:\\Users\\Alice Smith\\a.txt'",
        );
        assert_eq!(quoted, "report <redacted-path> and <redacted-path>");
    }

    #[test]
    fn redaction_keeps_ordinary_words_intact() {
        assert_eq!(
            redact_diagnostic_text("Starting scrcpy session"),
            "Starting scrcpy session"
        );
        assert_eq!(
            redact_diagnostic_text("Hardware ID ABCDEFGH"),
            "Hardware ID ABCDEFGH"
        );
    }

    #[test]
    fn window_state_validates_bounds_and_migrates_legacy_key() {
        let store = MemoryStore::new();
        store.set(
            LEGACY_WINDOW_STATE_KEY,
            &json!({ "width": 1300, "height": 900, "x": 40, "y": 60, "maximized": false })
                .to_string(),
        );
        let state = load_main_window_state(&store).expect("state");
        assert_eq!(state.width, 1300.0);
        assert!(store.get(WINDOW_STATE_KEY).is_some());
        assert!(store.get(LEGACY_WINDOW_STATE_KEY).is_none());

        let store = MemoryStore::new();
        store.set(
            WINDOW_STATE_KEY,
            &json!({ "width": 10, "height": 10, "x": 0, "y": 0, "maximized": false }).to_string(),
        );
        assert!(load_main_window_state(&store).is_none());
    }

    #[test]
    fn window_state_on_any_monitor() {
        let state = MainWindowState {
            width: 1200.0,
            height: 890.0,
            x: 40.0,
            y: 60.0,
            maximized: false,
        };
        let monitor = (0.0, 0.0, 1920.0, 1080.0);
        assert!(state.is_on_any_monitor(&[monitor]));
        assert!(!state.is_on_any_monitor(&[]));
        let off = MainWindowState { x: 3000.0, ..state };
        assert!(!off.is_on_any_monitor(&[monitor]));
    }
    #[test]
    fn window_geometry_rejects_huge_untrusted_values() {
        let positions = sanitize_window_positions(&json!({
            "huge": { "x": 1e308, "y": 0.0 },
            "ok": { "x": 10.0, "y": -20.0 }
        }));
        assert!(!positions.contains_key("huge"));
        assert!(positions.contains_key("ok"));

        let store = MemoryStore::new();
        store.set(
            WINDOW_STATE_KEY,
            &json!({ "width": 1e308, "height": 900, "x": 0, "y": 0, "maximized": false })
                .to_string(),
        );
        assert!(load_main_window_state(&store).is_none());
    }
    #[test]
    fn malformed_config_snapshot_never_returns_raw_value() {
        let store = MemoryStore::new();
        store.set(
            CONFIG_KEY,
            r#"{"device":"R5CT1234ABCD","scrcpyPath":"/home/alice/secret"#,
        );
        let snapshot = storage_snapshot(&store, Some(&[CONFIG_KEY.to_string()]));
        let value = snapshot.get(CONFIG_KEY).unwrap();
        assert_eq!(value, "<redacted-config>");
        assert!(!value.contains("R5CT1234ABCD"));
        assert!(!value.contains("alice"));

        store.set(CONFIG_KEY, r#"["R5CT1234ABCD", "/home/alice"]"#);
        let snapshot = storage_snapshot(&store, Some(&[CONFIG_KEY.to_string()]));
        assert_eq!(snapshot.get(CONFIG_KEY).unwrap(), "<redacted-config>");
    }

    #[test]
    fn redacts_spaces_unc_drive_and_short_ipv6_forms() {
        let text = "path /home/alice/My Documents/secret.txt and C:\\Users\\Alice Smith\\a.txt and \\\\server\\share\\x and C:/work/secret and ::1 and fe80:: and [fe80::1%eth0]:5555";
        let redacted = redact_diagnostic_text(text);
        assert!(!redacted.contains("alice"));
        assert!(!redacted.contains("Alice"));
        assert!(!redacted.contains("secret"));
        assert!(!redacted.contains("server"));
        assert!(!redacted.contains("C:/work"));
        assert!(!redacted.contains("::1"));
        assert!(!redacted.contains("fe80"));
    }

    #[test]
    fn window_state_migration_falls_back_and_preserves_unconfirmed_legacy() {
        let store = MemoryStore::new();
        store.set(
            WINDOW_STATE_KEY,
            &json!({ "width": 10, "height": 10, "x": 0, "y": 0, "maximized": false }).to_string(),
        );
        store.set(
            LEGACY_WINDOW_STATE_KEY,
            &json!({ "width": 1300, "height": 900, "x": 40, "y": 60, "maximized": false })
                .to_string(),
        );
        let state = load_main_window_state(&store).expect("legacy recovered");
        assert_eq!(state.width, 1300.0);
        assert!(load_main_window_state(&store).is_some());

        let blocked = MemoryStore::new();
        blocked.set(
            LEGACY_WINDOW_STATE_KEY,
            &json!({ "width": 1300, "height": 900, "x": 40, "y": 60, "maximized": false })
                .to_string(),
        );
        blocked.set_blocked(true);
        let loaded = load_main_window_state(&blocked).expect("legacy fallback");
        assert_eq!(loaded.width, 1300.0);
        assert!(blocked.get(LEGACY_WINDOW_STATE_KEY).is_some());
    }
}
