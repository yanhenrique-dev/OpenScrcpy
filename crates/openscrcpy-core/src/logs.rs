//! Shared log ring used by the terminal panel.

use chrono::Local;
use serde::{Deserialize, Serialize};

pub const LOG_CAP: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    System,
    Warn,
    Err,
    Ok,
}

impl LogLevel {
    /// Infers the level from the `[TAG]` prefix used across the app.
    pub fn from_text(text: &str) -> Option<Self> {
        let trimmed = text.trim_start();
        if trimmed.starts_with("[ERROR]") || trimmed.starts_with("[ADB ERROR]") {
            Some(Self::Err)
        } else if trimmed.starts_with("[WARN]") {
            Some(Self::Warn)
        } else if trimmed.starts_with("[OK]") || trimmed.starts_with("[MIC]") {
            Some(Self::Ok)
        } else if trimmed.starts_with("[SYSTEM]") || trimmed.starts_with("[AUDIO]") {
            Some(Self::System)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: u64,
    pub time: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<LogLevel>,
}

/// Filters harmless environment noise emitted by scrcpy/SDL/adb so the
/// console keeps actionable lines. Returns `None` for known no-op warnings.
pub fn filter_scrcpy_output_line(line: &str) -> Option<String> {
    let trimmed = line.trim_end_matches('\r');
    let trimmed_ws = trimmed.trim();
    if trimmed_ws.is_empty() {
        return None;
    }
    let lower = trimmed_ws.to_ascii_lowercase();
    if lower.starts_with("xkbcommon: error:")
        && (lower.contains("/compose:") || lower.contains("unrecognized keysym"))
    {
        return None;
    }
    if trimmed_ws.starts_with("WARN: Could not set app name") {
        return None;
    }
    if lower.contains("scrcpy-server:") && lower.contains("file pushed") {
        return None;
    }
    Some(trimmed.to_string())
}

fn timestamp() -> String {
    Local::now().format("%H:%M:%S").to_string()
}

/// Ring buffer shared by the console panel and the rest of the app.
#[derive(Debug)]
pub struct LogStore {
    logs: Vec<LogEntry>,
    next_id: u64,
}

impl Default for LogStore {
    fn default() -> Self {
        Self::new()
    }
}

impl LogStore {
    pub fn new() -> Self {
        Self {
            logs: Vec::new(),
            next_id: 1,
        }
    }

    pub fn logs(&self) -> &[LogEntry] {
        &self.logs
    }

    pub fn add(&mut self, text: impl Into<String>, level: Option<LogLevel>) {
        let entry = LogEntry {
            id: self.next_id,
            time: timestamp(),
            text: text.into(),
            level,
        };
        self.next_id += 1;
        self.logs.push(entry);
        if self.logs.len() > LOG_CAP {
            let excess = self.logs.len() - LOG_CAP;
            self.logs.drain(..excess);
        }
    }

    pub fn add_auto(&mut self, text: impl Into<String>) {
        let text = text.into();
        let level = LogLevel::from_text(&text);
        self.add(text, level);
    }

    pub fn clear(&mut self) {
        self.logs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_the_newest_entries_and_increments_ids() {
        let mut store = LogStore::new();
        for i in 0..(LOG_CAP + 5) {
            store.add(format!("line {i}"), Some(LogLevel::System));
        }
        assert_eq!(store.logs().len(), LOG_CAP);
        assert_eq!(store.logs()[0].text, "line 5");
        assert_eq!(
            store.logs().last().unwrap().text,
            format!("line {}", LOG_CAP + 4)
        );
        assert_eq!(store.logs().last().unwrap().id, (LOG_CAP + 5) as u64);
        assert_eq!(store.logs()[0].time.len(), 8);
    }

    #[test]
    fn clear_resets_entries_but_not_ids() {
        let mut store = LogStore::new();
        store.add("one", Some(LogLevel::Ok));
        store.clear();
        assert!(store.logs().is_empty());
        store.add("two", None);
        assert_eq!(store.logs()[0].id, 2);
        assert_eq!(store.logs()[0].level, None);
    }

    #[test]
    fn scrcpy_filter_drops_known_environment_noise_only() {
        assert_eq!(
            filter_scrcpy_output_line(
                "xkbcommon: ERROR: /usr/share/X11/locale/en_US.UTF-8/Compose:1661:1: unrecognized keysym \"dead_hamza\" on left-hand side"
            ),
            None
        );
        assert_eq!(
            filter_scrcpy_output_line("WARN: Could not set app name"),
            None
        );
        assert_eq!(
            filter_scrcpy_output_line(
                "/home/user/.local/share/openscrcpy/scrcpy-bin/scrcpy-server: 1 file pushed, 0 skipped. 450.5 MB/s"
            ),
            None
        );
        assert_eq!(
            filter_scrcpy_output_line("[server] INFO: Device: [samsung] SM-A055M (Android 15)"),
            Some("[server] INFO: Device: [samsung] SM-A055M (Android 15)".to_string())
        );
        assert_eq!(
            filter_scrcpy_output_line("xkbcommon: ERROR: failed to compile keymap"),
            Some("xkbcommon: ERROR: failed to compile keymap".to_string())
        );
    }

    #[test]
    fn levels_are_inferred_from_prefixes() {
        assert_eq!(LogLevel::from_text("[ERROR] boom"), Some(LogLevel::Err));
        assert_eq!(LogLevel::from_text("[ADB ERROR] boom"), Some(LogLevel::Err));
        assert_eq!(LogLevel::from_text("[WARN] hmm"), Some(LogLevel::Warn));
        assert_eq!(LogLevel::from_text("[OK] yes"), Some(LogLevel::Ok));
        assert_eq!(LogLevel::from_text("[SYSTEM] init"), Some(LogLevel::System));
        assert_eq!(LogLevel::from_text("plain output"), None);
    }
}
