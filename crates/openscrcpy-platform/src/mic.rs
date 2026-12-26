//! Microphone bridge helpers (Linux / PipeWire-PulseAudio).
//!
//! For the phone mic to become a *recording device* on the PC, we create a
//! dedicated null sink ("OpenScrcpy Mic"): scrcpy's stream plays into it and
//! the sink's monitor shows up to every app as a microphone input. The sink
//! is service-owned: created at bridge start, unloaded when nothing uses it.

use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use openscrcpy_core::process::{create_command, output_with_timeout};
use openscrcpy_core::session::sink_input_is_scrcpy_pid;

use crate::events::AppEvent;
use crate::session::{emit_with_session_alive, session_alive};
use crate::state::ScrcpyState;

const MIC_SINK_NAME: &str = "openscrcpy_mic";
const MIC_SINK_LABEL: &str = "OpenScrcpy Mic";
/// `pactl load-module` joins argv and the module parser splits on ASCII
/// spaces, so a literal space in `sink_properties` would truncate the
/// description to "OpenScrcpy". A non-breaking space renders as a space in
/// pavucontrol/OBS while keeping the description intact.
const MIC_SINK_DESCRIPTION: &str = "OpenScrcpy\u{a0}Mic";
const MIC_SINK_MONITOR: &str = "openscrcpy_mic.monitor";

/// Requested server fragment size / latency for the live level meter. `parec`
/// maps `--latency-msec` to the recording stream's `fragsize`; without an
/// explicit value PulseAudio/PipeWire pick a power-saving buffer of seconds.
const MIC_METER_LATENCY_MS: u32 = 20;
const MIC_METER_SAMPLE_RATE: u32 = 44_100;
/// PCM window per RMS update: one 20 ms server fragment at 44.1 kHz mono s16le
/// (1764 bytes). The UI loop drains events every 40 ms (~25 Hz).
const MIC_METER_CHUNK_BYTES: usize =
    (MIC_METER_SAMPLE_RATE as usize * MIC_METER_LATENCY_MS as usize / 1_000) * 2;

struct PactlOut {
    ok: bool,
    stdout: String,
    stderr: String,
}

