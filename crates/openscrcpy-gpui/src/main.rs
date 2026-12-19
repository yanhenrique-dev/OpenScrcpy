#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! OpenScrcpy native GPUI shell.

mod app;
mod capability_policy;
mod combos;
mod root;
mod theme;
mod theme_switch;
mod views;
mod widgets;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use openscrcpy_core::download;
use openscrcpy_core::storage::{MainWindowState, load_main_window_state, save_main_window_state};
#[cfg(target_os = "linux")]
use openscrcpy_platform::shortcuts;
use openscrcpy_platform::single_instance::SingleInstance;
use openscrcpy_platform::storage::FileStore;
use openscrcpy_platform::{HostPaths, ScrcpyState, session};
use tokio::sync::mpsc::unbounded_channel;

use app::AppView;

fn window_bounds(saved: Option<MainWindowState>, cx: &App) -> Bounds<Pixels> {
    let fallback = Bounds::centered(None, size(px(1200.), px(890.)), cx);
    let Some(saved) = saved else {
        return fallback;
    };
    let monitors: Vec<(f64, f64, f64, f64)> = cx
        .displays()
        .iter()
        .map(|display| {
            let bounds = display.bounds();
            (
                bounds.origin.x.as_f32() as f64,
                bounds.origin.y.as_f32() as f64,
                bounds.size.width.as_f32() as f64,
                bounds.size.height.as_f32() as f64,
            )
        })
        .collect();
    if !saved.is_on_any_monitor(&monitors) {
        return fallback;
    }
    Bounds {
        origin: point(px(saved.x as f32), px(saved.y as f32)),
        size: size(px(saved.width as f32), px(saved.height as f32)),
    }
}

/// Persists the main window geometry, preserving the previous normal bounds
/// when the window is maximized.
pub(crate) fn save_main_window_geometry(store: &FileStore, window: &Window) {
    let maximized = window.is_maximized();
    let bounds = window.bounds();
    if maximized {
        // Preserve the previous normal bounds; when there is no history yet
        // (first run starts maximized), keep the default until unmaximized.
        if let Some(mut state) = load_main_window_state(store) {
            state.maximized = true;
            save_main_window_state(store, &state);
        }
    } else {
        save_main_window_state(
            store,
            &MainWindowState {
                width: bounds.size.width.as_f32() as f64,
                height: bounds.size.height.as_f32() as f64,
                x: bounds.origin.x.as_f32() as f64,
                y: bounds.origin.y.as_f32() as f64,
                maximized: false,
            },
        );
    }
}

fn panic_payload_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else {
        "Unknown panic".to_string()
    }
}

fn write_crash_report(app_data_dir: &std::path::Path, message: &str) {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let report = serde_json::json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "appVersion": env!("CARGO_PKG_VERSION"),
        "userAgent": format!(
            "OpenScrcpy GPUI {} ({}/{})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        "error": openscrcpy_core::storage::redact_diagnostic_text(message),
        "stack": openscrcpy_core::storage::redact_diagnostic_text(
            &std::backtrace::Backtrace::force_capture().to_string()
        ),
    });
    let path = app_data_dir.join(format!("openscrcpy-crash-{timestamp}.json"));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(&report) {
        let _ = std::fs::write(&path, bytes);
    }
    eprintln!("OpenScrcpy crashed: {message}");
    eprintln!("Crash report written to {}", path.display());
}

/// Relaunches the current binary (or the backing AppImage) with the same
/// arguments. Used by the error boundary and after in-app updates; after an
/// update `program` points at the freshly installed AppImage path.
pub(crate) fn restart_process(program: Option<&Path>) -> Result<(), String> {
    let program = match program {
        Some(path) => path.to_path_buf(),
        None => openscrcpy_platform::updater::current_update_target()
            .ok()
            .or_else(|| std::env::current_exe().ok())
            .unwrap_or_else(|| PathBuf::from("openscrcpy")),
    };
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    #[cfg(unix)]
    {
        // Wait for this process (and its single-instance socket) to exit
        // before launching the replacement so the new instance is primary.
        let script = "while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; shift; exec \"$@\"";
        std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .arg("openscrcpy-restart")
            .arg(std::process::id().to_string())
            .arg(&program)
            .args(&args)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Could not restart OpenScrcpy: {error}"))
    }
    #[cfg(not(unix))]
    {
        std::process::Command::new(program)
            .args(&args)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Could not restart OpenScrcpy: {error}"))
    }
}

