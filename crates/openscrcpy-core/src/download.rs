//! scrcpy release download helpers: asset resolution, checksum parsing,
//! archive extraction and install directory selection.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tar::Archive;

static INSTALL_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Asset tag and archive extension for the running platform. Linux arm64 has
/// no official scrcpy build, so it fails with a message instead of silently
/// downloading the x86_64 archive.
pub fn resolve_asset(os: &str, arch: &str) -> Result<(&'static str, &'static str), String> {
    match (os, arch) {
        ("linux", "x86_64") => Ok(("linux-x86_64", ".tar.gz")),
        ("linux", "aarch64") => Err(
            "No official scrcpy build for Linux arm64. Install scrcpy from your distribution package manager."
                .to_string(),
        ),
        ("windows", "x86_64") => Ok(("win64", ".zip")),
        ("windows", "aarch64") => Ok(("winarm64", ".zip")),
        ("windows", "x86") => Ok(("win32", ".zip")),
        ("macos", "x86_64") => Ok(("macos-x86_64", ".tar.gz")),
        ("macos", "aarch64") => Ok(("macos-aarch64", ".tar.gz")),
        _ => Err(format!(
            "Unsupported platform for auto-download: {} ({})",
            os, arch
        )),
    }
}

/// Find the checksum for `filename` in a SHA256SUMS.txt body. A matching line
/// with a malformed hash is an error, not a skip: the release file is the
/// only integrity signal we have.
pub fn parse_sha256sums(text: &str, filename: &str) -> Result<String, String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        if name.trim_start_matches('*') != filename {
            continue;
        }
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(hash.to_ascii_lowercase());
        }
        return Err(format!("Malformed SHA256 entry for {}", filename));
    }
    Err(format!("SHA256SUMS.txt has no entry for {}", filename))
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("Failed to open archive for checksum: {}", e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest.as_slice() {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Ok(hex)
}

pub fn exe_name(base: &str) -> String {
    let ext = std::env::consts::EXE_EXTENSION;
    if ext.is_empty() {
        base.to_string()
    } else {
        format!("{}.{}", base, ext)
    }
}

/// Resolves the install directory once: the executable directory's
/// `scrcpy-bin` in portable mode when writable, otherwise `app_data_dir/scrcpy-bin`.
/// `app_data_dir` is supplied by the host paths resolver.
pub fn init_install_dir(app_data_dir: Option<PathBuf>) -> PathBuf {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .filter(|dir| is_private_user_dir(dir) && is_writable(dir))
        .map(|dir| dir.join("scrcpy-bin"));
    let chosen = portable
        .or_else(|| app_data_dir.map(|dir| dir.join("scrcpy-bin")))
        .unwrap_or_else(|| unique_private_temp_dir().join("scrcpy-bin"));
    INSTALL_DIR.get_or_init(|| chosen).clone()
}

/// True when `dir` is a real directory owned by the current user and not
/// writable by group/other users. Used to keep portable binaries from being
/// planted by another local user in shared locations such as `/tmp`.
#[cfg(unix)]
pub fn is_private_user_dir(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(metadata) = std::fs::symlink_metadata(dir) else {
        return false;
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return false;
    }
    let uid = unsafe { libc::getuid() };
    metadata.uid() == uid && metadata.mode() & 0o022 == 0
}

#[cfg(not(unix))]
pub fn is_private_user_dir(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir)
        .is_ok_and(|metadata| !metadata.file_type().is_symlink() && metadata.is_dir())
}

/// Creates a private per-process directory in the temporary folder instead of
/// sharing a predictable fixed path with other local users.
fn unique_private_temp_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("openscrcpy-{}-{nanos}", std::process::id()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    }
    #[cfg(not(unix))]
    {
        let _ = std::fs::create_dir_all(&dir);
    }
    dir
}

pub fn install_dir() -> Option<&'static Path> {
    INSTALL_DIR.get().map(PathBuf::as_path)
}

