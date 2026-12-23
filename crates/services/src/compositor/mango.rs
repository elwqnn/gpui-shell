//! Mango compositor backend.
//!
//! This module provides integration with the Mango compositor via its `mmsg` IPC
//! socket (see `mango(1)`/`mmsg(1)`). The socket path is provided by the
//! `MANGO_INSTANCE_SIGNATURE` environment variable, and the protocol is
//! newline-delimited JSON: one-shot `get`/`dispatch` commands close the
//! connection after a single reply, while `watch` commands keep the connection
//! open and stream JSON updates.
//!
//! Mango models workspaces as per-monitor "tags" rather than globally unique
//! workspace IDs, so this backend synthesizes workspace IDs as
//! `monitor_index * 100 + tag_index`.

use std::{
    env,
    io::{BufRead, BufReader, Write as _},
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::{Arc, mpsc},
};

use anyhow::{Context, Result, anyhow};
use futures_signals::signal::Mutable;
use serde_json::Value;
use tracing::{debug, info};

use crate::lifecycle::RunToken;

use super::types::{CompositorCommand, CompositorState, Monitor, Window, Workspace};

/// Check if Mango is available (running).
pub fn is_available() -> bool {
    env::var_os("MANGO_INSTANCE_SIGNATURE").is_some()
}

/// Connect to the Mango IPC socket.
fn connect() -> Result<UnixStream> {
    let socket_path = env::var_os("MANGO_INSTANCE_SIGNATURE")
        .ok_or_else(|| anyhow!("MANGO_INSTANCE_SIGNATURE environment variable not set"))?;
    UnixStream::connect(socket_path).context("Failed to connect to Mango socket")
}