async fn pactl_run(args: &[&str]) -> Option<PactlOut> {
    let mut cmd = create_command("pactl");
    cmd.args(args);
    let output = output_with_timeout(cmd, Duration::from_secs(4))
        .await
        .ok()?;
    Some(PactlOut {
        ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

async fn pactl_get_default_source() -> Option<String> {
    let out = pactl_run(&["get-default-source"]).await?;
    if out.ok && !out.stdout.trim().is_empty() {
        Some(out.stdout.trim().to_string())
    } else {
        None
    }
}

async fn pactl_set_default_source(source: &str) -> bool {
    pactl_run(&["set-default-source", source])
        .await
        .map(|out| out.ok)
        .unwrap_or(false)
}

/// Makes the virtual monitor source the system default input. The caller holds
/// `ScrcpyState::mic_sink_lock`, so the saved previous source and the user
/// count cannot race with a stop. Returns false when nothing changed.
pub async fn ensure_default_mic_source(state: &ScrcpyState) -> bool {
    let events = &state.events;
    let users = state.mic_default_source_users.load(Ordering::Relaxed);
    if users > 0 {
        state
            .mic_default_source_users
            .fetch_add(1, Ordering::Relaxed);
        return true;
    }
    let Some(previous) = pactl_get_default_source().await else {
        events.log("[MIC] Could not read the current default source; leaving it unchanged.");
        return false;
    };
    if previous == MIC_SINK_MONITOR {
        events
            .log("[MIC] The virtual monitor source is already the default; leaving it unchanged.");
        return false;
    }
    if !pactl_set_default_source(MIC_SINK_MONITOR).await {
        events.log("[MIC] Could not set Monitor of OpenScrcpy Mic as the default source.");
        return false;
    }
    *state
        .mic_previous_default_source
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(previous.clone());
    state.mic_default_source_users.store(1, Ordering::Relaxed);
    events.log(format!(
        "[MIC] Monitor of OpenScrcpy Mic is now the default source; will restore \"{}\" when the bridge stops.",
        previous
    ));
    true
}

/// What to do with the saved default source when the last bridge stops.
#[derive(Debug, PartialEq, Eq)]
enum DefaultSourceRestore {
    /// `pactl` did not return a usable default source; leave it untouched.
    Unreadable,
    /// The system is already back on the saved source (for example the
    /// `@DEFAULT_SOURCE@` alias when PipeWire reverted it); nothing to do.
    AlreadyPrevious,
    /// Somebody else selected another source; respect that choice.
    ChangedByOtherApp,
    /// The virtual monitor is still the default; restore the saved source.
    Restore,
}

fn plan_default_source_restore(current: Option<&str>, previous: &str) -> DefaultSourceRestore {
    match current {
        None => DefaultSourceRestore::Unreadable,
        Some(current) if current == MIC_SINK_MONITOR => DefaultSourceRestore::Restore,
        // `@DEFAULT_SOURCE@` is a pointer to the current default; restoring it
        // after setting the monitor would point back at the monitor. Clear
        // the explicit default with `@NONE@` instead.
        Some(current) if previous == "@DEFAULT_SOURCE@" && current == previous => {
            DefaultSourceRestore::Restore
        }
        Some(current) if current == previous => DefaultSourceRestore::AlreadyPrevious,
        Some(_) => DefaultSourceRestore::ChangedByOtherApp,
    }
}

fn restore_target(previous: &str) -> &str {
    if previous == "@DEFAULT_SOURCE@" {
        "@NONE@"
    } else {
        previous
    }
}

fn run_pactl_sync_output(args: &[&str], timeout: Duration) -> Option<std::process::Output> {
    use std::io::Read as _;
    let mut child = std::process::Command::new("pactl")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let mut stderr = child.stderr.take()?;
    let out_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stdout.read_to_end(&mut buffer);
        buffer
    });
    let err_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stderr.read_to_end(&mut buffer);
        buffer
    });
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = out_reader.join().unwrap_or_default();
                let stderr = err_reader.join().unwrap_or_default();
                return Some(std::process::Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn run_pactl_sync(args: &[&str], timeout: Duration) -> Option<bool> {
    let mut child = std::process::Command::new("pactl")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Some(false);
            }
        }
    }
}

/// Releases one opt-in default-source user and restores the saved source when
/// the last one stops. It only restores if the default is still the virtual
/// source, so a manual change by the user wins.
pub async fn release_default_mic_source(state: &ScrcpyState) {
    let _guard = state.mic_sink_lock.lock().await;
    let events = &state.events;
    let users = state.mic_default_source_users.load(Ordering::Relaxed);
    if users == 0 {
        return;
    }
    let remaining = users - 1;
    state
        .mic_default_source_users
        .store(remaining, Ordering::Relaxed);
    if remaining > 0 {
        return;
    }
    let previous = state
        .mic_previous_default_source
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some(previous) = previous else {
        return;
    };
    match plan_default_source_restore(pactl_get_default_source().await.as_deref(), &previous) {
        DefaultSourceRestore::Unreadable => {
            events.log(
                "[MIC] Could not read the current default source; not restoring the previous one.",
            );
            return;
        }
        DefaultSourceRestore::AlreadyPrevious => return,
        DefaultSourceRestore::ChangedByOtherApp => {
            events.log(
                "[MIC] Default source changed by another app; not restoring the previous one.",
            );
            return;
        }
        DefaultSourceRestore::Restore => {}
    }
    let target = restore_target(&previous);
    if pactl_set_default_source(target).await {
        if target == "@NONE@" {
            events.log("[MIC] Explicit default source cleared; system default restored.");
        } else {
            events.log(format!(
                "[MIC] Default source restored to \"{}\".",
                previous
            ));
        }
    } else {
        events.log(format!(
            "[MIC] Could not restore the previous default source \"{}\".",
            previous
        ));
    }
}

