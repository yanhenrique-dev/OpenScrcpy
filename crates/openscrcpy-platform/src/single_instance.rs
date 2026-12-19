//! Single-instance guard. A second launch asks the running instance to
//! surface its main window and exits, matching `tauri-plugin-single-instance`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct SingleInstance {
    activated: Arc<AtomicBool>,
    #[cfg(unix)]
    socket_path: Option<std::path::PathBuf>,
}

impl SingleInstance {
    /// Returns the primary guard, or `Err(AlreadyRunning)` after signalling
    /// the already running instance. Failures to create the socket are
    /// non-fatal and return a guard that never reports activation.
    pub fn acquire() -> Result<Self, AlreadyRunning> {
        #[cfg(unix)]
        {
            unix::acquire()
        }
        #[cfg(not(unix))]
        {
            Ok(Self {
                activated: Arc::new(AtomicBool::new(false)),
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
    use std::path::PathBuf;

    fn hash_path(path: &std::path::Path) -> u64 {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in path.to_string_lossy().as_bytes() {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }

    fn socket_path() -> PathBuf {
        let candidate = if let Some(dir) =
            std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty())
        {
            PathBuf::from(dir).join("openscrcpy.sock")
        } else {
            // Fall back to a per-user name in the temp dir derived from HOME.
            let home = std::env::var("HOME").unwrap_or_default();
            std::env::temp_dir().join(format!("openscrcpy-{:016x}.sock", hash_path(home.as_ref())))
        };
        // Unix domain socket paths are limited to ~104 bytes on macOS; keep
        // long XDG/temp directories from silently failing to bind.
        if candidate.as_os_str().len() > 90 {
            std::env::temp_dir().join(format!("openscrcpy-{:016x}.sock", hash_path(&candidate)))
        } else {
            candidate
        }
    }

    pub(super) fn acquire() -> Result<SingleInstance, AlreadyRunning> {
        let path = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&path) {
            let _ = stream.write_all(b"show\n");
            return Err(AlreadyRunning);
        }
        // Stale socket from a crashed instance: replace it.
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(_) => {
                return Ok(SingleInstance {
                    activated: Arc::new(AtomicBool::new(false)),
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