/// Send a one-shot command and parse the single-line JSON reply.
fn send_command(cmd: &str) -> Result<Value> {
    let mut stream = connect()?;
    stream.write_all(cmd.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut response = String::new();
    reader.read_line(&mut response)?;
    serde_json::from_str(&response).context("Failed to parse Mango reply")
}

/// Resolve a monitor's name from its synthesized index (position in `get all-monitors`).
fn monitor_name_at(index: usize) -> Result<String> {
    let reply = send_command("get all-monitors")?;
    reply["monitors"]
        .as_array()
        .and_then(|arr| arr.get(index))
        .and_then(|m| m["name"].as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Monitor index {} out of range for Mango backend", index))
}

/// Decode a synthesized workspace ID into `(monitor_index, tag_index)`.
fn decode_workspace_id(id: i32) -> (i32, i32) {
    (id / 100, id % 100)
}

/// Execute a compositor command synchronously via mmsg IPC.
pub fn execute_command(cmd: CompositorCommand) -> Result<()> {
    let dispatch = match cmd {
        CompositorCommand::FocusWorkspace(id) => {
            let (monitor_index, tag) = decode_workspace_id(id);
            let monitor_name = monitor_name_at(monitor_index as usize)?;
            format!("dispatch viewcrossmon,{},{}", tag, monitor_name)
        }
        CompositorCommand::FocusMonitor(id) => {
            let monitor_name = monitor_name_at(id as usize)?;
            format!("dispatch focusmon,{}", monitor_name)
        }
        CompositorCommand::FocusSpecialWorkspace(_) => {
            anyhow::bail!("Focusing a named scratchpad directly is not supported in Mango backend");
        }
        CompositorCommand::ToggleSpecialWorkspace(name) => {
            format!("dispatch toggle_named_scratchpad,{}", name)
        }
        CompositorCommand::ScrollWorkspace(dir) => {
            if dir > 0 {
                "dispatch viewtoright".to_string()
            } else {
                "dispatch viewtoleft".to_string()
            }
        }
        CompositorCommand::NextKeyboardLayout => {
            // With no index argument, mango's switch_keyboard_layout falls back
            // to `(current + 1) % num_layouts`, i.e. cycling to the next layout.
            "dispatch switch_keyboard_layout".to_string()
        }
        CompositorCommand::FocusWindow(id) => {
            format!("dispatch focusid client,{}", id)
        }
        CompositorCommand::CloseWindow(id) => {
            // Mango only kills the focused client, so focus it first.
            send_command(&format!("dispatch focusid client,{}", id))?;
            "dispatch killclient".to_string()
        }
        CompositorCommand::Custom(action, args) => {
            if args.is_empty() {
                format!("dispatch {}", action)
            } else {
                format!("dispatch {},{}", action, args)
            }
        }
    };

    let reply = send_command(&dispatch)?;
    if let Some(err) = reply.get("error").and_then(Value::as_str) {
        anyhow::bail!("Mango error: {}", err);
    }
    Ok(())
}

/// Build workspaces and monitors from a `get`/`watch all-monitors` reply,
/// with the focused monitor and the ids of the urgent tags.
fn build_monitors(monitors: &[Value]) -> (Vec<Workspace>, Vec<Monitor>, Option<String>, Vec<i32>) {
    let mut workspaces = Vec::new();
    let mut out_monitors = Vec::new();
    let mut focused_monitor = None;
    let mut urgent = Vec::new();

    for (idx, m) in monitors.iter().enumerate() {
        let name = m["name"].as_str().unwrap_or_default().to_string();
        if m["active"].as_bool().unwrap_or(false) {
            focused_monitor = Some(name.clone());
        }
        let active_tag = m["active_tags"]
            .as_array()
            .and_then(|tags| tags.first())
            .and_then(Value::as_i64)
            .map(|n| n as i32);

        if let Some(tags) = m["tags"].as_array() {
            for tag in tags {
                let tag_index = tag["index"].as_i64().unwrap_or(0) as i32;
                let ws_id = (idx as i32) * 100 + tag_index;
                workspaces.push(Workspace {
                    id: ws_id,
                    index: tag_index,
                    name: tag_index.to_string(),
                    monitor: name.clone(),
                    monitor_id: Some(idx as i128),
                    windows: tag["client_count"].as_i64().unwrap_or(0) as u16,
                    is_special: false,
                });
                if tag["is_urgent"].as_bool().unwrap_or(false) {
                    urgent.push(ws_id);
                }
            }
        }

        let active_workspace_for_monitor = active_tag.map_or(-1, |t| (idx as i32) * 100 + t);

        out_monitors.push(Monitor {
            id: idx as i128,
            name,
            active_workspace_id: active_workspace_for_monitor,
            special_workspace_id: -1,
            width: m["width"].as_i64().unwrap_or(0) as u32,
            height: m["height"].as_i64().unwrap_or(0) as u32,
            x: m["x"].as_i64().unwrap_or(0) as i32,
            y: m["y"].as_i64().unwrap_or(0) as i32,
            scale: m["scale"].as_f64().unwrap_or(1.0) as f32,
        });
    }

    (workspaces, out_monitors, focused_monitor, urgent)
}

/// Mango reports urgency per tag only, so it lands on the tag's windows.
fn mark_urgent(windows: &mut [Window], urgent: &[i32]) {
    for w in windows {
        w.is_urgent = urgent.contains(&w.workspace_id);
    }
}

/// Build the window list from a `get`/`watch all-clients` reply's
/// `clients` array.
///
/// `workspace_id` is resolved to the same `monitor_index * 100 + tag_index`
/// encoding `build_monitors` uses for `Workspace.id`, by looking up the
/// window's monitor name in the already-fetched monitor list - Mango's raw
/// per-monitor tag index alone isn't unique across monitors and wouldn't
/// join against `Workspace.id` otherwise.
fn build_windows(clients: &[Value], monitors: &[Monitor]) -> Vec<Window> {
    clients
        .iter()
        .map(|c| {
            let monitor = c["monitor"].as_str().unwrap_or_default().to_string();
            let tag_index = c["tags"]
                .as_array()
                .and_then(|tags| tags.first())
                .and_then(Value::as_i64)
                .unwrap_or(0) as i32;
            let monitor_index = monitors.iter().position(|m| m.name == monitor).unwrap_or(0);

            Window {
                id: c["id"]
                    .as_i64()
                    .map(|id| id.to_string())
                    .unwrap_or_default(),
                app_id: c["appid"].as_str().unwrap_or_default().to_string(),
                title: c["title"].as_str().unwrap_or_default().to_string(),
                monitor,
                workspace_id: (monitor_index as i32) * 100 + tag_index,
                is_focused: c["is_focused"].as_bool().unwrap_or(false),
                focus_order: None,
                is_minimized: c["is_minimized"].as_bool().unwrap_or(false),
                is_urgent: false,
                pid: None,
                geometry: Some(super::types::WindowGeometry {
                    x: c["x"].as_i64().unwrap_or(0) as i32,
                    y: c["y"].as_i64().unwrap_or(0) as i32,
                    width: c["width"].as_i64().unwrap_or(0) as u32,
                    height: c["height"].as_i64().unwrap_or(0) as u32,
                }),
            }
        })
        .collect()
}

fn keymode_to_submap(keymode: &str) -> Option<String> {
    if keymode.is_empty() || keymode == "default" {
        None
    } else {
        Some(keymode.to_string())
    }
}

/// Fetch the full compositor state from Mango.
pub fn fetch_full_state() -> Result<CompositorState> {
    let monitors_reply = send_command("get all-monitors")?;
    let monitors = monitors_reply["monitors"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let (workspaces, monitors, focused_monitor, urgent) = build_monitors(&monitors);

    let clients_reply = send_command("get all-clients")?;
    let mut windows = clients_reply["clients"]
        .as_array()
        .map(|arr| build_windows(arr, &monitors))
        .unwrap_or_default();
    mark_urgent(&mut windows, &urgent);

    let keymode_reply = send_command("get keymode")?;
    let submap = keymode_reply["keymode"]
        .as_str()
        .and_then(keymode_to_submap);

    let layout_reply = send_command("get keyboardlayout")?;
    let keyboard_layout = layout_reply["layout"]
        .as_str()
        .unwrap_or("Unknown")
        .to_string();

    let mut state = CompositorState {
        workspaces,
        monitors,
        focused_monitor,
        windows,
        keyboard_layout,
        submap,
    };
    apply_focus(&mut state, &send_command("get focusing-client")?);
    Ok(state)
}

type Apply = fn(&mut CompositorState, &Value);

/// Mango's `watch` streams one kind of update per connection.
const WATCHES: [(&str, Apply); 5] = [
    ("watch all-monitors", apply_monitors),
    ("watch all-clients", apply_clients),
    ("watch focusing-client", apply_focus),
    ("watch keymode", apply_keymode),
    ("watch keyboardlayout", apply_layout),
];

fn apply_monitors(state: &mut CompositorState, json: &Value) {
    if let Some(monitors) = json["monitors"].as_array() {
        let (workspaces, monitors, focused_monitor, urgent) = build_monitors(monitors);
        state.workspaces = workspaces;
        state.monitors = monitors;
        state.focused_monitor = focused_monitor;
        mark_urgent(&mut state.windows, &urgent);
    }
}

fn apply_clients(state: &mut CompositorState, json: &Value) {
    if let Some(clients) = json["clients"].as_array() {
        let urgent: Vec<i32> = state
            .windows
            .iter()
            .filter(|w| w.is_urgent)
            .map(|w| w.workspace_id)
            .collect();
        let focused = state.active_window().map(|w| w.id.clone());
        state.windows = build_windows(clients, &state.monitors);
        mark_urgent(&mut state.windows, &urgent);
        // Focus comes from `focusing-client` when the client list omits it.
        if state.active_window().is_none() {
            for w in &mut state.windows {
                w.is_focused = Some(&w.id) == focused.as_ref();
            }
        }
    }
}

/// `watch all-clients` may not re-emit on a focus or title change alone.
/// Handles both `{"error": "no focused client"}` and `{"id": null, ...}`.
fn apply_focus(state: &mut CompositorState, json: &Value) {
    let focused = json
        .get("id")
        .and_then(Value::as_i64)
        .map(|id| id.to_string());
    for w in state.windows.iter_mut() {
        w.is_focused = Some(&w.id) == focused.as_ref();
        if w.is_focused {
            if let Some(title) = json["title"].as_str() {
                w.title = title.to_string();
            }
            if let Some(app_id) = json["appid"].as_str() {
                w.app_id = app_id.to_string();
            }
        }
    }
}

fn apply_keymode(state: &mut CompositorState, json: &Value) {
    if let Some(keymode) = json["keymode"].as_str() {
        state.submap = keymode_to_submap(keymode);
    }
}

fn apply_layout(state: &mut CompositorState, json: &Value) {
    if let Some(layout) = json["layout"].as_str() {
        state.keyboard_layout = layout.to_string();
    }
}

/// Follow every watch under one supervisor, so they share one status.
pub fn start_listener(data: Mutable<CompositorState>, token: RunToken) {
    token.supervise_blocking("Mango", move |token| run_watches(&data, token));
}

/// One attempt holds all the watch connections and fails when any closes;
/// the others are shut down so their threads return.
fn run_watches(data: &Mutable<CompositorState>, token: &RunToken) -> Result<()> {
    info!("Starting Mango listeners");
    let streams = WATCHES
        .iter()
        .map(|(cmd, _)| watch(cmd))
        .collect::<Result<Vec<_>>>()?;
    let closers = Arc::new(
        streams
            .iter()
            .map(UnixStream::try_clone)
            .collect::<std::io::Result<Vec<_>>>()?,
    );
    let close_all = move || {
        for stream in closers.iter() {
            stream.shutdown(Shutdown::Both).ok();
        }
    };
    let _wake = token.wake_on_cancel(close_all.clone());
    token.active();

    let first = std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        for (stream, (cmd, apply)) in streams.into_iter().zip(WATCHES) {
            let tx = tx.clone();
            scope.spawn(move || tx.send(read_watch(stream, cmd, apply, data, token)));
        }
        let first = rx.recv();
        close_all();
        first
    });
    if !token.alive() {
        return Ok(());
    }
    first?
}

fn watch(cmd: &str) -> Result<UnixStream> {
    let mut stream = connect()?;
    stream.write_all(cmd.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    Ok(stream)
}

/// Apply each JSON update of one watch connection. Fails on EOF.
fn read_watch(
    stream: UnixStream,
    cmd: &str,
    apply: Apply,
    data: &Mutable<CompositorState>,
    token: &RunToken,
) -> Result<()> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            anyhow::bail!("Mango '{cmd}' stream closed");
        }
        match serde_json::from_str::<Value>(&line) {
            Ok(json) => {
                token.write(data, |state| apply(state, &json));
            }
            Err(e) => debug!("Failed to parse Mango event for '{}': {:?}", cmd, e),
        }
    }
}
