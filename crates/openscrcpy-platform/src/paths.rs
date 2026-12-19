//! Host directories resolved from the environment (XDG on Linux, standard
//! locations on Windows/macOS), with no Tauri path plugin dependency.

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct HostPaths {
    pub app_data_dir: PathBuf,
    pub video_dir: PathBuf,
    pub download_dir: PathBuf,
    pub state_file: PathBuf,
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .or_else(|| {
                let drive = std::env::var_os("HOMEDRIVE")?;
                let path = std::env::var_os("HOMEPATH")?;
                Some(PathBuf::from(drive).join(path))
            })
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(base) = env_path("APPDATA") {
            return base.join("openscrcpy");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = home_dir() {
            return home
                .join("Library")
                .join("Application Support")
                .join("openscrcpy");
        }
    }
    if let Some(base) = env_path("XDG_DATA_HOME") {
        return base.join("openscrcpy");
    }
    if let Some(home) = home_dir() {
        return home.join(".local").join("share").join("openscrcpy");
    }
    std::env::temp_dir().join("openscrcpy")
}

/// Reads `XDG_VIDEOS_DIR`/`XDG_DOWNLOAD_DIR` from `user-dirs.dirs`, e.g.
/// `XDG_VIDEOS_DIR="$HOME/Videos"`.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn xdg_user_dir(key: &str, home: &Path) -> Option<PathBuf> {
    let config_home =
        env_path("XDG_CONFIG_HOME").or_else(|| home_dir().map(|h| h.join(".config")))?;
    let text = std::fs::read_to_string(config_home.join("user-dirs.dirs")).ok()?;
    let prefix = format!("{key}=");
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(&prefix) else {
            continue;
        };
        let value = rest.trim().trim_matches('"');
        let expanded = if let Some(rel) = value.strip_prefix("$HOME/") {
            home.join(rel)
        } else if value == "$HOME" {
            home.to_path_buf()
        } else {
            PathBuf::from(value)
        };
        if expanded.is_absolute() {
            return Some(expanded);
        }
    }
    None
}

fn video_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        return home_dir()
            .map(|home| home.join("Movies"))
            .unwrap_or_else(std::env::temp_dir);
    }
    #[cfg(target_os = "windows")]
    {
        return home_dir()
            .map(|home| home.join("Videos"))
            .unwrap_or_else(std::env::temp_dir);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(home) = home_dir() {
            if let Some(dir) = xdg_user_dir("XDG_VIDEOS_DIR", &home) {
                return dir;
            }
            return home.join("Videos");
        }
        std::env::temp_dir()
    }
}

fn download_dir() -> PathBuf {
    if let Some(home) = home_dir() {
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        if let Some(dir) = xdg_user_dir("XDG_DOWNLOAD_DIR", &home) {
            return dir;
        }
        return home.join("Downloads");
    }
    std::env::temp_dir()
}

impl HostPaths {
    pub fn resolve() -> Self {
        let app_data_dir = app_data_dir();
        let state_file = app_data_dir.join("storage.json");
        Self {
            app_data_dir,
            video_dir: video_dir(),
            download_dir: download_dir(),
            state_file,
        }
    }
}
