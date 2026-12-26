//! Session lifecycle: starting, monitoring, audio fallback, stopping and
//! tearing down scrcpy processes, reporting lifecycle changes through
//! [`EventBus`].

use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use openscrcpy_core::audio::{
    AudioErrorState, audio_fallback_chain, codec_failure_is_terminal, codec_failure_message,
    is_audio_capture_error, is_audio_codec_error,
};
use openscrcpy_core::capabilities::{self, Capabilities};
use openscrcpy_core::config::ScrcpyConfig;
use openscrcpy_core::models::SessionStatusEvent;
use openscrcpy_core::process::create_command;
use openscrcpy_core::session::{
    RetryGate, RetryOrigin, RetryOutcome, SessionEndReason, StopRequest, WindowPositionSamples,
    apply_android_audio_gate, apply_android_desktop_mode_gate, apply_android_mode_gate,
    build_scrcpy_args, bump_session_generation, check_retry_gate, ensure_mode_supported,
    normalize_mic_source, normalize_mirror_audio, resolve_window_pos_to_persist,
    retry_gate_outcome, session_audio_enabled, session_end_payload, session_generation_is_current,
    should_auto_fallback, start_failure_payloads, stop_window_position_samples,
    tracks_window_position, validate_scrcpy_config, wakes_before_screen_off, wants_virtual_mic,
    with_current_generation,
};
use openscrcpy_core::validate;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::{Notify, oneshot};
use tokio::time::timeout;

use crate::binaries::get_binary_path;
use crate::events::AppEvent;
use crate::state::{ScrcpyState, SessionHandle, StoppingSession};
use crate::window;

#[cfg(target_os = "linux")]
use crate::kwin;
#[cfg(target_os = "linux")]
use crate::mic;

/// Maximum automatic retries when scrcpy fails during startup before the
/// server connection is established (for example `ERROR: Server connection
/// failed` on the first attempt after a flaky Wi-Fi attach).
const MAX_STARTUP_RETRIES: u32 = 2;
const STARTUP_RETRY_DELAY: Duration = Duration::from_millis(800);

/// Tracks startup-only failure signals emitted by scrcpy's readers so the
/// monitor can respawn a session without surfacing a transient error to the
/// user.
#[derive(Default)]
struct StartupMonitor {
    connection_failed: AtomicBool,
}

impl StartupMonitor {
    fn observe_line(&self, line: &str) {
        if line.contains("Server connection failed") {
            self.connection_failed.store(true, Ordering::Relaxed);
        }
    }

    fn connection_failed(&self) -> bool {
        self.connection_failed.load(Ordering::Relaxed)
    }
}

/// Runs `action` only while the device is still registered AND the session
/// generation is current. Both locks are held across check and action.
pub fn with_live_session(
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    action: impl FnOnce(),
) -> bool {
    let sessions = state.sessions.lock().unwrap_or_else(|e| e.into_inner());
    if !sessions.contains_key(device) {
        return false;
    }
    let generations = state
        .session_generations
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !session_generation_is_current(&generations, device, generation) {
        return false;
    }
    action();
    true
}

pub fn session_alive(state: &ScrcpyState, device: &str, generation: u64) -> bool {
    with_live_session(state, device, generation, || {})
}

fn with_current_session_generation(
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    action: impl FnOnce(),
) -> bool {
    with_current_generation(&state.session_generations, device, generation, action)
}

pub fn emit_with_session_alive(
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    event: AppEvent,
) -> bool {
    with_live_session(state, device, generation, || {
        state.events.emit(event.clone());
    })
}

fn emit_audio_status(state: &ScrcpyState, device: &str, generation: u64, status: &str) {
    with_current_session_generation(state, device, generation, || {
        state.events.audio_status(device, status);
    });
}

fn status_from_payload(value: serde_json::Value) -> Option<SessionStatusEvent> {
    serde_json::from_value(value).ok()
}

fn emit_window_pos_and_stop(
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    samples: WindowPositionSamples,
    reason: SessionEndReason,
) {
    with_current_session_generation(state, device, generation, || {
        if let Some(last) = samples.last {
            let (x, y) = resolve_window_pos_to_persist(samples.requested, samples.first, last);
            state.events.window_pos(device, x, y);
        }
        if let Some(status) = status_from_payload(session_end_payload(device, reason)) {
            state.events.status(status);
        }
    });
}

fn start_is_cancelled(token: &AtomicBool) -> bool {
    token.load(Ordering::SeqCst)
}

fn emit_start_failure_payloads(state: &ScrcpyState, device: &str, error: &str) {
    for (event_name, payload) in start_failure_payloads(device, error) {
        match event_name {
            "scrcpy-audio-status" => {
                if let Some(status) = payload.get("status").and_then(|v| v.as_str()) {
                    state.events.audio_status(device, status);
                }
            }
            "scrcpy-status" => {
                if let Some(status) = status_from_payload(payload) {
                    state.events.status(status);
                }
            }
            "scrcpy-log" => {
                if let Some(line) = payload.as_str() {
                    state.events.log(line.to_string());
                }
            }
            _ => {}
        }
    }
}

fn log_for_current_generation(
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    message: impl Into<String>,
) {
    let message = message.into();
    with_current_session_generation(state, device, generation, || {
        state.events.log(message);
    });
}

/// Emits the terminal session payloads for a replacement start that was
/// cancelled after the previous session had already been removed/suppressed.
/// Without them the UI stays stuck on "running" with no registry handle left.
fn emit_cancelled_replacement(state: &ScrcpyState, device: &str) {
    let generation = {
        let mut generations = state
            .session_generations
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        bump_session_generation(&mut generations, device)
    };
    with_current_session_generation(state, device, generation, || {
        state.events.audio_status(device, "off");
        if let Some(status) =
            status_from_payload(session_end_payload(device, SessionEndReason::Stopped))
        {
            state.events.status(status);
        }
        state.events.log("[SYSTEM] Session start cancelled.");
    });
}

fn release_starting_device(state: &ScrcpyState, device: &str, token: &Arc<AtomicBool>) {
    let mut starting = state
        .starting_devices
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if starting
        .get(device)
        .is_some_and(|current| Arc::ptr_eq(current, token))
    {
        starting.remove(device);
    }
}

/// Atomically publishes a new session unless stop_scrcpy cancelled the start
/// while it was preparing, or another session is already registered.
fn try_register_session(
    state: &ScrcpyState,
    device: &str,
    token: &Arc<AtomicBool>,
    handle: SessionHandle,
) -> bool {
    let mut starting = state
        .starting_devices
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if start_is_cancelled(token) {
        if starting
            .get(device)
            .is_some_and(|current| Arc::ptr_eq(current, token))
        {
            starting.remove(device);
        }
        return false;
    }
    let mut sessions = state.sessions.lock().unwrap_or_else(|e| e.into_inner());
    if sessions.contains_key(device) {
        if starting
            .get(device)
            .is_some_and(|current| Arc::ptr_eq(current, token))
        {
            starting.remove(device);
        }
        return false;
    }
    sessions.insert(device.to_string(), handle);
    if starting
        .get(device)
        .is_some_and(|current| Arc::ptr_eq(current, token))
    {
        starting.remove(device);
    }
    true
}

/// Marks a pending start for `device` as cancelled (if any), removes the
/// current session handle, and records a stopping marker until the monitor
/// confirms the child stopped.
fn cancel_start_and_take_session(state: &ScrcpyState, device: &str) -> Option<SessionHandle> {
    {
        let mut starting = state
            .starting_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(token) = starting.remove(device) {
            token.store(true, Ordering::SeqCst);
        }
    }
    let mut sessions = state.sessions.lock().unwrap_or_else(|e| e.into_inner());
    let handle = sessions.remove(device);
    if let Some(existing) = &handle {
        let mut stopping = state
            .stopping_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        stopping.insert(
            device.to_string(),
            StoppingSession {
                generation: existing.generation,
                pid: Arc::clone(&existing.pid),
                done: Arc::clone(&existing.done),
            },
        );
    }
    handle
}

fn remove_stopping_if_matches(state: &ScrcpyState, device: &str, generation: u64) {
    let mut stopping = state
        .stopping_devices
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if stopping
        .get(device)
        .is_some_and(|entry| entry.generation == generation)
    {
        stopping.remove(device);
    }
}