/// Synchronous teardown variant for app exit.
pub fn restore_default_source_sync(state: &ScrcpyState) {
    let previous = state
        .mic_previous_default_source
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    state.mic_default_source_users.store(0, Ordering::Relaxed);
    let Some(previous) = previous else {
        return;
    };
    let current = run_pactl_sync_output(&["get-default-source"], Duration::from_secs(2))
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string());
    if current.as_deref() == Some(MIC_SINK_MONITOR) {
        let _ = run_pactl_sync(
            &["set-default-source", restore_target(&previous)],
            Duration::from_secs(2),
        );
    }
}

/// Returns true when the virtual sink exists (created now, if absent).
/// With `denoise` the sink is born from a PipeWire RNNoise filter-chain.
pub async fn ensure_mic_sink(state: &ScrcpyState, denoise: bool) -> bool {
    let events = &state.events;
    let Some(sinks) = pactl_run(&["list", "short", "sinks"]).await else {
        events.log("[MIC] pactl not found; routing skipped (audio goes to the default output).");
        return false;
    };
    if !sinks.ok {
        events.log("[MIC] Could not list audio sinks; routing skipped.");
        return false;
    }
    if sinks
        .stdout
        .lines()
        .any(|l| l.split('\t').nth(1) == Some(MIC_SINK_NAME))
    {
        let message = if denoise {
            "[MIC] Shared virtual sink OpenScrcpy Mic already loaded; reusing it (noise suppression is only applied when the bridge creates the sink)."
        } else {
            "[MIC] Virtual sink OpenScrcpy Mic already loaded."
        };
        events.log(message);
        return true;
    }

    if denoise {
        // PipeWire exposes filter-chain as a native PipeWire context module,
        // not as a PulseAudio command accepted by `pactl load-module`.
        // Do not pretend the unfiltered fallback is noise-suppressed.
        events.log(
            "[MIC] RNNoise noise suppression is not available through pactl; creating the unfiltered virtual sink.",
        );
    }

    let created = pactl_run(&[
        "load-module",
        "module-null-sink",
        &format!("sink_name={}", MIC_SINK_NAME),
        &format!(
            "sink_properties=device.description={}",
            MIC_SINK_DESCRIPTION
        ),
    ])
    .await;
    match created {
        Some(o) if o.ok => {
            events.log(format!(
                "[MIC] Virtual sink \"{}\" created — select \"Monitor of {}\" (or the matching monitor source) as the microphone in Discord/OBS/Recorder.",
                MIC_SINK_LABEL, MIC_SINK_LABEL
            ));
            true
        }
        Some(o) => {
            events.log(format!(
                "[MIC] Could not create the virtual sink: {}.",
                o.stderr
            ));
            false
        }
        None => {
            events
                .log("[MIC] Could not create the virtual sink; audio goes to the default output.");
            false
        }
    }
}

pub async fn unload_mic_sink(events: &crate::events::EventBus) {
    let Some(sinks) = pactl_run(&["list", "short", "sinks"]).await else {
        return;
    };
    if !sinks.ok {
        events.log("[MIC] Could not list audio sinks while unloading.");
        return;
    }
    if !sinks
        .stdout
        .lines()
        .any(|l| l.split('\t').nth(1) == Some(MIC_SINK_NAME))
    {
        return;
    }
    let Some(modules) = pactl_run(&["list", "short", "modules"]).await else {
        return;
    };
    if !modules.ok {
        events.log("[MIC] Could not list audio modules while unloading.");
        return;
    }
    let indices: Vec<String> = modules
        .stdout
        .lines()
        .filter(|l| l.contains(&format!("sink_name={}", MIC_SINK_NAME)))
        .filter_map(|l| l.split('\t').next().map(str::to_string))
        .collect();
    if indices.is_empty() {
        return;
    }
    let mut all_ok = true;
    for idx in indices {
        match pactl_run(&["unload-module", &idx]).await {
            Some(out) if out.ok => {}
            Some(out) => {
                all_ok = false;
                events.log(format!(
                    "[MIC] Could not unload virtual sink module {}: {}",
                    idx, out.stderr
                ));
            }
            None => all_ok = false,
        }
    }
    if all_ok {
        events.log("[MIC] Virtual sink unloaded (no active session is using it).");
    }
}

