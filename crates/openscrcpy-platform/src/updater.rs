//! Application update checks against the OpenScrcpy GitHub releases.
//!
//! The Tauri build used `tauri-plugin-updater` with a signed manifest. The
//! GPUI shell reuses the same release feed for checks and notes; installing a
//! downloaded AppImage remains an explicit user action until the release
//! pipeline publishes a GPUI-specific signed artifact.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::binaries::compare_versions;
use crate::http::http_client;

pub const RELEASES_LATEST_URL: &str =
    "https://github.com/yanhenrique-dev/OpenScrcpy/releases/latest";
const RELEASES_API_URL: &str =
    "https://api.github.com/repos/yanhenrique-dev/OpenScrcpy/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUpdate {
    pub latest: String,
    pub notes: String,
    pub url: String,
}

/// Returns `Some(update)` when the latest published release is newer than
/// `current_version`, or `None` when the app is up to date.
pub async fn check_app_update(current_version: &str) -> Result<Option<AppUpdate>, String> {
    let client = http_client("OpenScrcpy-Updater")?;
    let response = client
        .get(RELEASES_API_URL)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Release API returned HTTP {}", response.status()));
    }
    let json: serde_json::Value = response.json().await.map_err(|error| error.to_string())?;
    let tag = json["tag_name"]
        .as_str()
        .ok_or_else(|| "Release feed did not include a tag".to_string())?;
    let latest = tag.trim_start_matches('v').to_string();
    if !compare_versions(current_version, &latest) {
        return Ok(None);
    }
    let notes = json["body"].as_str().unwrap_or("").to_string();
    let url = json["html_url"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| RELEASES_LATEST_URL.to_string());
    Ok(Some(AppUpdate { latest, notes, url }))
}

/// Cleans release notes for display in the update modal (strips Markdown
/// markers the same way the Svelte engine store did).
pub fn clean_release_notes(notes: &str) -> String {
    let stripped: Vec<String> = notes
        .lines()
        .map(|line| {
            let line = line.trim_start_matches(['#', '>']).trim();
            line.replace(['*', '`'], "")
        })
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .filter(|line| {
            let lower = line.to_lowercase();
            lower != "what's changed" && lower != "whats changed" && lower != "full changelog:"
        })
        .collect();
    let joined = stripped.join("\n");
    let trimmed = joined.trim();
    if trimmed.eq_ignore_ascii_case("see the assets below for the release.") {
        String::new()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_release_notes() {
        let notes = "# What's changed\n- **Fix** `audio`\n> note\n\nFull changelog:";
        assert_eq!(clean_release_notes(notes), "- Fix audio\nnote");
        assert_eq!(
            clean_release_notes("See the assets below for the release."),
            ""
        );
    }
}
