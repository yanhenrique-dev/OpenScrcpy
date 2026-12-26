//! KDE Plasma / KWin window integration.
//!
//! Wayland deliberately does not let a client query or place its own windows:
//! the compositor owns the geometry. That breaks the "remember window
//! position" feature and the recentre shortcut, which use `xdotool` on X11.
//!
//! KWin exposes a scripting interface over D-Bus instead: the app loads a
//! small JavaScript file into the compositor, the script reports the mirror
//! window's client-area position back to a tiny D-Bus service owned by the
//! app, and the same script can also move the window when the user recentres
//! it. Everything here is best effort and only active on a KDE Wayland
//! session; on X11 `xdotool` remains the primary path.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy};
use zbus::interface;

/// Well-known name owned by the app while it runs.
const DBUS_NAME: &str = "dev.yanhenrique.openscrcpy.WindowPositions";
const DBUS_PATH: &str = "/dev/yanhenrique/openscrcpy/WindowPositions";
const DBUS_INTERFACE: &str = "dev.yanhenrique.openscrcpy.WindowPositions";

/// Latest client-area origin reported per scrcpy pid.
static POSITIONS: OnceLock<Mutex<HashMap<u32, (i32, i32)>>> = OnceLock::new();
/// Keeps the service connection (and its blocking executor) alive.
static SERVICE: OnceLock<Connection> = OnceLock::new();
static INIT_RUNNING: AtomicBool = AtomicBool::new(false);
static LAST_INIT_ATTEMPT: Mutex<Option<Instant>> = Mutex::new(None);
static TRACK_LOCKS: OnceLock<Mutex<HashMap<u32, Arc<Mutex<()>>>>> = OnceLock::new();

fn positions() -> &'static Mutex<HashMap<u32, (i32, i32)>> {
    POSITIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn locked_positions() -> std::sync::MutexGuard<'static, HashMap<u32, (i32, i32)>> {
    positions().lock().expect("kwin positions lock poisoned")
}

fn pid_lock(pid: u32) -> Arc<Mutex<()>> {
    let map = TRACK_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = map.lock().expect("kwin track locks poisoned");
    Arc::clone(map.entry(pid).or_insert_with(|| Arc::new(Mutex::new(()))))
}

struct PositionServer;

#[interface(name = "dev.yanhenrique.openscrcpy.WindowPositions")]
impl PositionServer {
    /// Called by the KWin script. `token` is the scrcpy pid as a string and
    /// the coordinates are the client-area origin (`clientGeometry`).
    fn report(&self, token: String, x: i32, y: i32) {
        if let Ok(pid) = token.parse::<u32>() {
            locked_positions().insert(pid, (x, y));
        }
    }
}

/// True for a KDE Plasma session (Wayland or X11), where KWin exposes its
/// scripting interface over D-Bus.
pub(crate) fn is_kde() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|value| value.to_ascii_lowercase().contains("kde"))
}

/// True only for a KDE Wayland session.
pub(crate) fn is_kwin_wayland() -> bool {
    is_kde() && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Starts the position service once per process; transient failures can be
/// retried on a later call. Non-fatal.
pub fn init() {
    if !is_kwin_wayland() || SERVICE.get().is_some() {
        return;
    }
    if INIT_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        let mut last = LAST_INIT_ATTEMPT.lock().expect("kwin init lock poisoned");
        if last.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
            INIT_RUNNING.store(false, Ordering::SeqCst);
            return;
        }
        *last = Some(Instant::now());
    }
    std::thread::spawn(|| {
        let builder = match zbus::blocking::connection::Builder::session() {
            Ok(builder) => builder,
            Err(error) => {
                eprintln!("[kwin] no session bus: {error}");
                INIT_RUNNING.store(false, Ordering::SeqCst);
                return;
            }
        };
        let connection = match builder
            .name(DBUS_NAME)
            .and_then(|builder| builder.serve_at(DBUS_PATH, PositionServer))
            .and_then(|builder| builder.build())
        {
            Ok(connection) => connection,
            Err(error) => {
                eprintln!("[kwin] position service unavailable: {error}");
                INIT_RUNNING.store(false, Ordering::SeqCst);
                return;
            }
        };
        let _ = SERVICE.set(connection);
        INIT_RUNNING.store(false, Ordering::SeqCst);
    });
}

