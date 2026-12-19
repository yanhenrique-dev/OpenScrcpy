//! HTTP client builder shared by the scrcpy downloader and the updater.

use std::time::Duration;

/// The connect deadline keeps a stalled TCP/TLS handshake from hanging the
/// download or update UI forever; individual requests set their own timeout.
pub fn http_client(user_agent: &str) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(user_agent)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}