fn is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    if std::fs::symlink_metadata(dir)
        .map(|metadata| metadata.file_type().is_symlink() || !metadata.file_type().is_dir())
        .unwrap_or(true)
    {
        return false;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!(".write-test-{}-{nanos}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

const MAX_ARCHIVE_ENTRIES: usize = 10_000;
const MAX_ARCHIVE_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;
/// Decompressed stream bound includes tar headers and GNU/PAX metadata that
/// `tar::Archive` buffers while resolving entries.
const MAX_TAR_STREAM_BYTES: u64 = MAX_ARCHIVE_UNCOMPRESSED_BYTES + 64 * 1024 * 1024;
const MAX_INSTALLED_BYTES: u64 = 1024 * 1024 * 1024;

struct LimitedReader<R> {
    inner: R,
    remaining: u64,
}

impl<R: Read> LimitedReader<R> {
    fn new(inner: R, limit: u64) -> Self {
        Self {
            inner,
            remaining: limit,
        }
    }
}

impl<R: Read> Read for LimitedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.remaining == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Downloaded archive is too large",
            ));
        }
        let max = buf.len().min(self.remaining as usize);
        let read = self.inner.read(&mut buf[..max])?;
        self.remaining -= read as u64;
        Ok(read)
    }
}

fn validate_entry_path(path: &Path) -> Result<(), String> {
    use std::path::Component;
    if path.as_os_str().is_empty() || path.is_absolute() {
        return Err("Archive contains an invalid path".to_string());
    }
    let mut has_normal = false;
    for component in path.components() {
        match component {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Archive contains a path traversal component".to_string());
            }
        }
    }
    if !has_normal {
        return Err("Archive contains an empty entry path".to_string());
    }
    Ok(())
}

fn validate_zip_archive(archive: &mut zip::ZipArchive<std::fs::File>) -> Result<(), String> {
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err("Downloaded archive contains too many entries".to_string());
    }
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|e| format!("Failed to inspect zip entry: {}", e))?;
        let name = entry
            .name()
            .map_err(|e| format!("Invalid zip entry name: {}", e))?;
        if name.contains('\0') || name.contains('\\') {
            return Err("Archive contains an unsafe entry name".to_string());
        }
        validate_entry_path(Path::new(name.as_ref()))?;
        if let Some(mode) = entry.unix_mode() {
            let kind = mode & 0o170000;
            if kind != 0 && kind != 0o040000 && kind != 0o100000 {
                return Err("Archive contains a symlink or special file".to_string());
            }
        }
        if !entry.is_dir() {
            total = total
                .checked_add(entry.size())
                .ok_or_else(|| "Downloaded archive is too large".to_string())?;
            if total > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
                return Err("Downloaded archive is too large".to_string());
            }
        }
    }
    Ok(())
}

fn validate_tar_archive(archive: &Path) -> Result<(), String> {
    validate_tar_archive_with_limit(archive, MAX_TAR_STREAM_BYTES)
}

fn validate_tar_archive_with_limit(archive_path: &Path, stream_limit: u64) -> Result<(), String> {
    let file =
        std::fs::File::open(archive_path).map_err(|e| format!("Failed to open tar.gz: {}", e))?;
    let limited = LimitedReader::new(GzDecoder::new(file), stream_limit);
    let mut archive = Archive::new(limited);
    let entries = archive
        .entries()
        .map_err(|e| format!("Failed to read tar archive: {}", e))?;
    let mut count = 0usize;
    let mut total: u64 = 0;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to inspect tar entry: {}", e))?;
        let entry_type = entry.header().entry_type();
        if entry_type.is_file() || entry_type.is_dir() || entry_type.is_contiguous() {
            let path = entry
                .path()
                .map_err(|e| format!("Invalid tar entry path: {}", e))?;
            validate_entry_path(&path)?;
            if !entry_type.is_dir() {
                total = total
                    .checked_add(entry.size())
                    .ok_or_else(|| "Downloaded archive is too large".to_string())?;
                if total > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
                    return Err("Downloaded archive is too large".to_string());
                }
            }
        } else if !(entry_type.is_gnu_longname()
            || entry_type.is_gnu_longlink()
            || entry_type.is_pax_global_extensions()
            || entry_type.is_pax_local_extensions())
        {
            return Err("Archive contains a symlink or special file".to_string());
        }
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err("Downloaded archive contains too many entries".to_string());
        }
    }
    Ok(())
}