/// Latest known position for `pid`, populated asynchronously by the KWin
/// script. Returns `None` until the first report arrives (or on non-KDE).
pub fn cached_position(pid: u32) -> Option<(i32, i32)> {
    if is_kwin_wayland() && SERVICE.get().is_none() {
        init();
    }
    locked_positions().get(&pid).copied()
}

fn kwin_proxy() -> Option<Proxy<'static>> {
    let connection = Connection::session().ok()?;
    Proxy::new_owned(
        connection,
        "org.kde.KWin",
        "/Scripting",
        "org.kde.kwin.Scripting",
    )
    .ok()
}

/// Private directory for the scripts KWin reads.
fn script_dir() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    if !crate::single_instance::ensure_private_dir(&base) {
        eprintln!("[kwin] refusing an unverified XDG_RUNTIME_DIR");
        return None;
    }
    let dir = base.join("openscrcpy-kwin");
    if crate::single_instance::ensure_private_dir(&dir) {
        Some(dir)
    } else {
        eprintln!(
            "[kwin] could not create a private script directory {}",
            dir.display()
        );
        None
    }
}

fn write_script_file(path: &Path, body: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("script path has no parent"))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = parent.join(format!(".kwin-script-{nanos}.tmp"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    file.write_all(body.as_bytes())?;
    file.flush()?;
    std::fs::rename(&temp, path)
}

fn script_path(name: &str) -> Option<PathBuf> {
    script_dir().map(|dir| dir.join(format!("{name}.js")))
}

fn run_script(name: &str, body: &str) -> bool {
    let Some(proxy) = kwin_proxy() else {
        eprintln!("[kwin] cannot reach the KWin scripting interface");
        return false;
    };
    let _: Result<bool, _> = proxy.call("unloadScript", &(name,));
    let Some(path) = script_path(name) else {
        eprintln!("[kwin] XDG_RUNTIME_DIR is not set; cannot write {name}");
        return false;
    };
    if let Err(error) = write_script_file(&path, body) {
        eprintln!("[kwin] could not write {}: {error}", path.display());
        return false;
    }
    let load_path = path.to_string_lossy().to_string();
    let loaded: Result<i32, _> = proxy.call("loadScript", &(load_path.as_str(), name));
    if let Err(error) = loaded {
        eprintln!("[kwin] loadScript {name} failed: {error}");
        let _ = std::fs::remove_file(&path);
        return false;
    }
    let started: Result<(), _> = proxy.call("start", &());
    if let Err(error) = &started {
        eprintln!("[kwin] start {name} failed: {error}");
        let _: Result<bool, _> = proxy.call("unloadScript", &(name,));
        let _ = std::fs::remove_file(&path);
    }
    started.is_ok()
}

fn unload_script(name: &str) {
    if let Some(proxy) = kwin_proxy() {
        let _: Result<bool, _> = proxy.call("unloadScript", &(name,));
    }
    if let Some(path) = script_path(name) {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_file(std::env::temp_dir().join(format!("{name}.js")));
}

/// Loads a script that reports the mirror window's position on creation and on
/// every move. When `position` is set, the script also applies it once.
pub fn track_window(pid: u32, position: Option<(i32, i32)>) {
    if pid == 0 || !is_kwin_wayland() {
        return;
    }
    let lock = pid_lock(pid);
    std::thread::spawn(move || {
        let _guard = lock.lock().expect("kwin track lock poisoned");
        let name = format!("openscrcpy-pos-{pid}");
        let _ = run_script(&name, &track_script(pid, position));
    });
}

/// Stops reporting for `pid` and drops its cached position.
pub fn stop_tracking(pid: u32) {
    if pid == 0 {
        return;
    }
    let lock = pid_lock(pid);
    let _guard = lock.lock().expect("kwin track lock poisoned");
    if is_kwin_wayland() {
        unload_script(&format!("openscrcpy-pos-{pid}"));
    }
    // Remove after unload so a late Report during unload cannot reinsert it.
    locked_positions().remove(&pid);
}

/// Asks KWin to centre the mirror window on its current screen and raise it.
pub fn recenter(pid: u32) {
    if pid == 0 || !is_kwin_wayland() {
        return;
    }
    std::thread::spawn(move || {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let name = format!("openscrcpy-recenter-{pid}-{stamp}");
        if run_script(&name, &recenter_script(pid)) {
            std::thread::sleep(Duration::from_secs(2));
            unload_script(&name);
        }
    });
}

/// Hides the application's main window from the taskbar, pager and window
/// switcher while keeping the process and its tray icon alive. Wayland has no
/// protocol for a client to skip the taskbar, so KDE Wayland uses the KWin
/// scripting API directly.
pub fn hide(pid: u32) {
    if pid == 0 || !is_kde() {
        return;
    }
    std::thread::spawn(move || {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let name = format!("openscrcpy-hide-{pid}-{stamp}");
        if run_script(&name, &hide_script(pid)) {
            std::thread::sleep(Duration::from_secs(2));
            unload_script(&name);
        }
    });
}

/// Brings the application's main window back from a hidden/minimized state,
/// clearing the taskbar/pager/switcher skips and focusing it. Wayland does not
/// expose `unminimize()` through GPUI 0.3, so on KDE Wayland the compositor
/// scripting API does it directly.
pub fn present(pid: u32) {
    if pid == 0 || !is_kde() {
        return;
    }
    std::thread::spawn(move || {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let name = format!("openscrcpy-present-{pid}-{stamp}");
        if run_script(&name, &present_script(pid)) {
            std::thread::sleep(Duration::from_secs(2));
            unload_script(&name);
        }
    });
}

fn track_script(pid: u32, position: Option<(i32, i32)>) -> String {
    let (has_target, target_x, target_y) = match position {
        Some((x, y)) => ("true", x, y),
        None => ("false", 0, 0),
    };
    format!(
        r#"(function () {{
    var target = {pid};
    var token = "{pid}";
    var hasTarget = {has_target};
    var targetX = {target_x};
    var targetY = {target_y};

    function report(w) {{
        callDBus("{DBUS_NAME}", "{DBUS_PATH}", "{DBUS_INTERFACE}",
                "Report", token,
                Math.round(w.clientGeometry.x), Math.round(w.clientGeometry.y));
    }}

    var applied = false;
    function applyTarget(w) {{
        if (!hasTarget || applied || w.frameGeometry.width <= 0 || w.frameGeometry.height <= 0) {{
            return;
        }}
        applied = true;
        var dx = w.clientGeometry.x - w.frameGeometry.x;
        var dy = w.clientGeometry.y - w.frameGeometry.y;
        w.frameGeometry = {{
            x: Math.round(targetX - dx),
            y: Math.round(targetY - dy),
            width: w.frameGeometry.width,
            height: w.frameGeometry.height
        }};
    }}

    function attach(w) {{
        applyTarget(w);
        report(w);
        w.frameGeometryChanged.connect(function () {{
            applyTarget(w);
            report(w);
        }});
    }}

    var kwin6 = typeof workspace.windowList === "function";
    var wins = kwin6 ? workspace.windowList() : workspace.clientList();
    for (var i = 0; i < wins.length; i++) {{
        if (wins[i].pid === target) {{
            attach(wins[i]);
            return;
        }}
    }}
    var onAdded = function (w) {{
        if (w.pid === target) {{
            attach(w);
        }}
    }};
    if (kwin6) {{
        workspace.windowAdded.connect(onAdded);
    }} else if (workspace.clientAdded) {{
        workspace.clientAdded.connect(onAdded);
    }}
}})();
"#
    )
}

