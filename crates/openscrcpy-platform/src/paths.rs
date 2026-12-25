//! Host directories resolved from the environment (XDG on Linux, standard
//! locations on Windows/macOS), without any external path plugin.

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
    private_temp_app_dir()
}

fn private_temp_app_dir() -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

        let uid = unsafe { libc::getuid() };
        let base = std::env::temp_dir();
        let candidate = base.join(format!("openscrcpy-{uid}"));
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&candidate);
        let ok = std::fs::symlink_metadata(&candidate)
            .ok()
            .filter(|meta| meta.is_dir() && !meta.file_type().is_symlink() && meta.uid() == uid)
            .map(|meta| {
                let _ =
                    std::fs::set_permissions(&candidate, std::fs::Permissions::from_mode(0o700));
                let _ = meta;
                true
            })
            .unwrap_or(false);
        if ok {
            return candidate;
        }
        let unique = base.join(format!(
            "openscrcpy-{uid}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&unique);
        unique
    }
    #[cfg(not(unix))]
    {
        let unique = std::env::temp_dir().join(format!(
            "openscrcpy-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&unique);
        unique
    }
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
        home_dir()
            .map(|home| home.join("Movies"))
            .unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(target_os = "windows")]
    {
        home_dir()
            .map(|home| home.join("Videos"))
            .unwrap_or_else(std::env::temp_dir)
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
        let video_dir = video_dir();
        let download_dir = download_dir();
        // scrcpy/FFmpeg cannot create the parent recording directory itself.
        let _ = std::fs::create_dir_all(&video_dir);
        let _ = std::fs::create_dir_all(&download_dir);
        Self {
            app_data_dir,
            video_dir,
            download_dir,
            state_file,
        }
    }
}