/// Waits until the stopping marker for this generation disappears. The
/// completion notification is broadcast by the monitor; registering the
/// `Notified` future with `enable()` before re-checking the marker also closes
/// the race between the marker check and the first poll.
async fn wait_for_stopping_completion(
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    done: &Notify,
    limit: Duration,
) -> bool {
    loop {
        let notified = done.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        let still_same = state
            .stopping_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(device)
            .is_some_and(|entry| entry.generation == generation);
        if !still_same {
            return true;
        }
        if timeout(limit, notified).await.is_err() {
            let still_same = state
                .stopping_devices
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(device)
                .is_some_and(|entry| entry.generation == generation);
            if !still_same {
                return true;
            }
            return false;
        }
    }
}

async fn wait_for_stopping_device(state: &ScrcpyState, device: &str) -> Result<(), String> {
    loop {
        let current = {
            let stopping = state
                .stopping_devices
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            stopping
                .get(device)
                .map(|entry| (entry.generation, Arc::clone(&entry.done)))
        };
        let Some((generation, done)) = current else {
            return Ok(());
        };
        if !wait_for_stopping_completion(
            state,
            device,
            generation,
            done.as_ref(),
            Duration::from_secs(5),
        )
        .await
        {
            return Err("The previous session is still stopping".to_string());
        }
    }
}

#[cfg(test)]
fn stop_request_for(
    track_position: bool,
    pid: u32,
    capture: impl FnOnce(u32) -> Option<(i32, i32)>,
) -> StopRequest {
    let position = if track_position && pid != 0 {
        capture(pid)
    } else {
        None
    };
    StopRequest { position }
}

async fn capture_window_pos_async(pid: u32) -> Option<(i32, i32)> {
    if pid == 0 {
        return None;
    }
    match tokio::time::timeout(
        Duration::from_secs(2),
        tokio::task::spawn_blocking(move || window::try_capture_window_pos(pid)),
    )
    .await
    {
        Ok(Ok(position)) => position,
        _ => None,
    }
}

/// Waits briefly for the target ADB serial to be in `device` state before
/// launching scrcpy. This turns a transient first wireless handoff or an
/// unauthorized prompt into a clear error instead of a cryptic scrcpy exit.
async fn wait_for_adb_device_online(
    adb_exe_path: &str,
    device: &str,
    start_token: &Arc<AtomicBool>,
) -> Result<(), String> {
    let mut last_state: Option<String> = None;
    let mut last_adb_error: Option<String> = None;
    for attempt in 0..12 {
        if start_is_cancelled(start_token) {
            return Err("cancelled".to_string());
        }
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let mut cmd = create_command(adb_exe_path);
        cmd.arg("devices").arg("-l");
        match openscrcpy_core::process::output_with_timeout(cmd, Duration::from_secs(2)).await {
            Ok(output) if output.status.success() => {
                let list = openscrcpy_core::adb::parse_adb_devices(&String::from_utf8_lossy(
                    &output.stdout,
                ));
                if list.devices.iter().any(|serial| serial == device) {
                    return Ok(());
                }
                if let Some(unavailable) = list
                    .unavailable
                    .iter()
                    .find(|unavailable| unavailable.serial == device)
                {
                    if unavailable.state == "unauthorized" {
                        return Err(format!(
                            "Device {device} is unauthorized; unlock the phone and accept the USB debugging prompt."
                        ));
                    }
                    last_state = Some(unavailable.state.clone());
                }
            }
            Ok(output) => {
                last_adb_error = Some(format!("adb devices exited with {}", output.status));
            }
            Err(error) => {
                let fatal = error.contains("No such file") || error.contains("Permission denied");
                last_adb_error = Some(error);
                if fatal {
                    break;
                }
            }
        }
    }
    Err(match (last_state, last_adb_error) {
        (Some(state), _) => {
            format!("Device {device} is not ready (state: {state}). Reconnect ADB and try again.")
        }
        (None, Some(error)) => {
            format!("Device {device} is not connected and ADB could not be queried: {error}.")
        }
        (None, None) => format!("Device {device} is not connected. Reconnect ADB and try again."),
    })
}

fn retry_gate(
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    stop_rx: &mut oneshot::Receiver<StopRequest>,
) -> RetryGate {
    let current = {
        let generations = state
            .session_generations
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        session_generation_is_current(&generations, device, generation)
    };
    check_retry_gate(current, stop_rx)
}

struct SpawnStreams {
    child: tokio::process::Child,
    audio_state: AudioErrorState,
    startup: Arc<StartupMonitor>,
    readers: Vec<tokio::task::JoinHandle<()>>,
}

#[allow(clippy::too_many_arguments)]
async fn spawn_scrcpy_streams(
    state: &Arc<ScrcpyState>,
    device: &str,
    generation: u64,
    exe_path: &str,
    adb_exe_path: &str,
    server_path: Option<&str>,
    args: &[String],
    vsync: bool,
    pulse_sink: Option<&str>,
) -> Result<SpawnStreams, String> {
    log_for_current_generation(
        state,
        device,
        generation,
        format!("> scrcpy {}", args.join(" ")),
    );
    let mut command = create_command(exe_path);
    command.args(args);
    command.env("ADB", adb_exe_path);
    #[cfg(target_os = "linux")]
    {
        command.env("SDL_APP_ID", "openscrcpy");
        command.env("SDL_VIDEO_WAYLAND_WMCLASS", "openscrcpy");
        command.env("SDL_VIDEO_X11_WMCLASS", "openscrcpy");
    }
    command.env("SDL_APP_NAME", "OpenScrcpy");
    if let Some(sink) = pulse_sink {
        command.env("PULSE_SINK", sink);
    }
    if let Some(sp) = server_path
        && Path::new(sp).exists()
    {
        command.env("SCRCPY_SERVER_PATH", sp);
    }
    command.env("SDL_RENDER_VSYNC", if vsync { "1" } else { "0" });
    command
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("Failed to capture stdout")?;
    let stderr = child.stderr.take().ok_or("Failed to capture stderr")?;
    let audio_state = AudioErrorState::default();
    let startup = Arc::new(StartupMonitor::default());
    let readers = vec![
        spawn_log_reader(
            stdout,
            Arc::clone(state),
            device.to_string(),
            generation,
            None,
            Arc::clone(&startup),
        ),
        spawn_log_reader(
            stderr,
            Arc::clone(state),
            device.to_string(),
            generation,
            Some(audio_state.clone()),
            Arc::clone(&startup),
        ),
    ];
    Ok(SpawnStreams {
        child,
        audio_state,
        startup,
        readers,
    })
}