/// Releases this session's reservation and unloads the sink when it was the
/// last user.
pub async fn release_mic_sink(state: &ScrcpyState) {
    let _guard = state.mic_sink_lock.lock().await;
    if openscrcpy_core::session::release_mic_sink_user(&state.mic_sink_users) {
        unload_mic_sink(&state.events).await;
    }
}

/// Synchronous sink teardown for process exit.
pub fn teardown_mic_sink(state: &ScrcpyState) {
    state.mic_sink_users.store(0, Ordering::Relaxed);
    let Some(modules) =
        run_pactl_sync_output(&["list", "short", "modules"], Duration::from_secs(2))
            .map(|out| String::from_utf8_lossy(&out.stdout).to_string())
    else {
        return;
    };
    let indices: Vec<String> = modules
        .lines()
        .filter(|l| l.contains(&format!("sink_name={}", MIC_SINK_NAME)))
        .filter_map(|l| l.split('\t').next().map(str::to_string))
        .collect();
    for idx in indices {
        let _ = run_pactl_sync(&["unload-module", &idx], Duration::from_secs(2));
    }
}

/// Watcher that keeps the scrcpy stream inside the virtual sink for the whole
/// session.
pub fn spawn_mic_route_watcher(
    state: Arc<ScrcpyState>,
    device: String,
    session_pid: Arc<AtomicU32>,
    generation: u64,
    steady_interval: Duration,
    report_route: bool,
) {
    tokio::spawn(async move {
        let mut attempts: u32 = 0;
        let mut was_routed = false;
        let mut last_route: Option<(String, bool)> = None;
        loop {
            if !session_alive(&state, &device, generation) {
                break;
            }
            attempts += 1;
            let pid = session_pid.load(Ordering::Relaxed);
            let polled = poll_mic_route(&state, pid, &device, generation).await;
            if !session_alive(&state, &device, generation) {
                break;
            }
            if let Some((display, routed)) = polled {
                if routed {
                    was_routed = true;
                    attempts = 0;
                } else if was_routed {
                    // Route was lost: return to the fast retry loop and
                    // report the change once.
                    was_routed = false;
                    attempts = 0;
                }
                let changed = last_route
                    .as_ref()
                    .is_none_or(|(last, in_virtual)| last != &display || *in_virtual != routed);
                if changed {
                    last_route = Some((display.clone(), routed));
                    if report_route {
                        emit_with_session_alive(
                            &state,
                            &device,
                            generation,
                            AppEvent::MicRoute {
                                device: device.clone(),
                                text: display,
                                in_virtual: routed,
                            },
                        );
                    }
                }
            }
            let steady = last_route.as_ref().is_some_and(|(_, routed)| *routed)
                || (attempts > 10 && !was_routed);
            if steady {
                tokio::time::sleep(steady_interval).await;
            } else {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    });
}

fn sink_input_client_index(block: &str) -> Option<String> {
    block
        .lines()
        .find_map(|line| line.trim().strip_prefix("Client: "))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// PID-matching client indices from `pactl list clients`.
///
/// SDL3's native PipeWire backend leaves `application.process.id` and
/// `pipewire.sec.pid` off the sink-input block; those properties live on the
/// pulse client entry referenced by the block's `Client: N` header instead.
fn scrcpy_client_indices(clients_stdout: &str, scrcpy_pid: u32) -> HashSet<String> {
    let mut indices = HashSet::new();
    if scrcpy_pid == 0 {
        return indices;
    }
    for block in clients_stdout.split("Client #").skip(1) {
        let idx = block.lines().next().unwrap_or("").trim();
        if idx.is_empty() {
            continue;
        }
        if sink_input_is_scrcpy_pid(block, scrcpy_pid) {
            indices.insert(idx.to_string());
        }
    }
    indices
}

fn sink_input_matches_scrcpy(
    block: &str,
    scrcpy_pid: u32,
    scrcpy_clients: &HashSet<String>,
) -> bool {
    sink_input_is_scrcpy_pid(block, scrcpy_pid)
        || sink_input_client_index(block).is_some_and(|idx| scrcpy_clients.contains(&idx))
}

async fn poll_mic_route(
    state: &ScrcpyState,
    scrcpy_pid: u32,
    device: &str,
    generation: u64,
) -> Option<(String, bool)> {
    if scrcpy_pid == 0 {
        return Some((String::new(), false));
    }
    let mut sink_map: HashMap<String, (String, String)> = HashMap::new();
    let sinks = pactl_run(&["list", "sinks"]).await?;
    if !sinks.ok {
        return None;
    }
    if !session_alive(state, device, generation) {
        return None;
    }
    for block in sinks.stdout.split("Sink #").skip(1) {
        let idx = block.lines().next().unwrap_or("").trim().to_string();
        if idx.is_empty() {
            continue;
        }
        let name = block
            .lines()
            .find(|l| l.trim().starts_with("Name: "))
            .and_then(|l| l.split_once("Name: ").map(|(_, v)| v.trim().to_string()));
        let desc = block
            .lines()
            .find(|l| l.trim().starts_with("Description: "))
            .and_then(|l| {
                l.split_once("Description: ")
                    .map(|(_, v)| v.trim().to_string())
            });
        if let Some(name) = name {
            sink_map.insert(idx, (name, desc.unwrap_or_default()));
        }
    }
    let target_idx = sink_map
        .iter()
        .find(|(_, (name, _))| name == MIC_SINK_NAME)
        .map(|(k, _)| k.clone())?;

    let inputs = pactl_run(&["list", "sink-inputs"]).await?;
    if !inputs.ok {
        return None;
    }
    if !session_alive(state, device, generation) {
        return None;
    }
    let blocks: Vec<&str> = inputs.stdout.split("\n\n").collect();
    let direct = blocks
        .iter()
        .position(|block| sink_input_is_scrcpy_pid(block, scrcpy_pid));
    let matched = match direct {
        Some(index) => Some(index),
        None => {
            // libpulse streams carry the PID directly; native PipeWire streams
            // only reference a pulse client whose entry owns the PID.
            let clients = pactl_run(&["list", "clients"]).await?;
            if !clients.ok {
                return None;
            }
            if !session_alive(state, device, generation) {
                return None;
            }
            let client_indices = scrcpy_client_indices(&clients.stdout, scrcpy_pid);
            blocks
                .iter()
                .position(|block| sink_input_matches_scrcpy(block, scrcpy_pid, &client_indices))
        }
    };
    let Some(block) = matched.map(|index| blocks[index]) else {
        return Some((String::new(), false));
    };
    let stream_idx = block
        .lines()
        .next()
        .and_then(|l| l.trim().strip_prefix("Sink Input #"))
        .map(|v| v.trim().to_string());
    let current_idx = block
        .lines()
        .find(|l| l.trim().starts_with("Sink: "))
        .and_then(|l| l.split(':').nth(1).map(|v| v.trim().to_string()));
    let (Some(stream_idx), Some(current_idx)) = (stream_idx, current_idx) else {
        return Some((String::new(), false));
    };
    let (cur_name, cur_desc) = sink_map
        .get(&current_idx)
        .cloned()
        .unwrap_or_else(|| (String::new(), String::new()));
    if cur_name == MIC_SINK_NAME {
        return Some((MIC_SINK_LABEL.to_string(), true));
    }
    if !session_alive(state, device, generation) {
        return None;
    }
    let moved = pactl_run(&["move-sink-input", &stream_idx, &target_idx]).await;
    if !session_alive(state, device, generation) {
        return None;
    }
    let ok = moved.as_ref().map(|m| m.ok).unwrap_or(false);
    let message = if ok {
        "[MIC] Audio stream moved into the virtual sink.".to_string()
    } else {
        format!(
            "[MIC] move-sink-input failed: {}.",
            moved.map(|m| m.stderr).unwrap_or_default()
        )
    };
    emit_with_session_alive(state, device, generation, AppEvent::Log(message));
    Some((
        if ok {
            MIC_SINK_LABEL.to_string()
        } else {
            cur_desc
        },
        ok,
    ))
}

fn mic_meter_args(monitor: &str) -> Vec<String> {
    vec![
        "-d".into(),
        monitor.into(),
        "--format=s16le".into(),
        "--channels=1".into(),
        format!("--rate={MIC_METER_SAMPLE_RATE}"),
        format!("--latency-msec={MIC_METER_LATENCY_MS}"),
    ]
}

/// Live level feedback: parec taps the virtual sink's monitor with a 20 ms
/// recording fragment and the RMS of each fragment is emitted to the GUI as
/// dB.
pub fn spawn_mic_level_meter(state: Arc<ScrcpyState>, device: String, generation: u64) {
    tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let monitor = format!("{}.monitor", MIC_SINK_NAME);
        let args = mic_meter_args(&monitor);
        let Some(mut child) = create_command("parec")
            .args(&args)
            .kill_on_drop(true)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()
        else {
            emit_with_session_alive(
                &state,
                &device,
                generation,
                AppEvent::Log("[MIC] Level meter unavailable (parec not found).".to_string()),
            );
            return;
        };
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill().await;
            emit_with_session_alive(
                &state,
                &device,
                generation,
                AppEvent::Log("[MIC] Level meter ended (no stdout).".to_string()),
            );
            return;
        };
        let mut buf = vec![0u8; MIC_METER_CHUNK_BYTES];
        loop {
            if !session_alive(&state, &device, generation) {
                break;
            }
            let read_next = tokio::time::timeout(Duration::from_secs(3), stdout.read(&mut buf));
            let n = match read_next.await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => n,
                Ok(Err(_)) => break,
                Err(_) => continue,
            };
            let samples: Vec<f64> = buf[..(n / 2) * 2]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| {
                    let v = i16::from_le_bytes(*c) as f64 / 32768.0;
                    v * v
                })
                .collect();
            let mean_sq = if samples.is_empty() {
                0.0
            } else {
                samples.iter().sum::<f64>() / samples.len() as f64
            };
            let rms = mean_sq.sqrt();
            let db = if rms < 0.0016 {
                -60.0
            } else {
                (20.0 * rms.log10()).floor().clamp(-60.0, 0.0)
            };
            let alive = emit_with_session_alive(
                &state,
                &device,
                generation,
                AppEvent::MicLevel {
                    device: device.clone(),
                    db,
                    route: None,
                    in_virtual: None,
                },
            );
            if !alive {
                break;
            }
        }
        let _ = child.kill().await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sink_description_avoids_ascii_spaces_in_pactl_module_args() {
        assert!(!MIC_SINK_DESCRIPTION.contains(' '));
        assert_eq!(MIC_SINK_DESCRIPTION, "OpenScrcpy\u{a0}Mic");
    }

    #[test]
    fn default_source_restore_respects_current_and_alias_state() {
        assert_eq!(
            plan_default_source_restore(None, "alsa_input.old"),
            DefaultSourceRestore::Unreadable
        );
        assert_eq!(
            plan_default_source_restore(Some("alsa_input.old"), "alsa_input.old"),
            DefaultSourceRestore::AlreadyPrevious
        );
        assert_eq!(
            plan_default_source_restore(Some("@DEFAULT_SOURCE@"), "@DEFAULT_SOURCE@"),
            DefaultSourceRestore::Restore
        );
        assert_eq!(restore_target("@DEFAULT_SOURCE@"), "@NONE@");
        assert_eq!(restore_target("alsa_input.old"), "alsa_input.old");
        assert_eq!(
            plan_default_source_restore(Some(MIC_SINK_MONITOR), "@DEFAULT_SOURCE@"),
            DefaultSourceRestore::Restore
        );
        assert_eq!(
            plan_default_source_restore(Some("alsa_input.other"), "alsa_input.old"),
            DefaultSourceRestore::ChangedByOtherApp
        );
    }

    #[test]
    fn mic_meter_requests_low_latency_small_chunks() {
        let args = mic_meter_args(MIC_SINK_MONITOR);
        assert!(args.contains(&"--rate=44100".to_string()));
        assert!(args.contains(&"--latency-msec=20".to_string()));
        // --process-time-msec maps to playback-only minreq in PulseAudio.
        assert!(!args.iter().any(|arg| arg.starts_with("--process-time")));
        // 20 ms at 44.1 kHz mono s16le = 882 samples = 1764 bytes.
        assert_eq!(MIC_METER_CHUNK_BYTES, 1764);
    }

    #[test]
    fn libpulse_sink_input_matches_pid_directly() {
        let block = "Sink Input #42\n\tClient: 41\n\tSink: 7\n\tProperties:\n\t\tapplication.process.id = \"1234\"\n";
        assert!(sink_input_matches_scrcpy(block, 1234, &HashSet::new()));
        assert!(!sink_input_matches_scrcpy(block, 999, &HashSet::new()));
    }

    #[test]
    fn pipewire_sink_input_matches_through_its_client_pid() {
        // SDL3's native PipeWire backend exposes no PID property on the
        // sink-input itself; the pulse client entry owns it instead.
        let sink_input = "Sink Input #70\n\tClient: 69\n\tSink: 60\n\tProperties:\n\t\tapplication.name = \"OpenScrcpy\"\n\t\tnode.name = \"OpenScrcpy\"\n\t\tmedia.name = \"OpenScrcpy\"\n";
        let clients = "\
Client #68
\tProperties:
\t\tapplication.name = \"sdl_test\"
\t\tapplication.process.binary = \"sdl_test\"
\t\tpipewire.sec.pid = \"448072\"
\t\tapplication.process.id = \"448072\"

Client #69
\tProperties:
\t\tapplication.name = \"OpenScrcpy\"
\t\tpipewire.sec.pid = \"448072\"
\t\tapplication.process.id = \"448072\"

Client #77
\tProperties:
\t\tapplication.name = \"pactl\"
\t\tapplication.process.id = \"448087\"
";
        let indices = scrcpy_client_indices(clients, 448072);
        assert!(indices.contains("68"));
        assert!(indices.contains("69"));
        assert!(!indices.contains("77"));
        assert!(!indices.contains("448072"));
        assert_eq!(sink_input_client_index(sink_input).as_deref(), Some("69"));
        assert!(sink_input_matches_scrcpy(sink_input, 448072, &indices));
        let other_indices = scrcpy_client_indices(clients, 999);
        assert!(other_indices.is_empty());
        assert!(!sink_input_matches_scrcpy(sink_input, 999, &other_indices));
        assert!(!sink_input_matches_scrcpy(
            sink_input,
            448072,
            &HashSet::new()
        ));
        assert!(scrcpy_client_indices(clients, 0).is_empty());
    }
}
