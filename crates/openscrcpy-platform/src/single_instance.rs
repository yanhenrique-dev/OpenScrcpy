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
    shutdown: Arc<AtomicBool>,
    #[cfg(unix)]
    socket_path: Option<PathBuf>,
    #[cfg(unix)]
    listener_thread: Option<std::thread::JoinHandle<()>>,
}

fn hash_path(path: &Path) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(unix)]
pub(crate) fn ensure_private_dir(path: &Path) -> bool {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    if path.as_os_str().is_empty() {
        return false;
    }
    let _ = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path);
    let uid = unsafe { libc::getuid() };
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_dir() || meta.file_type().is_symlink() || meta.uid() != uid {
        return false;
    }
    if meta.permissions().mode() & 0o077 != 0
        && std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).is_err()
    {
        return false;
    }
    true
}

#[cfg(not(unix))]
pub(crate) fn ensure_private_dir(path: &Path) -> bool {
    std::fs::create_dir_all(path).is_ok()
}

fn runtime_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(dir);
        if ensure_private_dir(&path) {
            return Ok(path);
        }
        return Err("XDG_RUNTIME_DIR is not a private user directory".to_string());
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    #[cfg(unix)]
    let uid = unsafe { libc::getuid() };
    #[cfg(unix)]
    let name = format!("openscrcpy-{uid}-{:016x}", hash_path(Path::new(&home)));
    #[cfg(not(unix))]
    let name = format!("openscrcpy-{:016x}", hash_path(Path::new(&home)));
    let path = std::env::temp_dir().join(name);
    if !ensure_private_dir(&path) {
        return Err("Could not create a private single-instance directory".to_string());
    }
    Ok(path)
}

impl SingleInstance {
    /// Returns the primary guard, or `Err(AlreadyRunning)` after signalling
    /// the already running instance. Lock or runtime-directory failures fail
    /// closed instead of allowing two primaries to run concurrently.
    pub fn acquire() -> Result<Self, AlreadyRunning> {
        let dir = match runtime_dir() {
            Ok(dir) => dir,
            Err(error) => {
                eprintln!("OpenScrcpy: single-instance guard unavailable: {error}");
                return Err(AlreadyRunning);
            }
        };
        Self::acquire_in(&dir)
    }

    fn acquire_in(dir: &Path) -> Result<Self, AlreadyRunning> {
        if !ensure_private_dir(dir) {
            eprintln!("OpenScrcpy: refusing single-instance lock in an unverified directory");
            return Err(AlreadyRunning);
        }
        let path = dir.join("openscrcpy.lock");
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let Ok(file) = options.open(&path) else {
            eprintln!("OpenScrcpy: could not open the single-instance lock");
            return Err(AlreadyRunning);
        };
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                #[cfg(unix)]
                unix::signal_primary(dir);
                return Err(AlreadyRunning);
            }
            Err(TryLockError::Error(error)) => {
                eprintln!("OpenScrcpy: could not lock the single-instance file: {error}");
                return Err(AlreadyRunning);
            }
        }

        #[cfg(unix)]
        {
            unix::acquire_with_lock(dir, Some(file))
        }
        #[cfg(not(unix))]
        {
            Ok(Self {
                activated: Arc::new(AtomicBool::new(false)),
                _lock_file: Some(file),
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
        {
            self.shutdown.store(true, Ordering::SeqCst);
            if let Some(thread) = self.listener_thread.take() {
                let _ = thread.join();
            }
            if let Some(path) = &self.socket_path {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyRunning;

#[cfg(unix)]
mod unix {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};

    pub(super) fn socket_path(dir: &Path) -> PathBuf {
        let candidate = dir.join("openscrcpy.sock");
        // Unix domain socket paths are limited to ~104 bytes on macOS; keep
        // long XDG/temp directories from silently failing to bind. The
        // fallback lives in a private per-user directory, never in shared /tmp.
        if candidate.as_os_str().len() > 90 {
            let uid = unsafe { libc::getuid() };
            let private = std::env::temp_dir().join(format!("openscrcpy-{uid}"));
            if ensure_private_dir(&private) {
                return private.join(format!("{:016x}.sock", hash_path(&candidate)));
            }
        }
        candidate
    }

    pub(super) fn signal_primary(dir: &Path) {
        let path = socket_path(dir);
        if let Ok(meta) = std::fs::symlink_metadata(&path)
            && (meta.file_type().is_symlink() || meta.uid() != unsafe { libc::getuid() })
        {
            return;
        }
        let Ok(mut stream) = UnixStream::connect(&path) else {
            return;
        };
        let timeout = Some(std::time::Duration::from_millis(500));
        let _ = stream.set_write_timeout(timeout);
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.write_all(b"show\n");
        let _ = stream.flush();
    }

    pub(super) fn acquire_with_lock(
        dir: &Path,
        lock_file: Option<File>,
    ) -> Result<SingleInstance, AlreadyRunning> {
        let path = socket_path(dir);
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("OpenScrcpy: could not bind the single-instance socket: {error}");
                return Ok(SingleInstance {
                    activated: Arc::new(AtomicBool::new(false)),
                    _lock_file: lock_file,
                    shutdown: Arc::new(AtomicBool::new(false)),
                    socket_path: None,
                    listener_thread: None,
                });
            }
        };
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        let _ = listener.set_nonblocking(true);
        let activated = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&activated);
        let stop = Arc::clone(&shutdown);
        let thread = std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ =
                            stream.set_read_timeout(Some(std::time::Duration::from_millis(200)));
                        let mut buf = [0u8; 16];
                        let read = stream.read(&mut buf).unwrap_or(0);
                        let payload = String::from_utf8_lossy(&buf[..read]);
                        if payload.trim() == "show" {
                            flag.store(true, Ordering::SeqCst);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(SingleInstance {
            activated,
            _lock_file: lock_file,
            shutdown,
            socket_path: Some(path),
            listener_thread: Some(thread),
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_signals_the_primary() {
        let dir = std::env::temp_dir().join(format!(
            "openscrcpy-single-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let primary = SingleInstance::acquire_in(&dir).expect("primary");
        assert!(!primary.take_activation());
        let second = SingleInstance::acquire_in(&dir);
        assert!(second.is_err());
        let mut signalled = false;
        for _ in 0..100 {
            if primary.take_activation() {
                signalled = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(primary);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            signalled,
            "second launch did not signal the primary instance"
        );
    }

    #[test]
    fn idle_client_does_not_wedge_activation() {
        use std::io::Write as _;
        use std::os::unix::net::UnixStream;

        let dir = std::env::temp_dir().join(format!(
            "openscrcpy-single-idle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let primary = SingleInstance::acquire_in(&dir).expect("primary");
        let path = super::unix::socket_path(&dir);
        let idle = UnixStream::connect(&path).expect("idle client");
        let mut active = UnixStream::connect(&path).expect("active client");
        let _ = active.write_all(b"show\n");
        let mut signalled = false;
        for _ in 0..100 {
            if primary.take_activation() {
                signalled = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(idle);
        drop(primary);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(signalled, "idle client blocked activation");
    }
}