/// Buffers scrcpy's output for 100 ms so a burst of lines reaches the GUI as
/// one log event. Reads bounded chunks, decodes lossily (invalid UTF-8 cannot
/// stop error classification) and caps both line and buffer sizes.
fn spawn_log_reader<R>(
    mut reader: R,
    state: Arc<ScrcpyState>,
    device: String,
    generation: u64,
    audio_state: Option<AudioErrorState>,
    startup: Arc<StartupMonitor>,
) -> tokio::task::JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    const MAX_LINE_BYTES: usize = 16 * 1024;
    const MAX_BUFFERED_LINES: usize = 200;
    const MAX_BUFFERED_BYTES: usize = 256 * 1024;
    tokio::spawn(async move {
        let mut buffer = Vec::new();
        let mut buffered_bytes = 0usize;
        let mut pending = Vec::new();
        let mut interval = tokio::time::interval(Duration::from_millis(100));
        let mut read_buf = [0u8; 4096];
        let flush = |buffer: &mut Vec<String>, buffered_bytes: &mut usize| {
            if buffer.is_empty() {
                return;
            }
            let text = buffer.join("\n");
            buffer.clear();
            *buffered_bytes = 0;
            with_current_session_generation(&state, &device, generation, || {
                state.events.log(text);
            });
        };
        let process_line = |raw: &[u8], buffer: &mut Vec<String>, buffered_bytes: &mut usize| {
            let line = String::from_utf8_lossy(raw);
            let line = line.trim_end_matches('\r').to_string();
            startup.observe_line(&line);
            if let Some(audio_state) = &audio_state {
                if is_audio_capture_error(&line) {
                    audio_state.note_capture();
                } else if is_audio_codec_error(&line) {
                    audio_state.note_codec();
                }
            }
            if let Some(filtered) = openscrcpy_core::logs::filter_scrcpy_output_line(&line) {
                if buffer.len() >= MAX_BUFFERED_LINES
                    || buffered_bytes.saturating_add(filtered.len()) > MAX_BUFFERED_BYTES
                {
                    flush(buffer, buffered_bytes);
                }
                *buffered_bytes += filtered.len();
                buffer.push(filtered);
            }
        };
        loop {
            tokio::select! {
                read = reader.read(&mut read_buf) => {
                    match read {
                        Ok(0) => {
                            if !pending.is_empty() {
                                process_line(&pending, &mut buffer, &mut buffered_bytes);
                                pending.clear();
                            }
                            flush(&mut buffer, &mut buffered_bytes);
                            break;
                        }
                        Ok(read) => {
                            pending.extend_from_slice(&read_buf[..read]);
                            loop {
                                let Some(pos) = pending.iter().position(|&b| b == b'\n') else {
                                    if pending.len() > MAX_LINE_BYTES {
                                        let chunk: Vec<u8> = pending.drain(..MAX_LINE_BYTES).collect();
                                        process_line(&chunk, &mut buffer, &mut buffered_bytes);
                                    }
                                    break;
                                };
                                let line: Vec<u8> = pending.drain(..=pos).collect();
                                let line = &line[..line.len().saturating_sub(1)];
                                let line = if line.len() > MAX_LINE_BYTES {
                                    &line[..MAX_LINE_BYTES]
                                } else {
                                    line
                                };
                                process_line(line, &mut buffer, &mut buffered_bytes);
                            }
                        }
                        Err(_) => {
                            if !pending.is_empty() {
                                process_line(&pending, &mut buffer, &mut buffered_bytes);
                            }
                            flush(&mut buffer, &mut buffered_bytes);
                            break;
                        }
                    }
                }
                _ = interval.tick() => flush(&mut buffer, &mut buffered_bytes),
            }
        }
    })
}

struct SessionRuntime {
    child: tokio::process::Child,
    audio_state: AudioErrorState,
    startup: Arc<StartupMonitor>,
    readers: Vec<tokio::task::JoinHandle<()>>,
    window_samples: Arc<std::sync::Mutex<WindowPositionSamples>>,
    startup_retries: u32,
    pid: Arc<AtomicU32>,
    #[cfg(target_os = "linux")]
    tracked_pid: Option<u32>,
    first_window_pos: Option<(i32, i32)>,
    last_window_pos: Option<(i32, i32)>,
    chain_index: usize,
    capture_reported: bool,
    codec_terminal_reported: bool,
}

struct RetryContext<'a> {
    state: &'a Arc<ScrcpyState>,
    device: &'a str,
    exe_path: &'a str,
    adb_exe_path: &'a str,
    server_path: Option<&'a str>,
    config: &'a ScrcpyConfig,
    video_dir: &'a Option<String>,
    pulse_sink: Option<&'a str>,
    capabilities: Arc<Capabilities>,
    generation: u64,
    #[cfg(target_os = "linux")]
    track_position: bool,
}

async fn respawn_session_child(
    runtime: &mut SessionRuntime,
    ctx: &RetryContext<'_>,
    new_args: &[String],
    stop_rx: &mut oneshot::Receiver<StopRequest>,
) -> Result<(), RetryOutcome> {
    if let Some(outcome) =
        retry_gate_outcome(retry_gate(ctx.state, ctx.device, ctx.generation, stop_rx))
    {
        return Err(outcome);
    }

    #[cfg(target_os = "linux")]
    let old_pid = runtime.tracked_pid.unwrap_or(0);

    let spawned = spawn_scrcpy_streams(
        ctx.state,
        ctx.device,
        ctx.generation,
        ctx.exe_path,
        ctx.adb_exe_path,
        ctx.server_path,
        new_args,
        ctx.config.vsync.unwrap_or(true),
        ctx.pulse_sink,
    )
    .await;
    let SpawnStreams {
        child: mut new_child,
        audio_state: new_state,
        startup: new_startup,
        readers: mut new_readers,
    } = match spawned {
        Ok(spawned) => spawned,
        Err(error) => {
            return Err(
                match retry_gate(ctx.state, ctx.device, ctx.generation, stop_rx) {
                    RetryGate::Proceed => RetryOutcome::Failed(error),
                    RetryGate::Stale => RetryOutcome::Stale,
                    RetryGate::Stop(position) => RetryOutcome::StopRequested(position),
                },
            );
        }
    };

    if let Some(outcome) =
        retry_gate_outcome(retry_gate(ctx.state, ctx.device, ctx.generation, stop_rx))
    {
        let _ = window::terminate_child(&mut new_child, Duration::from_secs(2)).await;
        for reader in new_readers.drain(..) {
            reader.abort();
        }
        return Err(outcome);
    }

    for reader in runtime.readers.drain(..) {
        reader.abort();
    }
    runtime.readers = new_readers;
    let new_pid = new_child.id().unwrap_or(0);
    #[cfg(target_os = "linux")]
    if ctx.track_position {
        if old_pid != 0 {
            drop(tokio::task::spawn_blocking(move || {
                kwin::stop_tracking(old_pid)
            }));
        }
        if new_pid != 0 {
            kwin::track_window(new_pid, ctx.config.window_x.zip(ctx.config.window_y));
            runtime.tracked_pid = Some(new_pid);
        } else {
            runtime.tracked_pid = None;
        }
    }
    runtime.child = new_child;
    runtime.pid.store(new_pid, Ordering::Relaxed);
    runtime.audio_state = new_state;
    runtime.startup = new_startup;
    runtime.first_window_pos = None;
    runtime.last_window_pos = None;
    runtime.capture_reported = false;
    runtime.codec_terminal_reported = false;
    Ok(())
}

async fn retry_audio_codec(
    runtime: &mut SessionRuntime,
    ctx: &RetryContext<'_>,
    origin: RetryOrigin,
    next_codec: &'static str,
    stop_rx: &mut oneshot::Receiver<StopRequest>,
) -> RetryOutcome {
    if let Some(outcome) =
        retry_gate_outcome(retry_gate(ctx.state, ctx.device, ctx.generation, stop_rx))
    {
        return outcome;
    }

    log_for_current_generation(
        ctx.state,
        ctx.device,
        ctx.generation,
        format!(
            "[SYSTEM] Default audio codec failed, retrying with {}...",
            next_codec.to_uppercase()
        ),
    );
    emit_audio_status(ctx.state, ctx.device, ctx.generation, "warning");

    if matches!(origin, RetryOrigin::Running) {
        tokio::select! {
            biased;
            request = &mut *stop_rx => {
                let position = match request {
                    Ok(request) => request.position,
                    Err(_) => None,
                };
                return RetryOutcome::StopRequested(position);
            }
            _ = window::terminate_child(&mut runtime.child, Duration::from_secs(2)) => {}
        }
        runtime.pid.store(0, Ordering::Relaxed);
    }

    let new_args = build_scrcpy_args(ctx.config, ctx.video_dir.clone(), Some(next_codec));
    let (new_args, _) = capabilities::filter_args(new_args, &ctx.capabilities);

    match respawn_session_child(runtime, ctx, &new_args, stop_rx).await {
        Ok(()) => {
            runtime.chain_index += 1;
            emit_audio_status(ctx.state, ctx.device, ctx.generation, "ok");
            RetryOutcome::Retried
        }
        Err(outcome) => outcome,
    }
}

