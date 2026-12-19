//! Single-instance guard. A second launch asks the running instance to
//! surface its main window and exits.
//!
//! Uniqueness is enforced with an exclusive OS file lock (`File::try_lock`),
//! which avoids the connect/remove/bind TOCTOU race of checking the Unix
//! socket path directly. Unix additionally uses a local socket to signal the
//! primary instance to surface its window.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct SingleInstance {
    activated: Arc<AtomicBool>,
    _lock_file: Option<File>,
    #[cfg(unix)]
    socket_path: Option<PathBuf>,
}

fn hash_path(path: &Path) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    std::env::temp_dir().join(format!("openscrcpy-{:016x}", hash_path(Path::new(&home))))
}

fn lock_path() -> PathBuf {
    runtime_dir().join("openscrcpy.lock")
}

impl SingleInstance {
    /// Returns the primary guard, or `Err(AlreadyRunning)` after signalling
    /// the already running instance. Failures to create the socket are
    /// non-fatal and return a guard that never reports activation.
    pub fn acquire() -> Result<Self, AlreadyRunning> {
        let path = lock_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .ok();
        if let Some(file) = &lock_file {
            match file.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => {
                    #[cfg(unix)]
                    unix::signal_primary();
                    return Err(AlreadyRunning);
                }
                Err(TryLockError::Error(_)) => {}
            }
        }

        #[cfg(unix)]
        {
            unix::acquire_with_lock(lock_file)
        }
        #[cfg(not(unix))]
        {
            Ok(Self {
                activated: Arc::new(AtomicBool::new(false)),
                _lock_file: lock_file,
            })
        }
    }

    /// True once (consumes the flag) when a second launch asked us to show.
    pub fn take_activation(&self) -> bool {
        self.activated.swap(false, Ordering::SeqCst)
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(path) = &self.socket_path {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyRunning;

#[cfg(unix)]
mod unix {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};

    fn socket_path() -> PathBuf {
        let candidate = runtime_dir().join("openscrcpy.sock");
        // Unix domain socket paths are limited to ~104 bytes on macOS; keep
        // long XDG/temp directories from silently failing to bind.
        if candidate.as_os_str().len() > 90 {
            std::env::temp_dir().join(format!("openscrcpy-{:016x}.sock", hash_path(&candidate)))
        } else {
            candidate
        }
    }

    pub(super) fn signal_primary() {
        let path = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&path) {
            let _ = stream.write_all(b"show\n");
        }
    }

    pub(super) fn acquire_with_lock(
        lock_file: Option<File>,
    ) -> Result<SingleInstance, AlreadyRunning> {
        let path = socket_path();
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(_) => {
                return Ok(SingleInstance {
                    activated: Arc::new(AtomicBool::new(false)),
                    _lock_file: lock_file,
                    socket_path: None,
                });
            }
        };
        let activated = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&activated);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                let mut buf = [0u8; 16];
                let _ = stream.read(&mut buf);
                flag.store(true, Ordering::SeqCst);
            }
        });
        Ok(SingleInstance {
            activated,
            _lock_file: lock_file,
            socket_path: Some(path),
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_signals_the_primary() {
        // Use a private runtime dir so the test does not collide with a
        // running development instance.
        let dir = std::env::temp_dir().join(format!(
            "openscrcpy-single-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: this test runs in its own process and sets the variable
        // before acquiring the instance guard.
        unsafe { std::env::set_var("XDG_RUNTIME_DIR", &dir) };
        let primary = SingleInstance::acquire().expect("primary");
        assert!(!primary.take_activation());
        let second = SingleInstance::acquire();
        assert!(second.is_err());
        for _ in 0..50 {
            if primary.take_activation() {
                drop(primary);
                let _ = std::fs::remove_dir_all(&dir);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("second launch did not signal the primary instance");
    }
}
