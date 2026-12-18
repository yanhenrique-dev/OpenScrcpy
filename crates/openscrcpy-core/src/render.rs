//! Host OS detection and scrcpy render-driver discovery.

use crate::models::{RenderDriverOption, RenderDriverSupport};

pub fn detect_host_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "unknown"
    }
}

pub fn render_driver_label(driver: &str) -> &'static str {
    match driver {
        "direct3d" => "D3D11 (Direct3D)",
        "opengl" => "OpenGL",
        "opengles2" => "OpenGL ES 2",
        "opengles" => "OpenGL ES",
        "metal" => "Metal",
        "software" => "Software",
        "vulkan" => "Vulkan",
        _ => "Custom",
    }
}

pub fn is_driver_allowed_on_os(driver: &str, host_os: &str) -> bool {
    match host_os {
        "windows" => driver != "metal",
        "macos" => driver != "direct3d",
        "linux" => driver != "direct3d" && driver != "metal",
        _ => true,
    }
}

pub fn detect_render_drivers_from_help(help_output: &str) -> Vec<String> {
    let known = [
        "direct3d",
        "opengl",
        "opengles2",
        "opengles",
        "metal",
        "software",
        "vulkan",
    ];

    let lower = help_output.to_lowercase();
    let render_context = if let Some(start) = lower.find("--render-driver") {
        // Only inspect the `--render-driver` option description: stop at the
        // next option header (indented `--flag`) or after a bounded window.
        let tail = &lower[start..];
        let mut end = tail.len().min(1600);
        for line_end in tail.match_indices('\n').map(|(idx, _)| idx) {
            if line_end > 0 && line_end < end {
                let next_line = &tail[line_end + 1..];
                if next_line.trim_start().starts_with("--") {
                    end = line_end;
                    break;
                }
            }
        }
        while end > 0 && !tail.is_char_boundary(end) {
            end -= 1;
        }
        tail[..end].to_string()
    } else {
        String::new()
    };

    known
        .iter()
        .filter(|driver| {
            let quoted = render_context.contains(&format!("\"{}\"", driver))
                || render_context.contains(&format!("'{}'", driver));
            let token = render_context
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|part| part == **driver);
            quoted || token
        })
        .map(|driver| (*driver).to_string())
        .collect()
}

/// Builds the render-driver support payload from `scrcpy --help` output.
/// `success` is the exit status of the help command; `combined` is
/// stdout+stderr.
pub fn render_driver_support(combined: &str, success: bool) -> RenderDriverSupport {
    let host_os = detect_host_os();
    let lower = combined.to_lowercase();
    if !success || !lower.contains("--render-driver") {
        return RenderDriverSupport {
            host_os: host_os.to_string(),
            supports_render_driver: false,
            supported_drivers: Vec::new(),
        };
    }
    let detected = detect_render_drivers_from_help(combined);
    let supported = detected
        .iter()
        .filter(|driver| is_driver_allowed_on_os(driver, host_os))
        .map(|driver| RenderDriverOption {
            id: driver.clone(),
            label: render_driver_label(driver).to_string(),
        })
        .collect();
    RenderDriverSupport {
        host_os: host_os.to_string(),
        supports_render_driver: true,
        supported_drivers: supported,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_drivers_handle_multibyte_help_and_whole_tokens() {
        let help = format!("--render-driver \"opengl\" {}é", "a".repeat(1574));
        let drivers = detect_render_drivers_from_help(&help);
        assert!(drivers.contains(&"opengl".to_string()));

        let only_gles = detect_render_drivers_from_help("--render-driver=\"opengles2\"");
        assert_eq!(only_gles, vec!["opengles2".to_string()]);
    }

    #[test]
    fn host_os_filters_incompatible_drivers() {
        assert!(!is_driver_allowed_on_os("metal", "linux"));
        assert!(!is_driver_allowed_on_os("direct3d", "linux"));
        assert!(is_driver_allowed_on_os("vulkan", "linux"));
        assert!(!is_driver_allowed_on_os("direct3d", "macos"));
        assert!(!is_driver_allowed_on_os("metal", "windows"));
        assert_eq!(render_driver_label("opengles2"), "OpenGL ES 2");
        assert_eq!(render_driver_label("custom-thing"), "Custom");
    }

    #[test]
    fn support_payload_without_render_driver_flag() {
        let support = render_driver_support("no render flags here", true);
        assert!(!support.supports_render_driver);
        assert!(support.supported_drivers.is_empty());
    }
}