async fn retry_startup_session(
    runtime: &mut SessionRuntime,
    ctx: &RetryContext<'_>,
    current_codec: Option<&'static str>,
    stop_rx: &mut oneshot::Receiver<StopRequest>,
) -> RetryOutcome {
    if let Some(outcome) =
        retry_gate_outcome(retry_gate(ctx.state, ctx.device, ctx.generation, stop_rx))
    {
        return outcome;
    }
    runtime.startup_retries += 1;
    log_for_current_generation(
        ctx.state,
        ctx.device,
        ctx.generation,
        format!(
            "[SYSTEM] scrcpy could not connect to the device server; retrying ({}/{})...",
            runtime.startup_retries, MAX_STARTUP_RETRIES
        ),
    );
    tokio::select! {
        biased;
        request = &mut *stop_rx => {
            let position = match request {
                Ok(request) => request.position,
                Err(_) => None,
            };
            return RetryOutcome::StopRequested(position);
        }
        _ = tokio::time::sleep(STARTUP_RETRY_DELAY) => {}
    }
    if let Some(outcome) =
        retry_gate_outcome(retry_gate(ctx.state, ctx.device, ctx.generation, stop_rx))
    {
        return outcome;
    }
    let new_args = build_scrcpy_args(ctx.config, ctx.video_dir.clone(), current_codec);
    let (new_args, _) = capabilities::filter_args(new_args, &ctx.capabilities);
    match respawn_session_child(runtime, ctx, &new_args, stop_rx).await {
        Ok(()) => RetryOutcome::Retried,
        Err(outcome) => outcome,
    }
}

async fn stop_session_runtime(
    runtime: &mut SessionRuntime,
    state: &ScrcpyState,
    device: &str,
    generation: u64,
    requested_pos: Option<(i32, i32)>,
    position: Option<(i32, i32)>,
) {
    emit_audio_status(state, device, generation, "off");
    let graceful = window::terminate_child(&mut runtime.child, Duration::from_secs(2)).await;
    runtime.pid.store(0, Ordering::Relaxed);
    let samples = stop_window_position_samples(
        requested_pos,
        runtime.first_window_pos,
        runtime.last_window_pos,
        position,
    );
    emit_window_pos_and_stop(
        state,
        device,
        generation,
        samples,
        SessionEndReason::Stopped,
    );
    let message = format!(
        "[SYSTEM] Session stopped ({}).",
        if graceful { "graceful" } else { "forced" }
    );
    with_current_session_generation(state, device, generation, || {
        state.events.log(message);
    });
}