pub fn extract_archive(archive: &Path, dest: &Path, extension: &str) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    if extension == ".zip" {
        let file =
            std::fs::File::open(archive).map_err(|e| format!("Failed to open zip: {}", e))?;
        let mut zip =
            zip::ZipArchive::new(file).map_err(|e| format!("Failed to read zip archive: {}", e))?;
        validate_zip_archive(&mut zip)?;
        zip.extract(dest)
            .map_err(|e| format!("Failed to extract: {}", e))?;
    } else {
        validate_tar_archive(archive)?;
        let file =
            std::fs::File::open(archive).map_err(|e| format!("Failed to open tar.gz: {}", e))?;
        let tar = LimitedReader::new(GzDecoder::new(file), MAX_TAR_STREAM_BYTES);
        let mut archive = Archive::new(tar);
        archive
            .unpack(dest)
            .map_err(|e| format!("Failed to extract tar: {}", e))?;
    }
    Ok(())
}

/// Release archives usually contain a single root folder; Windows zips put
/// the files at the top level. Both are flattened to the same target.
pub fn single_root(extract_dir: &Path) -> Result<PathBuf, String> {
    let mut entries = std::fs::read_dir(extract_dir).map_err(|e| e.to_string())?;
    let first = entries.next();
    let has_second = entries.next().is_some();
    match first {
        Some(entry) => {
            let path = entry.map_err(|e| e.to_string())?.path();
            let is_real_dir = std::fs::symlink_metadata(&path)
                .map(|metadata| metadata.file_type().is_dir())
                .unwrap_or(false);
            if is_real_dir && !has_second {
                Ok(path)
            } else {
                Ok(extract_dir.to_path_buf())
            }
        }
        None => Err("Downloaded archive was empty".to_string()),
    }
}

fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_file())
        .unwrap_or(false)
}

fn validate_tree(root: &Path) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    let mut entries = 0usize;
    let mut total: u64 = 0;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let file_type = entry.file_type().map_err(|e| e.to_string())?;
            entries += 1;
            if entries > MAX_ARCHIVE_ENTRIES {
                return Err("Downloaded archive contains too many files".to_string());
            }
            if file_type.is_symlink() {
                return Err("Downloaded archive contains a symbolic link".to_string());
            }
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                let metadata = entry.metadata().map_err(|e| e.to_string())?;
                total = total
                    .checked_add(metadata.len())
                    .ok_or_else(|| "Downloaded archive is too large".to_string())?;
                if total > MAX_INSTALLED_BYTES {
                    return Err("Downloaded archive is too large".to_string());
                }
            } else {
                return Err("Downloaded archive contains a non-regular file".to_string());
            }
        }
    }
    Ok(())
}

pub fn validate_extracted(dir: &Path, adb_expected: bool) -> Result<(), String> {
    let metadata = std::fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
    if !metadata.file_type().is_dir() {
        return Err("Downloaded archive root is not a directory".to_string());
    }
    validate_tree(dir)?;
    if !is_regular_file(&dir.join(exe_name("scrcpy"))) {
        return Err("Downloaded archive did not contain the expected scrcpy binary".to_string());
    }
    if adb_expected && !is_regular_file(&dir.join(exe_name("adb"))) {
        return Err("Downloaded archive did not contain the expected adb binary".to_string());
    }
    if !is_regular_file(&dir.join("scrcpy-server")) {
        return Err("Downloaded archive did not contain the expected scrcpy server".to_string());
    }
    Ok(())
}

