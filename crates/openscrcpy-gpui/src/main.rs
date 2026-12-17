//! OpenScrcpy native GPUI shell.

mod app;
mod root;
mod theme;
mod views;
mod widgets;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use openscrcpy_core::download;
use openscrcpy_core::storage::{MainWindowState, load_main_window_state, save_main_window_state};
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
        let mut state = load_main_window_state(store).unwrap_or(MainWindowState {
            width: bounds.size.width.as_f32() as f64,
            height: bounds.size.height.as_f32() as f64,
            x: bounds.origin.x.as_f32() as f64,
            y: bounds.origin.y.as_f32() as f64,
            maximized: true,
        });
        state.maximized = true;
        save_main_window_state(store, &state);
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

fn main() {
    let paths = HostPaths::resolve();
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

    if let Some(shortcuts) = shortcuts::register_with_logging(Arc::clone(&state)) {
        // Keep the hotkey manager alive for the process lifetime.
        std::mem::forget(shortcuts);
    }

    let state_for_app = Arc::clone(&state);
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
            let (handle, view) = gpui_kit::open_window(options, cx, move |window, cx| {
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
            })
            .expect("failed to open main window");

            view.update(cx, |view, cx| {
                view.window_handle = Some(handle);
                view.initialize(cx);
            });

            // Background mode: closing the window minimizes it instead of exiting;
            // otherwise closing saves the geometry and runs the quit teardown
            // (`on_app_quit`).
            let view_for_close = view.clone();
            let _ = handle.update(cx, |_, window, cx| {
                window.on_window_should_close(cx, move |window, cx| {
                    let background = view_for_close.read(cx).background_mode;
                    if background {
                        window.minimize_window();
                        return false;
                    }
                    let store = view_for_close.read(cx).store.clone();
                    save_main_window_geometry(store.as_ref(), window);
                    true
                });
            });
        });

    // Application loop finished: make sure no child survives.
    session::teardown_sessions(&state);
    drop(runtime);
}