fn recenter_script(pid: u32) -> String {
    format!(
        r#"(function () {{
    var target = {pid};
    var kwin6 = typeof workspace.windowList === "function";
    var wins = kwin6 ? workspace.windowList() : workspace.clientList();
    for (var i = 0; i < wins.length; i++) {{
        var w = wins[i];
        if (w.pid !== target) {{
            continue;
        }}
        var area = workspace.clientArea(KWin.PlacementArea, w);
        w.frameGeometry = {{
            x: Math.round(area.x + (area.width - w.frameGeometry.width) / 2),
            y: Math.round(area.y + (area.height - w.frameGeometry.height) / 2),
            width: w.frameGeometry.width,
            height: w.frameGeometry.height
        }};
        if (kwin6) {{
            workspace.activeWindow = w;
        }} else {{
            workspace.activeClient = w;
        }}
        return;
    }}
}})();
"#
    )
}

fn hide_script(pid: u32) -> String {
    format!(
        r#"(function () {{
    var target = {pid};
    var kwin6 = typeof workspace.windowList === "function";
    function hideWindow(w) {{
        w.skipTaskbar = true;
        w.skipPager = true;
        w.skipSwitcher = true;
        w.minimized = true;
    }}
    var wins = kwin6 ? workspace.windowList() : workspace.clientList();
    for (var i = 0; i < wins.length; i++) {{
        if (wins[i].pid === target) {{
            hideWindow(wins[i]);
            return;
        }}
    }}
    var onAdded = function (w) {{
        if (w.pid === target) {{
            hideWindow(w);
        }}
    }};
    if (kwin6) {{
        workspace.windowAdded.connect(onAdded);
    }} else if (workspace.clientAdded) {{
        workspace.clientAdded.connect(onAdded);
    }}
}})();
"#
    )
}

