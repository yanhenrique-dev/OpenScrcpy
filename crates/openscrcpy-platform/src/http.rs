//! HTTP client builder shared by the scrcpy downloader and the updater.

use std::time::Duration;

const MAX_REDIRECTS: usize = 10;

fn trusted_github_host(host: &str) -> bool {
    matches!(host, "github.com" | "api.github.com") || host.ends_with(".githubusercontent.com")
}

/// True for an HTTPS GitHub URL without an explicit non-default port.
pub fn is_trusted_github_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.port().is_none()
        && parsed.host_str().is_some_and(trusted_github_host)
}

/// The connect deadline keeps a stalled TCP/TLS handshake from hanging the
/// download or update UI forever; individual requests set their own timeout.
/// Redirects stay on HTTPS and trusted GitHub hosts so a redirect cannot
/// bypass the release URL allowlists.
pub fn http_client(user_agent: &str) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(user_agent)
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                return attempt.error(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "too many redirects",
                ));
            }
            let url = attempt.url();
            let trusted = url.scheme() == "https"
                && url.port().is_none()
                && url.host_str().is_some_and(trusted_github_host);
            if trusted {
                attempt.follow()
            } else {
                attempt.error(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "redirect to an untrusted host",
                ))
            }
        }))
        .build()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_github_urls_are_trusted() {
        assert!(is_trusted_github_url(
            "https://github.com/yanhenrique-dev/OpenScrcpy/releases/latest"
        ));
        assert!(is_trusted_github_url(
            "https://api.github.com/repos/Genymobile/scrcpy/releases/latest"
        ));
        assert!(is_trusted_github_url(
            "https://release-assets.githubusercontent.com/asset"
        ));
        assert!(!is_trusted_github_url("http://github.com/x"));
        assert!(!is_trusted_github_url("https://evil.example/x"));
        assert!(!is_trusted_github_url("https://github.com.evil.example/x"));
        assert!(!is_trusted_github_url("https://github.com:8443/x"));
        assert!(!is_trusted_github_url("not a url"));
    }
}
