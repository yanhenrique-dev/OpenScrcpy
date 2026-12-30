//! Text, argument and filename helpers used by the adb/scrcpy bridge.

use std::path::Path;

pub const MAX_TERMINAL_OUTPUT_BYTES: usize = 256 * 1024;

/// Splits a shell-like argument string. Single quotes are literal (POSIX),
/// double quotes only treat `\"` as an escape, and unquoted backslashes only
/// escape whitespace/quotes so Windows and UNC paths survive.
pub fn split_args(s: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut token_started = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();

    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some('"') if c == '\\' && chars.clone().next() == Some('"') => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            Some(_) => current.push(c),
            None if c == '"' || c == '\'' => {
                token_started = true;
                quote = Some(c);
            }
            None if c == '\\'
                && matches!(
                    chars.clone().next(),
                    Some(n) if n.is_whitespace() || n == '"' || n == '\''
                ) =>
            {
                token_started = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            None if c.is_whitespace() => {
                if token_started {
                    args.push(std::mem::take(&mut current));
                    token_started = false;
                }
            }
            None => {
                token_started = true;
                current.push(c);
            }
        }
    }
    if let Some(q) = quote {
        return Err(format!("Unclosed {} quote", q));
    }
    if token_started {
        args.push(current);
    }
    Ok(args)
}

pub fn cap_terminal_output(mut text: String) -> String {
    if text.len() <= MAX_TERMINAL_OUTPUT_BYTES {
        return text;
    }
    let mut end = MAX_TERMINAL_OUTPUT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push_str("\n[output truncated]");
    text
}

pub fn terminal_output(bytes: &[u8], truncated: bool) -> String {
    let mut text = cap_terminal_output(String::from_utf8_lossy(bytes).to_string());
    if truncated && !text.ends_with("[output truncated]") {
        text.push_str("\n[output truncated]");
    }
    text
}