pub async fn run_scrcpy(state: &Arc<ScrcpyState>, mut config: ScrcpyConfig) -> Result<(), String> {
    validate_scrcpy_config(&config)?;

    // Reserve the device before any await so two concurrent invocations cannot
    // both spawn children, and download_scrcpy can refuse a swap mid-start.
    let start_token = {
        let _swap_guard = state.binary_swap.lock().await;
        let mut starting = state
            .starting_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if starting.contains_key(&config.device) {
            return Err("A session for this device is already starting".to_string());
        }
        let token = Arc::new(AtomicBool::new(false));
        starting.insert(config.device.clone(), token.clone());
        token
    };

    if let Err(error) = wait_for_stopping_device(state, &config.device).await {
        release_starting_device(state, &config.device, &start_token);
        return Err(error);
    }

    let video_dir = Some(state.paths.video_dir.to_string_lossy().to_string());
    let exe_path = get_binary_path("scrcpy", config.scrcpy_path.clone());
    let adb_exe_path = get_binary_path("adb", config.scrcpy_path.clone());

    let device_ready =
        wait_for_adb_device_online(&adb_exe_path, &config.device, &start_token).await;
    if start_is_cancelled(&start_token) {
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }
    if let Err(error) = device_ready {
        release_starting_device(state, &config.device, &start_token);
        return Err(error);
    }

    let capabilities = capabilities::detect(&exe_path).await;
    if start_is_cancelled(&start_token) {
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }

    let needs_android_sdk = !config.device.is_empty()
        && (session_audio_enabled(&config)
            || matches!(config.session_mode.as_str(), "camera" | "desktop" | "mic"));
    let android_sdk = if needs_android_sdk {
        window::detect_android_sdk(&adb_exe_path, &config.device).await
    } else {
        None
    };
    if start_is_cancelled(&start_token) {
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }
    if let Err(error) = apply_android_mode_gate(&config, android_sdk) {
        release_starting_device(state, &config.device, &start_token);
        return Err(error);
    }
    if let Some(message) = apply_android_desktop_mode_gate(&mut config, android_sdk) {
        state.events.log(message);
    }
    match apply_android_audio_gate(&mut config, android_sdk) {
        Ok(Some(message)) => state.events.log(message),
        Ok(None) => {}
        Err(error) => {
            release_starting_device(state, &config.device, &start_token);
            return Err(error);
        }
    }
    if let Err(error) = ensure_mode_supported(&config, &capabilities) {
        release_starting_device(state, &config.device, &start_token);
        return Err(error);
    }
    if let Some(message) = normalize_mic_source(&mut config, &capabilities) {
        state.events.log(message);
    }
    if let Some(message) = normalize_mirror_audio(&mut config, &capabilities) {
        state.events.log(message);
    }
    let capabilities = Arc::new(capabilities);

    let mode_label = match config.session_mode.as_str() {
        "camera" => "Camera Mode",
        "desktop" => "Desktop Mode",
        "mic" => "Microphone Bridge",
        _ => "Screen Mirroring",
    };
    state.events.log(format!(
        "[SYSTEM] Starting {} session for {}...",
        mode_label, config.device
    ));
    if config.session_mode == "mic" {
        let source = config.mic_source.as_deref().unwrap_or("").trim();
        let source = if source.is_empty() { "mic" } else { source };
        let source = validate::normalize_mic_source(source);
        state
            .events
            .log(format!("[SYSTEM] Audio-only bridge (source: {}).", source));
    } else {
        let res_label = config
            .res
            .as_ref()
            .map(|r| if r == "0" { "Original" } else { r.as_str() })
            .unwrap_or("Original");
        let bitrate_label = format!("{}Mbps", config.bitrate.unwrap_or(8));
        let fps_label = format!("{}fps", config.fps.unwrap_or(60));
        state.events.log(format!(
            "[SYSTEM] Config: {} @ {}, {}",
            res_label, bitrate_label, fps_label
        ));
        if config.session_mode == "mirror" && session_audio_enabled(&config) {
            let source = config
                .mirror_audio_source
                .as_deref()
                .unwrap_or("output")
                .trim();
            let dup = source == "playback" && config.audio_dup.unwrap_or(false);
            state.events.log(format!(
                "[SYSTEM] Audio source: {}{}.",
                source,
                if dup { " (kept on device)" } else { "" }
            ));
        }
    }
    if config.record.unwrap_or(false) {
        let path = config
            .record_path
            .as_ref()
            .map(|p| if p.is_empty() { "Videos" } else { p.as_str() })
            .unwrap_or("Videos");
        state
            .events
            .log(format!("[SYSTEM] Recording enabled -> output to {}", path));
    }

    let server_path = if !exe_path.is_empty() && exe_path != "scrcpy" {
        Path::new(&exe_path)
            .parent()
            .map(|p| p.join("scrcpy-server").to_string_lossy().to_string())
    } else {
        None
    };
    state.events.log(format!(
        "[SYSTEM] Binaries: scrcpy={} | adb={}",
        exe_path, adb_exe_path
    ));

    if start_is_cancelled(&start_token) {
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }

    let requested_for_position: Option<(i32, i32)> = match (config.window_x, config.window_y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    let existing_to_replace = {
        let mut sessions = state.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let existing = sessions.remove(&config.device);
        if let Some(handle) = &existing {
            // Keep canonical lock order (sessions -> generations ->
            // stopping_devices) so the old monitor never observes its
            // superseded generation as current between removal and bump.
            let mut generations = state
                .session_generations
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            bump_session_generation(&mut generations, &config.device);
            let mut stopping = state
                .stopping_devices
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            stopping.insert(
                config.device.clone(),
                StoppingSession {
                    generation: handle.generation,
                    pid: Arc::clone(&handle.pid),
                    done: Arc::clone(&handle.done),
                },
            );
        }
        existing
    };
    let replacement_pending = existing_to_replace.is_some();
    if let Some(existing) = existing_to_replace {
        state
            .events
            .log("[SYSTEM] Replacing the previous session for this device.");
        let pid = existing.pid.load(Ordering::Relaxed);
        let captured_position = if existing.track_position && pid != 0 {
            capture_window_pos_async(pid).await
        } else {
            None
        };
        let samples = *existing
            .window_samples
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let stop_request = StopRequest {
            position: captured_position.or(samples.last),
        };
        let _ = existing.stop.send(stop_request);
        if !wait_for_stopping_completion(
            state,
            &config.device,
            existing.generation,
            existing.done.as_ref(),
            Duration::from_secs(5),
        )
        .await
        {
            // Never kill by cached PID; the monitor owns the child and
            // `kill_on_drop` terminates it if the runtime shuts down.
            let error = "The previous session did not stop in time; refusing to start a duplicate."
                .to_string();
            emit_start_failure_payloads(state, &config.device, &error);
            release_starting_device(state, &config.device, &start_token);
            return Err(error);
        }
        remove_stopping_if_matches(state, &config.device, existing.generation);
        // The old generation was superseded before the stop request, so its
        // final status/window event is intentionally suppressed. Persist the
        // fresh position (or the last known sample) with decoration correction.
        if let Some(pos) = captured_position.or(samples.last) {
            let (x, y) = resolve_window_pos_to_persist(requested_for_position, samples.first, pos);
            state.events.window_pos(&config.device, x, y);
        }
    }

    if start_is_cancelled(&start_token) {
        if replacement_pending {
            emit_cancelled_replacement(state, &config.device);
        }
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }

    let session_generation = {
        let mut generations = state
            .session_generations
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        bump_session_generation(&mut generations, &config.device)
    };

    if wakes_before_screen_off(&config) {
        window::wake_display_before_screen_off(&state.events, &adb_exe_path, &config.device).await;
    }
    if start_is_cancelled(&start_token) {
        if replacement_pending {
            emit_cancelled_replacement(state, &config.device);
        }
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }

    let audio_enabled = session_audio_enabled(&config);
    let wants_virtual_mic = wants_virtual_mic(&config);

    #[cfg(target_os = "linux")]
    let (pulse_sink, uses_mic_sink, uses_mic_default_source): (Option<String>, bool, bool) =
        if wants_virtual_mic {
            let _sink_guard = state.mic_sink_lock.lock().await;
            if state.mic_sink_users.load(Ordering::Relaxed) == 0 {
                mic::unload_mic_sink(&state.events).await;
            }
            let denoise = config.session_mode == "mic" && config.mic_denoise.unwrap_or(false);
            if mic::ensure_mic_sink(state, denoise).await {
                openscrcpy_core::session::reserve_mic_sink_user(&state.mic_sink_users);
                let uses_default = config.session_mode == "mic"
                    && config.mic_set_default_source.unwrap_or(false)
                    && mic::ensure_default_mic_source(state).await;
                (Some("openscrcpy_mic".to_string()), true, uses_default)
            } else {
                (None, false, false)
            }
        } else {
            (None, false, false)
        };

    #[cfg(not(target_os = "linux"))]
    let pulse_sink: Option<String> = {
        if wants_virtual_mic {
            state.events.log(
                "[MIC] Virtual-microphone routing requires Linux; audio goes to the default output.",
            );
        }
        None
    };

    if start_is_cancelled(&start_token) {
        #[cfg(target_os = "linux")]
        if uses_mic_default_source {
            mic::release_default_mic_source(state).await;
        }
        #[cfg(target_os = "linux")]
        if uses_mic_sink {
            mic::release_mic_sink(state).await;
        }
        if replacement_pending {
            emit_cancelled_replacement(state, &config.device);
        }
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }

    let (initial_args, skipped) = capabilities::filter_args(
        build_scrcpy_args(&config, video_dir.clone(), None),
        &capabilities,
    );
    if let Some(message) = capabilities::skipped_message(&capabilities, &skipped) {
        state.events.log(message);
    }

    let spawned = spawn_scrcpy_streams(
        state,
        &config.device,
        session_generation,
        &exe_path,
        &adb_exe_path,
        server_path.as_deref(),
        &initial_args,
        config.vsync.unwrap_or(true),
        pulse_sink.as_deref(),
    )
    .await;
    let SpawnStreams {
        mut child,
        audio_state,
        startup,
        readers,
    } = match spawned {
        Ok(spawned) => spawned,
        Err(error) => {
            #[cfg(target_os = "linux")]
            if uses_mic_default_source {
                mic::release_default_mic_source(state).await;
            }
            #[cfg(target_os = "linux")]
            if uses_mic_sink {
                mic::release_mic_sink(state).await;
            }
            if start_is_cancelled(&start_token) {
                if replacement_pending {
                    emit_cancelled_replacement(state, &config.device);
                }
                release_starting_device(state, &config.device, &start_token);
                return Ok(());
            }
            with_current_session_generation(state, &config.device, session_generation, || {
                emit_start_failure_payloads(state, &config.device, &error);
            });
            release_starting_device(state, &config.device, &start_token);
            return Err(error);
        }
    };

    let should_auto_fallback = should_auto_fallback(&config);
    let fallback_chain: &'static [&'static str] = audio_fallback_chain(&config.session_mode);
    let initial_scrcpy_pid = child.id().unwrap_or(0);
    let track_position = tracks_window_position(&config);
    let session_pid = Arc::new(AtomicU32::new(initial_scrcpy_pid));
    let session_done = Arc::new(Notify::new());
    let window_samples = Arc::new(std::sync::Mutex::new(WindowPositionSamples::default()));
    let (stop_tx, stop_rx) = oneshot::channel();
    let handle = SessionHandle {
        generation: session_generation,
        track_position,
        pid: session_pid.clone(),
        stop: stop_tx,
        done: session_done.clone(),
        window_samples: Arc::clone(&window_samples),
    };
    if !try_register_session(state, &config.device, &start_token, handle) {
        let cancelled = start_is_cancelled(&start_token);
        let _ = window::terminate_child(&mut child, Duration::from_secs(2)).await;
        #[cfg(target_os = "linux")]
        if uses_mic_default_source {
            mic::release_default_mic_source(state).await;
        }
        #[cfg(target_os = "linux")]
        if uses_mic_sink {
            mic::release_mic_sink(state).await;
        }
        if replacement_pending && cancelled {
            emit_cancelled_replacement(state, &config.device);
        } else if cancelled {
            log_for_current_generation(
                state,
                &config.device,
                session_generation,
                "[SYSTEM] Session start cancelled.",
            );
        }
        release_starting_device(state, &config.device, &start_token);
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if track_position {
        kwin::track_window(initial_scrcpy_pid, config.window_x.zip(config.window_y));
    }
    with_current_session_generation(state, &config.device, session_generation, || {
        state.events.status(SessionStatusEvent {
            device: Some(config.device.clone()),
            running: Some(true),
            ..SessionStatusEvent::default()
        });
        state
            .events
            .audio_status(&config.device, if audio_enabled { "ok" } else { "off" });
    });

    #[cfg(target_os = "linux")]
    if uses_mic_sink {
        mic::spawn_mic_route_watcher(
            Arc::clone(state),
            config.device.clone(),
            session_pid.clone(),
            session_generation,
            if config.session_mode == "camera" {
                Duration::from_secs(5)
            } else {
                Duration::from_secs(2)
            },
            config.session_mode == "mic",
        );
        if config.session_mode == "mic" {
            mic::spawn_mic_level_meter(
                Arc::clone(state),
                config.device.clone(),
                session_generation,
            );
        }
    }
    let device_mon = config.device.clone();
    let video_dir_mon = video_dir;
    let exe_path_mon = exe_path;
    let adb_exe_path_mon = adb_exe_path;
    let server_path_mon = server_path;
    let config_mon = config.clone();
    let pulse_sink_mon = pulse_sink;
    let capabilities_mon = Arc::clone(&capabilities);
    let state_mon = Arc::clone(state);

    let requested_pos: Option<(i32, i32)> = match (config_mon.window_x, config_mon.window_y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };

    tokio::spawn(async move {
        let mut runtime = SessionRuntime {
            child,
            audio_state,
            startup,
            readers,
            startup_retries: 0,
            pid: session_pid.clone(),
            window_samples: Arc::clone(&window_samples),
            #[cfg(target_os = "linux")]
            tracked_pid: (track_position && initial_scrcpy_pid != 0).then_some(initial_scrcpy_pid),
            first_window_pos: None,
            last_window_pos: None,
            chain_index: 0,
            capture_reported: false,
            codec_terminal_reported: false,
        };
        let retry_ctx = RetryContext {
            state: &state_mon,
            device: &device_mon,
            exe_path: &exe_path_mon,
            adb_exe_path: &adb_exe_path_mon,
            server_path: server_path_mon.as_deref(),
            config: &config_mon,
            video_dir: &video_dir_mon,
            pulse_sink: pulse_sink_mon.as_deref(),
            capabilities: capabilities_mon,
            generation: session_generation,
            #[cfg(target_os = "linux")]
            track_position,
        };
        let mut stop_rx = stop_rx;

        let capture_message = || {
            if config_mon.require_audio.unwrap_or(false) {
                "[AUDIO] Audio capture failed and \"require audio\" is enabled: the session stops. Unlock the device (Android 11) and use Android 12+; some apps block audio capture."
            } else {
                "[AUDIO] Audio capture failed on the device; video keeps running without sound. Android 11+ is required, unlock the device on Android 11, and some apps block audio capture."
            }
        };

        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(2000)) => {}
                request = &mut stop_rx => {
                    let position = match request {
                        Ok(request) => request.position,
                        Err(_) => None,
                    };
                    stop_session_runtime(
                        &mut runtime,
                        &state_mon,
                        &device_mon,
                        session_generation,
                        requested_pos,
                        position,
                    )
                    .await;
                    break;
                }
            }

            if runtime.audio_state.capture_failed() {
                if !runtime.capture_reported {
                    runtime.capture_reported = true;
                    log_for_current_generation(
                        &state_mon,
                        &device_mon,
                        session_generation,
                        capture_message().to_string(),
                    );
                    emit_audio_status(
                        &state_mon,
                        &device_mon,
                        session_generation,
                        if config_mon.require_audio.unwrap_or(false) {
                            "error"
                        } else {
                            "warning"
                        },
                    );
                }
            } else if runtime.audio_state.codec_failed() {
                if !codec_failure_is_terminal(
                    should_auto_fallback,
                    runtime.chain_index,
                    fallback_chain,
                ) {
                    let next_codec = fallback_chain[runtime.chain_index];
                    match retry_audio_codec(
                        &mut runtime,
                        &retry_ctx,
                        RetryOrigin::Running,
                        next_codec,
                        &mut stop_rx,
                    )
                    .await
                    {
                        RetryOutcome::Retried => continue,
                        RetryOutcome::Stale => {
                            let _ =
                                window::terminate_child(&mut runtime.child, Duration::from_secs(2))
                                    .await;
                            break;
                        }
                        RetryOutcome::StopRequested(position) => {
                            stop_session_runtime(
                                &mut runtime,
                                &state_mon,
                                &device_mon,
                                session_generation,
                                requested_pos,
                                position,
                            )
                            .await;
                            break;
                        }
                        RetryOutcome::Failed(error) => {
                            log_for_current_generation(
                                &state_mon,
                                &device_mon,
                                session_generation,
                                format!("[SYSTEM] Failed to spawn audio retry: {}", error),
                            );
                            emit_audio_status(&state_mon, &device_mon, session_generation, "error");
                            emit_window_pos_and_stop(
                                &state_mon,
                                &device_mon,
                                session_generation,
                                WindowPositionSamples {
                                    requested: requested_pos,
                                    first: runtime.first_window_pos,
                                    last: runtime.last_window_pos,
                                },
                                SessionEndReason::Error,
                            );
                            break;
                        }
                    }
                } else if !runtime.codec_terminal_reported {
                    runtime.codec_terminal_reported = true;
                    state_mon.events.log(
                        codec_failure_message(should_auto_fallback, &config_mon.session_mode)
                            .to_string(),
                    );
                    emit_audio_status(&state_mon, &device_mon, session_generation, "error");
                }
            }

            if track_position
                && let Some(pid) = runtime.child.id()
                && let Some(pos) = capture_window_pos_async(pid).await
            {
                if runtime.first_window_pos.is_none() {
                    runtime.first_window_pos = Some(pos);
                    if let Ok(mut samples) = runtime.window_samples.lock() {
                        samples.first = Some(pos);
                    }
                }
                runtime.last_window_pos = Some(pos);
                if let Ok(mut samples) = runtime.window_samples.lock() {
                    samples.last = Some(pos);
                }
            }

            let outcome = match runtime.child.try_wait() {
                Ok(Some(status)) => {
                    runtime.pid.store(0, Ordering::Relaxed);
                    AttemptOutcome::Exited {
                        description: status.to_string(),
                        success: status.success(),
                    }
                }
                Ok(None) => continue,
                Err(error) => {
                    runtime.pid.store(0, Ordering::Relaxed);
                    AttemptOutcome::WaitError(error.to_string())
                }
            };

            match outcome {
                AttemptOutcome::WaitError(error) => {
                    let _ =
                        window::terminate_child(&mut runtime.child, Duration::from_secs(2)).await;
                    for reader in runtime.readers.drain(..) {
                        reader.abort();
                    }
                    log_for_current_generation(
                        &state_mon,
                        &device_mon,
                        session_generation,
                        format!("[SYSTEM] Error waiting for scrcpy: {}", error),
                    );
                    emit_audio_status(&state_mon, &device_mon, session_generation, "off");
                    emit_window_pos_and_stop(
                        &state_mon,
                        &device_mon,
                        session_generation,
                        WindowPositionSamples {
                            requested: requested_pos,
                            first: runtime.first_window_pos,
                            last: runtime.last_window_pos,
                        },
                        SessionEndReason::Error,
                    );
                    break;
                }
                AttemptOutcome::Exited {
                    description,
                    success,
                } => {
                    for reader in runtime.readers.drain(..) {
                        let mut reader = reader;
                        if timeout(Duration::from_millis(500), &mut reader)
                            .await
                            .is_err()
                        {
                            reader.abort();
                        }
                    }
                    match stop_rx.try_recv() {
                        Ok(request) => {
                            stop_session_runtime(
                                &mut runtime,
                                &state_mon,
                                &device_mon,
                                session_generation,
                                requested_pos,
                                request.position,
                            )
                            .await;
                            break;
                        }
                        Err(oneshot::error::TryRecvError::Closed) => {
                            stop_session_runtime(
                                &mut runtime,
                                &state_mon,
                                &device_mon,
                                session_generation,
                                requested_pos,
                                None,
                            )
                            .await;
                            break;
                        }
                        Err(oneshot::error::TryRecvError::Empty) => {}
                    }

                    let capture_failed = runtime.audio_state.capture_failed();
                    let codec_failed = runtime.audio_state.codec_failed();
                    let retryable_startup_failure = !capture_failed
                        && !codec_failed
                        && runtime.startup.connection_failed()
                        && runtime.startup_retries < MAX_STARTUP_RETRIES;

                    if retryable_startup_failure {
                        // Preserve a codec already selected by audio fallback;
                        // only a fresh startup uses the automatic codec.
                        let current_codec = runtime
                            .chain_index
                            .checked_sub(1)
                            .and_then(|index| fallback_chain.get(index).copied());
                        match retry_startup_session(
                            &mut runtime,
                            &retry_ctx,
                            current_codec,
                            &mut stop_rx,
                        )
                        .await
                        {
                            RetryOutcome::Retried => continue,
                            RetryOutcome::Stale => {
                                let _ = window::terminate_child(
                                    &mut runtime.child,
                                    Duration::from_secs(2),
                                )
                                .await;
                                break;
                            }
                            RetryOutcome::StopRequested(position) => {
                                stop_session_runtime(
                                    &mut runtime,
                                    &state_mon,
                                    &device_mon,
                                    session_generation,
                                    requested_pos,
                                    position,
                                )
                                .await;
                                break;
                            }
                            RetryOutcome::Failed(error) => {
                                log_for_current_generation(
                                    &state_mon,
                                    &device_mon,
                                    session_generation,
                                    format!("[SYSTEM] Failed to restart scrcpy: {}", error),
                                );
                                emit_audio_status(
                                    &state_mon,
                                    &device_mon,
                                    session_generation,
                                    "error",
                                );
                                emit_window_pos_and_stop(
                                    &state_mon,
                                    &device_mon,
                                    session_generation,
                                    WindowPositionSamples {
                                        requested: requested_pos,
                                        first: runtime.first_window_pos,
                                        last: runtime.last_window_pos,
                                    },
                                    SessionEndReason::Error,
                                );
                                break;
                            }
                        }
                    }

                    log_for_current_generation(
                        &state_mon,
                        &device_mon,
                        session_generation,
                        format!(
                            "[SYSTEM] Scrcpy process exited with status: {}",
                            description
                        ),
                    );
                    if !capture_failed && !codec_failed && runtime.startup.connection_failed() {
                        log_for_current_generation(
                            &state_mon,
                            &device_mon,
                            session_generation,
                            format!(
                                "[SYSTEM] scrcpy could not connect to the device server after {} attempts.",
                                runtime.startup_retries + 1
                            ),
                        );
                    }

                    if capture_failed {
                        if !runtime.capture_reported {
                            log_for_current_generation(
                                &state_mon,
                                &device_mon,
                                session_generation,
                                capture_message().to_string(),
                            );
                        }
                        emit_audio_status(
                            &state_mon,
                            &device_mon,
                            session_generation,
                            if config_mon.require_audio.unwrap_or(false) {
                                "error"
                            } else {
                                "warning"
                            },
                        );
                        emit_window_pos_and_stop(
                            &state_mon,
                            &device_mon,
                            session_generation,
                            WindowPositionSamples {
                                requested: requested_pos,
                                first: runtime.first_window_pos,
                                last: runtime.last_window_pos,
                            },
                            SessionEndReason::Error,
                        );
                        break;
                    }

                    if codec_failed {
                        if !codec_failure_is_terminal(
                            should_auto_fallback,
                            runtime.chain_index,
                            fallback_chain,
                        ) {
                            let next_codec = fallback_chain[runtime.chain_index];
                            match retry_audio_codec(
                                &mut runtime,
                                &retry_ctx,
                                RetryOrigin::Exited,
                                next_codec,
                                &mut stop_rx,
                            )
                            .await
                            {
                                RetryOutcome::Retried => continue,
                                RetryOutcome::Stale => {
                                    let _ = window::terminate_child(
                                        &mut runtime.child,
                                        Duration::from_secs(2),
                                    )
                                    .await;
                                    break;
                                }
                                RetryOutcome::StopRequested(position) => {
                                    stop_session_runtime(
                                        &mut runtime,
                                        &state_mon,
                                        &device_mon,
                                        session_generation,
                                        requested_pos,
                                        position,
                                    )
                                    .await;
                                    break;
                                }
                                RetryOutcome::Failed(error) => {
                                    log_for_current_generation(
                                        &state_mon,
                                        &device_mon,
                                        session_generation,
                                        format!("[SYSTEM] Failed to spawn audio retry: {}", error),
                                    );
                                    emit_audio_status(
                                        &state_mon,
                                        &device_mon,
                                        session_generation,
                                        "error",
                                    );
                                    emit_window_pos_and_stop(
                                        &state_mon,
                                        &device_mon,
                                        session_generation,
                                        WindowPositionSamples {
                                            requested: requested_pos,
                                            first: runtime.first_window_pos,
                                            last: runtime.last_window_pos,
                                        },
                                        SessionEndReason::Error,
                                    );
                                    break;
                                }
                            }
                        }

                        if !runtime.codec_terminal_reported {
                            log_for_current_generation(
                                &state_mon,
                                &device_mon,
                                session_generation,
                                codec_failure_message(
                                    should_auto_fallback,
                                    &config_mon.session_mode,
                                )
                                .to_string(),
                            );
                        }
                        emit_audio_status(&state_mon, &device_mon, session_generation, "error");
                    } else {
                        emit_audio_status(&state_mon, &device_mon, session_generation, "off");
                    }
                    let reason = if codec_failed {
                        SessionEndReason::Error
                    } else {
                        SessionEndReason::Exited { success }
                    };
                    emit_window_pos_and_stop(
                        &state_mon,
                        &device_mon,
                        session_generation,
                        WindowPositionSamples {
                            requested: requested_pos,
                            first: runtime.first_window_pos,
                            last: runtime.last_window_pos,
                        },
                        reason,
                    );
                    break;
                }
            }
        }

        {
            let mut sessions = state_mon.sessions.lock().unwrap_or_else(|e| e.into_inner());
            if sessions.get(&device_mon).map(|s| s.generation) == Some(session_generation) {
                sessions.remove(&device_mon);
            }
        }
        for reader in runtime.readers.drain(..) {
            reader.abort();
        }
        let _final_pid = runtime.pid.swap(0, Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        let final_tracked_pid = runtime.tracked_pid.take();
        remove_stopping_if_matches(&state_mon, &device_mon, session_generation);
        // Broadcast: stop_scrcpy, a pending restart and a replacement can all
        // wait for the same stopping marker. Release the marker before slow
        // audio cleanup so a slow PulseAudio/PipeWire daemon cannot turn a
        // stopped process into a false stop/replacement timeout.
        session_done.notify_waiters();
        #[cfg(target_os = "linux")]
        if let Some(pid) = final_tracked_pid {
            drop(tokio::task::spawn_blocking(move || {
                kwin::stop_tracking(pid);
            }));
        }
        #[cfg(target_os = "linux")]
        if uses_mic_default_source || uses_mic_sink {
            let cleanup_state = Arc::clone(&state_mon);
            tokio::spawn(async move {
                if uses_mic_default_source {
                    mic::release_default_mic_source(&cleanup_state).await;
                }
                if uses_mic_sink {
                    mic::release_mic_sink(&cleanup_state).await;
                }
            });
        }
    });

    Ok(())
}

