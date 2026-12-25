//! File-backed [`KeyValueStore`] for the GPUI shell.
//!
//! The state is loaded once into memory (a JSON object of string values) and
//! written atomically after every mutation. Failures are logged once and
//! degrade to memory-only, mirroring the defensive localStorage helpers.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use openscrcpy_core::storage::KeyValueStore;

pub struct FileStore {
    path: PathBuf,
    entries: Mutex<BTreeMap<String, String>>,
    persist_lock: Mutex<()>,
    warn_once: Mutex<bool>,
}

impl FileStore {
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let entries = load_entries(&path);
        Self {
            path,
            entries: Mutex::new(entries),
            persist_lock: Mutex::new(()),
            warn_once: Mutex::new(false),
        }
    }

    fn persist(&self, entries: &BTreeMap<String, String>) {
        if let Err(error) = write_entries(&self.path, entries) {
            let mut warned = self.warn_once.lock().unwrap_or_else(|e| e.into_inner());
            if !*warned {
                *warned = true;
                eprintln!(
                    "storage: could not persist {}; changes stay in memory for this session: {error}",
                    self.path.display()
                );
            }
        }
    }
}

fn load_entries(path: &Path) -> BTreeMap<String, String> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(key, value)| value.as_str().map(|text| (key, text.to_string())))
        .collect()
}

fn write_entries(path: &Path, entries: &BTreeMap<String, String>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_extension(format!("json.tmp-{}-{unique}", std::process::id()));
    let body = serde_json::to_vec_pretty(entries)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let result = (|| -> std::io::Result<()> {
        {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&tmp)?;
            file.write_all(&body)?;
            file.sync_all()?;
        }
        // `std::fs::rename` maps to MoveFileExW(MOVEFILE_REPLACE_EXISTING) on
        // Windows, so never delete the destination first: a failed second
        // rename/crash between steps would lose the stored config.
        std::fs::rename(&tmp, path)?;
        #[cfg(unix)]
        if let Some(parent) = path.parent()
            && let Ok(dir) = std::fs::File::open(parent)
        {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

impl KeyValueStore for FileStore {
    fn get(&self, key: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn set(&self, key: &str, value: &str) {
        let _persist = self.persist_lock.lock().unwrap_or_else(|e| e.into_inner());
        let snapshot = {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            entries.insert(key.to_string(), value.to_string());
            entries.clone()
        };
        self.persist(&snapshot);
    }

    fn remove(&self, key: &str) {
        let _persist = self.persist_lock.lock().unwrap_or_else(|e| e.into_inner());
        let snapshot = {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            entries.remove(key);
            entries.clone()
        };
        self.persist(&snapshot);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_store_round_trips_across_reopen() {
        let dir = std::env::temp_dir().join(format!("openscrcpy-store-{}", std::process::id()));
        let path = dir.join("storage.json");
        let _ = std::fs::remove_dir_all(&dir);
        {
            let store = FileStore::open(&path);
            store.set("scrcpy_locale", "pt-BR");
            store.set("scrcpy_background_mode", "true");
            store.remove("scrcpy_background_mode");
        }
        let reopened = FileStore::open(&path);
        assert_eq!(reopened.get("scrcpy_locale").as_deref(), Some("pt-BR"));
        assert_eq!(reopened.get("scrcpy_background_mode"), None);
        assert_eq!(reopened.keys(), vec!["scrcpy_locale".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_starts_empty() {
        let dir = std::env::temp_dir().join(format!("openscrcpy-store-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("storage.json");
        std::fs::write(&path, "{not json").unwrap();
        let store = FileStore::open(&path);
        assert!(store.keys().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