fn present_script(pid: u32) -> String {
    format!(
        r#"(function () {{
    var target = {pid};
    var kwin6 = typeof workspace.windowList === "function";
    function presentWindow(w) {{
        w.skipTaskbar = false;
        w.skipPager = false;
        w.skipSwitcher = false;
        if (!w.onAllDesktops && workspace.currentDesktop) {{
            if (kwin6) {{
                w.desktops = [workspace.currentDesktop];
            }} else {{
                w.desktop = workspace.currentDesktop;
            }}
        }}
        w.minimized = false;
        if (kwin6) {{
            workspace.activeWindow = w;
        }} else {{
            workspace.activeClient = w;
        }}
        return true;
    }}
    var wins = kwin6 ? workspace.windowList() : workspace.clientList();
    for (var i = 0; i < wins.length; i++) {{
        if (wins[i].pid === target) {{
            presentWindow(wins[i]);
            return;
        }}
    }}
    var onAdded = function (w) {{
        if (w.pid === target) {{
            presentWindow(w);
        }}
    }};
    if (kwin6) {{
        workspace.windowAdded.connect(onAdded);
    }} else if (workspace.clientAdded) {{
        workspace.clientAdded.connect(onAdded);
    }}
}})();
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_include_expected_tokens() {
        let body = track_script(1234, Some((100, 200)));
        assert!(body.contains("var target = 1234;"));
        assert!(body.contains("var hasTarget = true;"));
        assert!(body.contains("frameGeometryChanged.connect"));
        assert!(body.contains("callDBus"));
        let body = track_script(1234, None);
        assert!(body.contains("var hasTarget = false;"));
        let body = recenter_script(1234);
        assert!(body.contains("workspace.clientArea(KWin.PlacementArea, w)"));
        assert!(body.contains("workspace.activeWindow = w"));
        assert!(body.contains("workspace.activeClient = w"));
        assert!(body.contains("workspace.clientList()"));
        let body = hide_script(1234);
        assert!(body.contains("var target = 1234;"));
        assert!(body.contains("w.skipTaskbar = true;"));
        assert!(body.contains("w.skipPager = true;"));
        assert!(body.contains("w.skipSwitcher = true;"));
        assert!(body.contains("w.minimized = true;"));
        assert!(body.contains("workspace.clientList()"));
        let body = present_script(1234);
        assert!(body.contains("var target = 1234;"));
        assert!(body.contains("w.skipTaskbar = false;"));
        assert!(body.contains("w.skipPager = false;"));
        assert!(body.contains("w.skipSwitcher = false;"));
        assert!(body.contains("w.minimized = false;"));
        assert!(body.contains("workspace.activeWindow = w;"));
        assert!(body.contains("workspace.activeClient = w;"));
    }
}
