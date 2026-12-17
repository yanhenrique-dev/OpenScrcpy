//! Microphone bridge helpers (Linux / PipeWire-PulseAudio).
//!
//! For the phone mic to become a *recording device* on the PC, we create a
//! dedicated null sink ("OpenScrcpy Mic"): scrcpy's stream plays into it and
//! the sink's monitor shows up to every app as a microphone input. The sink
//! is service-owned: created at bridge start, unloaded when nothing uses it.

use std::collections::HashMap;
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
const MIC_SINK_MONITOR: &str = "openscrcpy_mic.monitor";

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
    if pactl_get_default_source().await.as_deref() != Some(MIC_SINK_MONITOR) {
        events.log("[MIC] Default source changed by another app; not restoring the previous one.");
        return;
    }
    if pactl_set_default_source(&previous).await {
        events.log(format!(
            "[MIC] Default source restored to \"{}\".",
            previous
        ));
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
    let current = std::process::Command::new("pactl")
        .args(["get-default-source"])
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string());
    if current.as_deref() == Some(MIC_SINK_MONITOR) {
        let _ = std::process::Command::new("pactl")
            .args(["set-default-source", &previous])
            .output();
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
        let candidates = [
            "/usr/share/pipewire/filter-chain/sink-rnnoise.conf",
            "/usr/share/pipewire/filter-chain/rnnoise-sink.conf",
        ];
        match candidates.iter().find(|p| std::path::Path::new(p).exists()) {
            Some(conf) => {
                let load = pactl_run(&[
                    "load-module",
                    "module-filter-chain",
                    &format!("x={}", conf),
                    &format!("sink_name={}", MIC_SINK_NAME),
                    &format!("sink_properties=device.description=\"{}\"", MIC_SINK_LABEL),
                ])
                .await;
                match load {
                    Some(o) if o.ok => {
                        events.log(format!(
                            "[MIC] Noise-suppressed sink \"OpenScrcpy Mic\" created (RNNoise: {}).",
                            conf
                        ));
                        return true;
                    }
                    Some(o) => {
                        events.log(format!(
                            "[MIC] RNNoise sink rejected by PipeWire: {}.",
                            o.stderr
                        ));
                    }
                    None => {
                        events.log("[MIC] RNNoise sink failed to load; trying the plain sink.");
                    }
                }
            }
            None => {
                events.log("[MIC] RNNoise filter-chain file not found; using the unfiltered sink.");
            }
        }
    }

    let created = pactl_run(&[
        "load-module",
        "module-null-sink",
        &format!("sink_name={}", MIC_SINK_NAME),
        &format!("sink_properties=device.description=\"{}\"", MIC_SINK_LABEL),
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
    let module_idx = modules
        .stdout
        .lines()
        .find(|l| l.contains(&format!("sink_name={}", MIC_SINK_NAME)))
        .and_then(|l| l.split('\t').next().map(str::to_string));
    if let Some(idx) = module_idx {
        let _ = pactl_run(&["unload-module", &idx]).await;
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
pub fn teardown_mic_sink() {
    let Ok(modules) = std::process::Command::new("pactl")
        .args(["list", "short", "modules"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    else {
        return;
    };
    let module_idx = modules
        .lines()
        .find(|l| l.contains(&format!("sink_name={}", MIC_SINK_NAME)))
        .and_then(|l| l.split('\t').next().map(str::to_string));
    if let Some(idx) = module_idx {
        let _ = std::process::Command::new("pactl")
            .args(["unload-module", &idx])
            .output();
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
        let mut last_routed: Option<bool> = None;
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
                last_routed = Some(routed);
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
            let steady = last_routed == Some(true) || attempts > 10;
            if steady {
                tokio::time::sleep(steady_interval).await;
            } else {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    });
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
    if !session_alive(state, device, generation) {
        return None;
    }
    for block in inputs.stdout.split("\n\n") {
        if !sink_input_is_scrcpy_pid(block, scrcpy_pid) {
            continue;
        }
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
        return Some((
            if ok {
                MIC_SINK_LABEL.to_string()
            } else {
                cur_desc
            },
            ok,
        ));
    }
    Some((String::new(), false))
}

/// Live level feedback: parec taps the virtual sink's monitor and the RMS of
/// each 100 ms chunk is emitted to the GUI as dB.
pub fn spawn_mic_level_meter(state: Arc<ScrcpyState>, device: String, generation: u64) {
    tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let monitor = format!("{}.monitor", MIC_SINK_NAME);
        let Some(mut child) = create_command("parec")
            .args([
                "-d",
                &monitor,
                "--format=s16le",
                "--channels=1",
                "--rate=44100",
            ])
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
        emit_with_session_alive(
            &state,
            &device,
            generation,
            AppEvent::Log(format!("[MIC] Level meter started (parec on {}).", monitor)),
        );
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
        let mut buf = vec![0u8; 8820];
        let mut chunks: u32 = 0;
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
            chunks += 1;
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
        emit_with_session_alive(
            &state,
            &device,
            generation,
            AppEvent::Log(format!("[MIC] Level meter ended after {} chunks.", chunks)),
        );
    });
}