pub fn copy_dir_all(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> std::io::Result<()> {
    let src_ref = src.as_ref();
    let dst_ref = dst.as_ref();

    if let Ok(metadata) = std::fs::symlink_metadata(dst_ref)
        && metadata.file_type().is_symlink()
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Refusing to copy into a symbolic link",
        ));
    }
    let canonical_dst = if dst_ref.exists() {
        dst_ref.canonicalize()?
    } else {
        std::fs::create_dir_all(dst_ref)?;
        dst_ref.canonicalize()?
    };

    for entry in std::fs::read_dir(src_ref)? {
        let entry = entry?;
        let entry_path = entry.path();
        let file_name = entry.file_name();

        let file_name_str = file_name.to_string_lossy();
        if file_name_str.contains("..")
            || file_name_str.contains('/')
            || file_name_str.contains('\\')
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Directory entry contains directory traversal components",
            ));
        }

        let target_path = dst_ref.join(&file_name);
        if let Ok(metadata) = std::fs::symlink_metadata(&target_path)
            && metadata.file_type().is_symlink()
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Refusing to overwrite a symbolic link",
            ));
        }

        if let Some(parent_dir) = target_path.parent()
            && parent_dir.exists()
        {
            let canonical_parent = parent_dir.canonicalize()?;
            if !canonical_parent.starts_with(&canonical_dst) && canonical_parent != canonical_dst {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Path traversal attempt detected during directory copy",
                ));
            }
        }

        let ty = entry.file_type()?;
        if ty.is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Refusing to copy a symbolic link",
            ));
        }
        if ty.is_dir() {
            copy_dir_all(&entry_path, &target_path)?;
        } else if ty.is_file() {
            std::fs::copy(&entry_path, &target_path)?;
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Refusing to copy a non-regular file",
            ));
        }
    }
    Ok(())
}

/// Removes every listed path unless disarmed. Used so a failed download or
/// extraction cannot leave `scrcpy-bin.new`, a partial archive or the extract
/// directory behind.
pub struct TempCleanup {
    paths: Vec<PathBuf>,
    armed: bool,
}

impl TempCleanup {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        for path in &paths {
            remove_path(path);
        }
        Self { paths, armed: true }
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempCleanup {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        for path in &self.paths {
            remove_path(path);
        }
    }
}