fn main() {
    let paths = HostPaths::resolve();
    let app_data_dir = paths.app_data_dir.clone();
    download::init_install_dir(Some(paths.app_data_dir.clone()));

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let rt = runtime.handle().clone();

    let store = Arc::new(FileStore::open(&paths.state_file));
    let state = Arc::new(ScrcpyState::new(paths));
    let saved_window = load_main_window_state(store.as_ref());
    let single_instance = match SingleInstance::acquire() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    #[cfg(target_os = "linux")]
    openscrcpy_platform::kwin::init();

    #[cfg(target_os = "linux")]
    if let Some(shortcuts) = shortcuts::register_with_logging(Arc::clone(&state)) {
        // Keep the hotkey manager alive for the process lifetime.
        std::mem::forget(shortcuts);
    }

    let state_for_app = Arc::clone(&state);
    let run_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        gpui_kit::application()
            .with_assets(gpui_kit::assets::AllAssets)
            .run(move |cx| {
                gpui_kit::init(cx);

                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(window_bounds(
                        saved_window.clone(),
                        cx,
                    ))),
                    window_min_size: Some(size(px(960.), px(640.))),
                    app_id: Some("openscrcpy".to_string()),
                    window_decorations: Some(WindowDecorations::Client),
                    titlebar: Some(TitleBar::title_bar_options()),
                    app_owns_titlebar_drag: true,
                    ..Default::default()
                };

                let (ui_tx, ui_rx) = unbounded_channel();
                let state_for_window = Arc::clone(&state_for_app);
                let store_for_window = Arc::clone(&store);
                let rt_for_window = rt.clone();
                let tx_for_window = ui_tx.clone();
                let single_instance = single_instance;
                let start_maximized = saved_window.as_ref().is_some_and(|state| state.maximized);
                let open = gpui_kit::open_window(options, cx, move |window, cx| {
                    window.set_window_title("OpenScrcpy");

                    cx.new(|cx| {
                        AppView::new_with_single_instance(
                            state_for_window,
                            store_for_window,
                            rt_for_window,
                            tx_for_window,
                            ui_rx,
                            Some(single_instance),
                            window,
                            cx,
                        )
                    })
                });

                cx.spawn(async move |cx| -> gpui_kit::Result<()> {
                    let (handle, view) = open.await?;
                    view.update(cx, |view, cx| {
                        view.window_handle = Some(handle);
                        view.initialize(cx);
                    });
                    if start_maximized {
                        let _ = handle.update(cx, |_, window, _| window.zoom_window());
                    }

                    // Background mode: closing the window hides it to the tray instead of
                    // exiting; otherwise closing saves the geometry/config and runs the quit
                    // teardown (`on_app_quit`).
                    let view_for_close = view.clone();
                    let _ = handle.update(cx, |_, window, cx| {
                        window.on_window_should_close(cx, move |window, cx| {
                            let background = view_for_close.read(cx).background_active();
                            if background {
                                let store = view_for_close.read(cx).store.clone();
                                save_main_window_geometry(store.as_ref(), window);
                                window.minimize_window();
                                #[cfg(target_os = "linux")]
                                openscrcpy_platform::main_window::hide(std::process::id());
                                return false;
                            }
                            let store = view_for_close.read(cx).store.clone();
                            save_main_window_geometry(store.as_ref(), window);
                            view_for_close.update(cx, |view, _| view.persist_config());
                            cx.quit();
                            true
                        });
                    });
                    Ok(())
                })
                .detach_and_log_err(cx);
            });
    }));
    if let Err(payload) = run_result {
        let message = panic_payload_message(payload.as_ref());
        write_crash_report(&app_data_dir, &message);
    }

    // Application loop finished: make sure no child survives.
    session::teardown_sessions(&state);
    drop(runtime);
}