/// Allowlist for release asset file names (used by `download_scrcpy`).
pub fn is_expected_asset_name(name: &str, extension: &str) -> bool {
    name.starts_with("scrcpy-")
        && name.ends_with(extension)
        && name.len() < 200
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

/// Keep only the final path component of a frontend-provided file name.
pub fn safe_file_name(name: &str) -> Option<String> {
    Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
}

/// Sanitize an arbitrary identifier for use inside a file name.
pub fn sanitize_filename_component(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        "device".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Parses `KEY=value` shell output (as printed by `xdotool ... --shell`) and
/// returns the integer value for `key`.
pub fn parse_shell_var_int(text: &str, key: &str) -> Option<i32> {
    let prefix = format!("{}=", key);
    text.lines()
        .find(|l| l.starts_with(&prefix))
        .and_then(|l| l[prefix.len()..].trim().parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_args_preserves_empty_quoted_arguments() {
        assert_eq!(
            split_args("push \"\" /sdcard/Download/").unwrap(),
            vec!["push", "", "/sdcard/Download/"]
        );
        assert_eq!(split_args("adb shell input text ''").unwrap().len(), 5);
    }

    #[test]
    fn split_args_supports_quotes_and_escapes() {
        assert_eq!(
            split_args("push 'Minha Foto.jpg' /sdcard/").unwrap(),
            vec!["push", "Minha Foto.jpg", "/sdcard/"]
        );
        assert_eq!(
            split_args(r"push Minha\ Foto.jpg /sdcard/").unwrap(),
            vec!["push", "Minha Foto.jpg", "/sdcard/"]
        );
        assert_eq!(
            split_args(r#"push "C:\Users\me\foto.jpg" /sdcard/"#).unwrap(),
            vec!["push", r"C:\Users\me\foto.jpg", "/sdcard/"]
        );
        assert_eq!(
            split_args(r"push \\server\share\foto.jpg /sdcard/").unwrap(),
            vec!["push", r"\\server\share\foto.jpg", "/sdcard/"]
        );
        assert!(split_args("push 'Minha Foto.jpg").is_err());
    }

    #[test]
    fn split_args_handles_escaped_quotes_inside_double_quotes() {
        assert_eq!(
            split_args(r#"push "C:\dir\a \"quoted\" file.jpg" /sdcard/"#).unwrap(),
            vec!["push", r#"C:\dir\a "quoted" file.jpg"#, "/sdcard/"]
        );
    }

    #[test]
    fn split_args_escapes_unquoted_whitespace_and_quotes() {
        assert_eq!(
            split_args(r"push C:\Program\ Files\app").unwrap(),
            vec!["push", r"C:\Program Files\app"]
        );
        assert_eq!(
            split_args(r#"say \"hi\" and \'bye\'"#).unwrap(),
            vec!["say", r#""hi""#, "and", "'bye'"]
        );
    }

    #[test]
    fn split_args_preserves_trailing_backslash() {
        assert_eq!(
            split_args(r"push C:\dir\").unwrap(),
            vec!["push", r"C:\dir\"]
        );
        assert_eq!(
            split_args(r"push \\server\share\").unwrap(),
            vec!["push", r"\\server\share\"]
        );
    }

    #[test]
    fn split_args_preserves_windows_and_unc_paths() {
        assert_eq!(
            split_args(r"push C:\Users\me\foto.jpg /sdcard/").unwrap(),
            vec!["push", r"C:\Users\me\foto.jpg", "/sdcard/"]
        );
        assert_eq!(
            split_args(r#"push "\\server\share\Minha Foto.jpg" /sdcard/"#).unwrap(),
            vec!["push", r"\\server\share\Minha Foto.jpg", "/sdcard/"]
        );
        assert_eq!(
            split_args(r"push \\server\share\foto.jpg /sdcard/").unwrap(),
            vec!["push", r"\\server\share\foto.jpg", "/sdcard/"]
        );
    }

    #[test]
    fn cap_terminal_output_keeps_small_output_and_respects_char_boundaries() {
        assert_eq!(cap_terminal_output("ok".to_string()), "ok");
        let text = "é".repeat(MAX_TERMINAL_OUTPUT_BYTES / 2 + 1);
        let capped = cap_terminal_output(text);
        assert!(capped.ends_with("[output truncated]"));
        assert!(capped.len() <= MAX_TERMINAL_OUTPUT_BYTES + "\n[output truncated]".len());
    }

    #[test]
    fn terminal_output_appends_truncated_marker() {
        assert_eq!(terminal_output(b"hello", false), "hello");
        assert_eq!(terminal_output(b"hello", true), "hello\n[output truncated]");
    }

    #[test]
    fn asset_name_allowlist() {
        assert!(is_expected_asset_name("scrcpy-win64-v3.3.3.zip", ".zip"));
        assert!(is_expected_asset_name(
            "scrcpy-linux-x86_64-v2.7.tar.gz",
            ".tar.gz"
        ));
        assert!(!is_expected_asset_name("scrcpy-win64-v3.3.3.exe", ".zip"));
        assert!(!is_expected_asset_name("../evil.zip", ".zip"));
        assert!(!is_expected_asset_name("/abs/scrcpy-win64-v1.zip", ".zip"));
        assert!(!is_expected_asset_name("scrcpy-win64-v1.zip ", ".zip"));
        assert!(!is_expected_asset_name("scrcpy-v1/../../evil.zip", ".zip"));
        let oversized = format!("scrcpy-{}.zip", "a".repeat(200));
        assert!(!is_expected_asset_name(&oversized, ".zip"));
    }

    #[test]
    fn filename_helpers() {
        assert_eq!(safe_file_name("report.json"), Some("report.json".into()));
        assert_eq!(safe_file_name("../../etc/passwd"), Some("passwd".into()));
        assert_eq!(
            safe_file_name("/tmp/report.json"),
            Some("report.json".into())
        );
        assert_eq!(safe_file_name(""), None);
        assert_eq!(
            sanitize_filename_component("192.168.1.50:5555"),
            "192.168.1.50_5555"
        );
        assert_eq!(
            sanitize_filename_component("emulator-5554"),
            "emulator-5554"
        );
        assert_eq!(sanitize_filename_component("../../evil"), "_.._evil");
        assert_eq!(sanitize_filename_component("..."), "device");
        assert_eq!(sanitize_filename_component(""), "device");
    }

    #[test]
    fn shell_vars_parse() {
        let text = "WINDOW=12345\nX=959\nY=24\nWIDTH=428\nHEIGHT=928\n";
        assert_eq!(parse_shell_var_int(text, "X"), Some(959));
        assert_eq!(parse_shell_var_int(text, "Y"), Some(24));
        assert_eq!(parse_shell_var_int(text, "MISSING"), None);
    }
}