enum AttemptOutcome {
    Exited { description: String, success: bool },
    WaitError(String),
}

pub async fn stop_scrcpy(state: &ScrcpyState, device: &str) -> Result<(), String> {
    let handle = cancel_start_and_take_session(state, device);
    let Some(handle) = handle else {
        if state
            .stopping_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(device)
        {
            return wait_for_stopping_device(state, device).await;
        }
        return Ok(());
    };
    let generation = handle.generation;
    let SessionHandle {
        pid,
        stop,
        done,
        track_position,
        ..
    } = handle;
    let pid_value = pid.load(Ordering::Relaxed);
    let position = if track_position && pid_value != 0 {
        capture_window_pos_async(pid_value).await
    } else {
        None
    };
    let stop_request = StopRequest { position };
    let _ = stop.send(stop_request);
    if wait_for_stopping_completion(
        state,
        device,
        generation,
        done.as_ref(),
        Duration::from_secs(10),
    )
    .await
    {
        remove_stopping_if_matches(state, device, generation);
        Ok(())
    } else {
        Err("session did not stop within 10s".to_string())
    }
}

/// App exit teardown: kill every registered child and unload the mic sink, so
/// closing the app cannot leave audio or a mirror running in the background.
pub fn teardown_sessions(state: &ScrcpyState) {
    if state.teardown_complete.swap(true, Ordering::SeqCst) {
        return;
    }
    // Cancel any start task still preparing a child before draining active
    // sessions, so it aborts at its next checkpoint instead of registering a
    // new session after teardown.
    {
        let mut starting = state
            .starting_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for token in starting.values() {
            token.store(true, Ordering::SeqCst);
        }
        starting.clear();
    }
    let handles: Vec<SessionHandle> = {
        let mut sessions = state.sessions.lock().unwrap_or_else(|e| e.into_inner());
        sessions.drain().map(|(_, handle)| handle).collect()
    };
    for handle in handles {
        #[cfg(target_os = "linux")]
        {
            let pid = handle.pid.load(Ordering::Relaxed);
            if handle.track_position && pid != 0 {
                // Never let a stuck D-Bus/KWin call block app shutdown.
                let (done, wait) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    kwin::stop_tracking(pid);
                    let _ = done.send(());
                });
                let _ = wait.recv_timeout(Duration::from_secs(1));
            }
        }
        let _ = handle.stop.send(StopRequest { position: None });
        handle.pid.store(0, Ordering::Relaxed);
    }
    // Stopping/replacement markers own children via their monitor tasks;
    // `kill_on_drop` terminates them when the runtime shuts down. Clear the
    // markers so no stale stopping state survives teardown.
    state
        .stopping_devices
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    #[cfg(target_os = "linux")]
    {
        mic::restore_default_source_sync(state);
        mic::teardown_mic_sink(state);
    }
}