fn remove_path(path: &Path) {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => {
            let _ = std::fs::remove_dir_all(path);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(path);
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_asset_maps_every_supported_platform() {
        assert_eq!(
            resolve_asset("linux", "x86_64").unwrap(),
            ("linux-x86_64", ".tar.gz")
        );
        assert_eq!(
            resolve_asset("windows", "x86_64").unwrap(),
            ("win64", ".zip")
        );
        assert_eq!(
            resolve_asset("windows", "aarch64").unwrap(),
            ("winarm64", ".zip")
        );
        assert_eq!(resolve_asset("windows", "x86").unwrap(), ("win32", ".zip"));
        assert_eq!(
            resolve_asset("macos", "x86_64").unwrap(),
            ("macos-x86_64", ".tar.gz")
        );
        assert_eq!(
            resolve_asset("macos", "aarch64").unwrap(),
            ("macos-aarch64", ".tar.gz")
        );
        assert!(resolve_asset("linux", "aarch64").is_err());
        assert!(resolve_asset("freebsd", "x86_64").is_err());
    }

    #[test]
    fn parse_sha256sums_finds_the_asset_line() {
        let sums = "\
aaaabbbbccccddddeeeeffff0000111122223333444455556666777788889999  scrcpy-linux-x86_64-v3.3.3.tar.gz
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef *scrcpy-win64-v3.3.3.zip
";
        assert_eq!(
            parse_sha256sums(sums, "scrcpy-win64-v3.3.3.zip").unwrap(),
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        );
        assert!(parse_sha256sums(sums, "scrcpy-win64-v9.9.9.zip").is_err());
    }

    #[test]
    fn parse_sha256sums_rejects_a_malformed_hash() {
        let sums = "not-a-hash  scrcpy-win64-v3.3.3.zip\n";
        assert!(parse_sha256sums(sums, "scrcpy-win64-v3.3.3.zip").is_err());
    }

    #[test]
    fn temp_cleanup_removes_armed_paths_and_keeps_disarmed() {
        let base = std::env::temp_dir().join(format!("openscrcpy-cleanup-{}", std::process::id()));
        let leftover = base.join("leftover");
        let disarmed_output = base.join("disarmed-output");
        let armed_output = base.join("armed-output");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&leftover).unwrap();
        std::fs::write(leftover.join("x"), b"x").unwrap();
        {
            // Construction cleans leftovers immediately.
            let mut cleanup = TempCleanup::new(vec![leftover.clone(), disarmed_output.clone()]);
            assert!(!leftover.exists());
            // Outputs created after construction survive when disarmed.
            std::fs::write(&disarmed_output, b"y").unwrap();
            cleanup.disarm();
        }
        assert!(disarmed_output.exists());
        {
            let _cleanup = TempCleanup::new(vec![disarmed_output.clone(), armed_output.clone()]);
            std::fs::write(&armed_output, b"z").unwrap();
        }
        // Armed cleanup removes outputs created during the operation.
        assert!(!disarmed_output.exists());
        assert!(!armed_output.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn extract_archive_rejects_tar_symlinks() {
        use flate2::write::GzEncoder;
        let base = std::env::temp_dir().join(format!(
            "openscrcpy-archive-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let archive_path = base.join("payload.tar.gz");
        let encoder = GzEncoder::new(
            std::fs::File::create(&archive_path).unwrap(),
            flate2::Compression::default(),
        );
        let mut builder = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(0);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_link_name("/etc/passwd").unwrap();
        header.set_cksum();
        builder
            .append_data(&mut header, "scrcpy-bin/scrcpy-server", std::io::empty())
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();

        let dest = base.join("out");
        let error = extract_archive(&archive_path, &dest, ".tar.gz").unwrap_err();
        assert!(error.contains("symlink"), "unexpected error: {error}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn validate_extracted_checks_tree_and_server() {
        let base = std::env::temp_dir().join(format!(
            "openscrcpy-validate-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join(exe_name("scrcpy")), b"bin").unwrap();
        std::fs::write(base.join("scrcpy-server"), b"server").unwrap();
        assert!(validate_extracted(&base, false).is_ok());

        std::fs::remove_file(base.join("scrcpy-server")).unwrap();
        assert!(validate_extracted(&base, false).is_err());
        std::fs::write(base.join("scrcpy-server"), b"server").unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", base.join("link")).unwrap();
            let error = validate_extracted(&base, false).unwrap_err();
            assert!(error.contains("symbolic link"), "unexpected error: {error}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn tar_metadata_is_bounded_by_stream_limit() {
        use flate2::write::GzEncoder;
        let base = std::env::temp_dir().join(format!(
            "openscrcpy-tar-limit-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let archive_path = base.join("metadata.tar.gz");
        let encoder = GzEncoder::new(
            std::fs::File::create(&archive_path).unwrap(),
            flate2::Compression::fast(),
        );
        let mut builder = tar::Builder::new(encoder);
        let long_name = format!("scrcpy-bin/{}.txt", "a".repeat(20_000));
        let mut header = tar::Header::new_gnu();
        header.set_size(4);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, long_name, &b"data"[..])
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();
        let err = validate_tar_archive_with_limit(&archive_path, 1024).unwrap_err();
        assert!(
            err.contains("too large") || err.contains("Failed to read tar"),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