/// Test helper constructing an empty session state.
#[cfg(test)]
pub(crate) fn empty_state() -> ScrcpyState {
    ScrcpyState::new(crate::paths::HostPaths::resolve())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn base_config(session_mode: &str) -> ScrcpyConfig {
        ScrcpyConfig {
            device: "device1".to_string(),
            session_mode: session_mode.to_string(),
            ..ScrcpyConfig::default()
        }
    }

    #[test]
    fn cancelling_start_marks_token_and_takes_existing_session_atomically() {
        let state = empty_state();
        let token = Arc::new(AtomicBool::new(false));
        state
            .starting_devices
            .lock()
            .unwrap()
            .insert("device1".to_string(), token.clone());
        let (stop, _rx) = oneshot::channel();
        let handle = SessionHandle {
            generation: 1,
            track_position: false,
            pid: Arc::new(AtomicU32::new(0)),
            stop,
            done: Arc::new(Notify::new()),
            window_samples: Arc::new(std::sync::Mutex::new(WindowPositionSamples::default())),
        };
        state
            .sessions
            .lock()
            .unwrap()
            .insert("device1".to_string(), handle);

        let taken = cancel_start_and_take_session(&state, "device1");
        assert!(taken.is_some());
        assert!(token.load(Ordering::SeqCst));
        assert!(state.sessions.lock().unwrap().get("device1").is_none());
    }

    #[test]
    fn registering_a_cancelled_start_drops_it() {
        let state = empty_state();
        let token = Arc::new(AtomicBool::new(true));
        state
            .starting_devices
            .lock()
            .unwrap()
            .insert("device1".to_string(), token.clone());
        let (stop, _rx) = oneshot::channel();
        let handle = SessionHandle {
            generation: 1,
            track_position: false,
            pid: Arc::new(AtomicU32::new(0)),
            stop,
            done: Arc::new(Notify::new()),
            window_samples: Arc::new(std::sync::Mutex::new(WindowPositionSamples::default())),
        };
        assert!(!try_register_session(&state, "device1", &token, handle));
        assert!(state.sessions.lock().unwrap().get("device1").is_none());
        assert!(
            state
                .starting_devices
                .lock()
                .unwrap()
                .get("device1")
                .is_none()
        );
    }

    #[test]
    fn stop_position_prefers_fresh_capture_and_skips_untracked_sessions() {
        let captured = stop_request_for(true, 42, |_| Some((10, 20)));
        assert_eq!(captured.position, Some((10, 20)));
        let skipped = stop_request_for(false, 42, |_| panic!("must not capture"));
        assert_eq!(skipped.position, None);
        let zero = stop_request_for(true, 0, |_| panic!("must not capture"));
        assert_eq!(zero.position, None);
    }

    #[test]
    fn live_session_requires_registration_and_current_generation() {
        let state = empty_state();
        let mut generations = HashMap::new();
        let generation = bump_session_generation(&mut generations, "device1");
        *state.session_generations.lock().unwrap() = generations;
        assert!(!session_alive(&state, "device1", generation));

        let (stop, _rx) = oneshot::channel();
        state.sessions.lock().unwrap().insert(
            "device1".to_string(),
            SessionHandle {
                generation,
                track_position: false,
                pid: Arc::new(AtomicU32::new(1)),
                stop,
                done: Arc::new(Notify::new()),
                window_samples: Arc::new(std::sync::Mutex::new(WindowPositionSamples::default())),
            },
        );
        assert!(session_alive(&state, "device1", generation));
        assert!(!session_alive(&state, "device1", generation + 1));
    }

    #[tokio::test]
    async fn run_scrcpy_rejects_invalid_config_before_reserving() {
        let state = Arc::new(empty_state());
        let mut config = base_config("mirror");
        config.device = "-s".to_string();
        assert!(run_scrcpy(&state, config).await.is_err());
        assert!(state.starting_devices.lock().unwrap().is_empty());
    }

    #[test]
    fn duplicate_registration_releases_starting_token() {
        let state = empty_state();
        let token = Arc::new(AtomicBool::new(false));
        state
            .starting_devices
            .lock()
            .unwrap()
            .insert("device1".to_string(), token.clone());
        let (stop, _rx) = oneshot::channel();
        state.sessions.lock().unwrap().insert(
            "device1".to_string(),
            SessionHandle {
                generation: 1,
                track_position: false,
                pid: Arc::new(AtomicU32::new(0)),
                stop,
                done: Arc::new(Notify::new()),
                window_samples: Arc::new(std::sync::Mutex::new(WindowPositionSamples::default())),
            },
        );
        let (stop2, _rx2) = oneshot::channel();
        let handle = SessionHandle {
            generation: 2,
            track_position: false,
            pid: Arc::new(AtomicU32::new(0)),
            stop: stop2,
            done: Arc::new(Notify::new()),
            window_samples: Arc::new(std::sync::Mutex::new(WindowPositionSamples::default())),
        };
        assert!(!try_register_session(&state, "device1", &token, handle));
        assert!(
            state
                .starting_devices
                .lock()
                .unwrap()
                .get("device1")
                .is_none(),
            "duplicate registration must not leak the starting token"
        );
    }

    #[test]
    fn cancelled_replacement_emits_terminal_status_and_audio_off() {
        let state = empty_state();
        let mut rx = state.events.subscribe();
        emit_cancelled_replacement(&state, "device1");
        let mut status_off = false;
        let mut audio_off = false;
        let mut cancelled_log = false;
        while let Ok(event) = rx.try_recv() {
            match event {
                AppEvent::Status(status) => {
                    if status.device.as_deref() == Some("device1") && status.running == Some(false)
                    {
                        status_off = true;
                    }
                }
                AppEvent::AudioStatus { device, status } => {
                    if device == "device1" && status == "off" {
                        audio_off = true;
                    }
                }
                AppEvent::Log(line) if line == "[SYSTEM] Session start cancelled." => {
                    cancelled_log = true;
                }
                _ => {}
            }
        }
        assert!(
            status_off,
            "cancelled replacement must publish running=false"
        );
        assert!(audio_off, "cancelled replacement must publish audio off");
        assert!(
            cancelled_log,
            "cancelled replacement must log the cancellation"
        );
    }

    #[tokio::test]
    async fn stop_scrcpy_waits_for_an_existing_stopping_marker() {
        let state = Arc::new(empty_state());
        let done = Arc::new(Notify::new());
        state.stopping_devices.lock().unwrap().insert(
            "device1".to_string(),
            StoppingSession {
                generation: 1,
                pid: Arc::new(AtomicU32::new(0)),
                done: Arc::clone(&done),
            },
        );
        let notifier_state = Arc::clone(&state);
        let notifier_done = Arc::clone(&done);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            remove_stopping_if_matches(&notifier_state, "device1", 1);
            notifier_done.notify_waiters();
        });
        let started = std::time::Instant::now();
        assert!(stop_scrcpy(&state, "device1").await.is_ok());
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(
            !state
                .stopping_devices
                .lock()
                .unwrap()
                .contains_key("device1")
        );
    }

    #[tokio::test]
    async fn stop_scrcpy_is_a_noop_without_a_session() {
        let state = empty_state();
        assert!(stop_scrcpy(&state, "missing").await.is_ok());
    }

    #[tokio::test]
    async fn stopping_completion_broadcast_wakes_multiple_waiters() {
        let state = Arc::new(empty_state());
        let done = Arc::new(Notify::new());
        state.stopping_devices.lock().unwrap().insert(
            "device1".to_string(),
            StoppingSession {
                generation: 1,
                pid: Arc::new(AtomicU32::new(0)),
                done: Arc::clone(&done),
            },
        );
        let notifier_state = Arc::clone(&state);
        let notifier_done = Arc::clone(&done);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            remove_stopping_if_matches(&notifier_state, "device1", 1);
            notifier_done.notify_waiters();
        });
        let (first, second) = tokio::join!(
            wait_for_stopping_completion(
                &state,
                "device1",
                1,
                done.as_ref(),
                Duration::from_secs(2)
            ),
            wait_for_stopping_completion(
                &state,
                "device1",
                1,
                done.as_ref(),
                Duration::from_secs(2)
            )
        );
        assert!(first, "first waiter must wake on completion");
        assert!(
            second,
            "second waiter must also wake on broadcast completion"
        );
    }
}
