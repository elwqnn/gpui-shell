//! Hyprland compositor backend.
//!
//! This module provides integration with the Hyprland compositor via its IPC socket.
//! Uses incremental updates with direct Mutable mutation for efficiency.

use crate::lifecycle::RunToken;
use anyhow::{Context, Result};
use futures_signals::signal::Mutable;
use hyprland::{
    data::{Devices, Keyboard},
    error::HyprError,
    event_listener::EventListener,
    prelude::*,
};
use itertools::Itertools;
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    hash::{BuildHasher, BuildHasherDefault, DefaultHasher},
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::{Duration, Instant},
};
use tracing::{debug, info};

use super::types::{CompositorCommand, CompositorState, Monitor, Workspace};

/// Check if Hyprland is available (running).
pub fn is_available() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}

/// A workspace, or a reference to one, as Hyprland reports it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct HyprWorkspace {
    /// Hyprland 0.57 sends no id for special and named workspaces.
    id: Option<i32>,
    name: String,
    monitor: String,
    #[serde(rename = "monitorID")]
    monitor_id: Option<i128>,
    windows: u16,
}

impl HyprWorkspace {
    /// The id, else a stable negative id from the name, else 0 for no workspace.
    fn id(&self) -> i32 {
        match self.id {
            Some(id) => id,
            None if self.name.is_empty() => 0,
            None => {
                -1 - (BuildHasherDefault::<DefaultHasher>::default().hash_one(&self.name) >> 33)
                    as i32
            }
        }
    }

    fn is_special(&self) -> bool {
        // No id means special or named, hidden like before.
        self.id.is_none_or(|id| id < 0)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HyprMonitor {
    id: i128,
    name: String,
    active_workspace: HyprWorkspace,
    special_workspace: HyprWorkspace,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    scale: f32,
}

/// Defaults let `activewindow` parse its `{}` reply when no window has focus.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct HyprClient {
    address: String,
    at: (i32, i32),
    size: (i32, i32),
    workspace: HyprWorkspace,
    monitor: Option<i128>,
    class: String,
    title: String,
    pid: i32,
    /// -1 for a window that never had focus.
    #[serde(rename = "focusHistoryID")]
    focus_history_id: Option<i64>,
}

#[derive(Deserialize)]
struct HyprLock {
    locked: bool,
}

/// Send one request as `hyprctl -j` does and return the reply.
pub fn request(command: &str) -> Result<String> {
    let path =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR not set")?)
            .join("hypr")
            .join(
                std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")
                    .context("HYPRLAND_INSTANCE_SIGNATURE not set")?,
            )
            .join(".socket.sock");
    let mut stream = UnixStream::connect(path)?;
    stream.write_all(format!("j/{command}").as_bytes())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply)
}

/// Run a query. The crate's types need workspace ids that Hyprland 0.57 omits.
fn query<T: DeserializeOwned>(command: &str) -> Result<T> {
    Ok(serde_json::from_str(&request(command)?)?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HyprStatus {
    config_provider: String,
}

/// Whether `dispatch` takes Lua. Versions before Lua do not know `status`.
fn takes_lua() -> bool {
    query::<HyprStatus>("status").is_ok_and(|status| status.config_provider == "lua")
}

/// The request for `command`. A Lua `dispatch` evaluates its argument, so each
/// string goes in as an escaped literal: `{:?}` gives one that Lua reads too.
fn command_request(command: &CompositorCommand, lua: bool) -> String {
    use CompositorCommand::*;
    match (command, lua) {
        (NextKeyboardLayout, _) => "switchxkblayout all next".into(),
        (FocusWorkspace(id), false) => format!("dispatch workspace {id}"),
        (FocusWorkspace(id), true) => format!("dispatch hl.dsp.focus({{ workspace = {id} }})"),
        (FocusSpecialWorkspace(name), false) => format!("dispatch workspace special:{name}"),
        (FocusSpecialWorkspace(name), true) => {
            let target = format!("special:{name}");
            format!("dispatch hl.dsp.focus({{ workspace = {target:?} }})")
        }
        (ToggleSpecialWorkspace(name), false) => format!("dispatch togglespecialworkspace {name}"),
        (ToggleSpecialWorkspace(name), true) => {
            format!("dispatch hl.dsp.workspace.toggle_special({name:?})")
        }
        (FocusMonitor(id), false) => format!("dispatch focusmonitor {id}"),
        (FocusMonitor(id), true) => format!("dispatch hl.dsp.focus({{ monitor = {id} }})"),
        (ScrollWorkspace(dir), lua) => {
            let step = if *dir > 0 { "+1" } else { "-1" };
            if lua {
                format!("dispatch hl.dsp.focus({{ workspace = {step:?} }})")
            } else {
                format!("dispatch workspace {step}")
            }
        }
        (FocusWindow(id), false) => format!("dispatch focuswindow address:{id}"),
        (FocusWindow(id), true) => {
            let window = format!("address:{id}");
            format!("dispatch hl.dsp.focus({{ window = {window:?} }})")
        }
        (CloseWindow(id), false) => format!("dispatch closewindow address:{id}"),
        (CloseWindow(id), true) => {
            let window = format!("address:{id}");
            format!("dispatch hl.dsp.window.close({{ window = {window:?} }})")
        }
    }
}

/// Map a Hyprland client into our generic `Window`, resolving its
/// monitor id to a name via the already-fetched monitor list.
fn map_client(c: HyprClient, monitors: &[super::types::Monitor]) -> super::types::Window {
    let monitor = c
        .monitor
        .and_then(|id| monitors.iter().find(|m| m.id == id))
        .map(|m| m.name.clone())
        .unwrap_or_default();

    super::types::Window {
        id: c.address,
        app_id: c.class,
        title: c.title,
        monitor,
        workspace_id: c.workspace.id(),
        is_focused: false,
        focus_order: c.focus_history_id.and_then(|id| u32::try_from(id).ok()),
        is_minimized: false,
        is_urgent: false,
        pid: u32::try_from(c.pid).ok(),
        geometry: Some(super::types::WindowGeometry {
            x: c.at.0,
            y: c.at.1,
            width: c.size.0 as u32,
            height: c.size.1 as u32,
        }),
    }
}

/// Replace the window list with fresh clients, keeping focus and urgency,
/// which clients do not carry.
fn replace_windows(state: &mut CompositorState, clients: Vec<HyprClient>) {
    let old = std::mem::take(&mut state.windows);
    state.windows = clients
        .into_iter()
        .map(|c| {
            let mut w = map_client(c, &state.monitors);
            if let Some(o) = old.iter().find(|o| o.id == w.id) {
                w.is_focused = o.is_focused;
                w.is_urgent = o.is_urgent && !o.is_focused;
            }
            w
        })
        .collect();
}

/// wtype and input methods type through a virtual keyboard with a keymap of its own.
fn is_virtual(keyboard: &str) -> bool {
    keyboard.starts_with("hl-virtual-keyboard")
}

/// The real keyboard in use, else any real one: Hyprland has one main
/// keyboard, and it is the virtual one while that types.
fn main_keyboard(keyboards: &[Keyboard]) -> Option<&Keyboard> {
    let real = || keyboards.iter().filter(|k| !is_virtual(&k.name));
    real().find(|k| k.main).or_else(|| real().next())
}

/// Whether a layout event of `keyboard` changes the layout in use.
fn follows_layout_of(keyboard: &str, keyboards: &[Keyboard]) -> bool {
    !is_virtual(keyboard)
        && keyboards
            .iter()
            .find(|k| k.main && !is_virtual(&k.name))
            .is_none_or(|main| main.name == keyboard)
}

/// Put `id` first in the focus order: a focus event does not carry the order.
fn focus_first(windows: &mut [super::types::Window], id: &str) {
    let Some(old) = windows.iter().find(|w| w.id == id).map(|w| w.focus_order) else {
        return;
    };
    for w in windows {
        if w.id == id {
            w.focus_order = Some(0);
        } else if let Some(order) = &mut w.focus_order
            && old.is_none_or(|old| *order < old)
        {
            *order += 1;
        }
    }
}

/// Apply an `activewindow` event: the id, then the class and the title. It
/// also comes for a new title, which says nothing about the keyboard.
fn focus_window(state: &mut CompositorState, window: Option<(&str, (&str, &str))>) {
    let renamed = window.is_some_and(|(id, (class, title))| {
        let mut windows = state.windows.iter();
        windows.any(|w| w.is_focused && w.id == id && (w.title != title || w.app_id != class))
    });
    state.layer_over_focus &= renamed;
    if let Some((id, _)) = window {
        focus_first(&mut state.windows, id);
    }
    for w in state.windows.iter_mut() {
        let named = window.filter(|(id, _)| w.id == *id);
        w.is_focused = named.is_some();
        // Hyprland clears urgency once the window is focused.
        w.is_urgent &= !w.is_focused;
        if let Some((_, (class, title))) = named {
            w.title = title.into();
            w.app_id = class.into();
        }
    }
}

/// Make `id` the active workspace of `monitor` (else its own monitor, else
/// the focused one) and focus that monitor.
fn show_workspace(state: &mut CompositorState, id: i32, monitor: Option<&str>) {
    let monitor = monitor
        .map(str::to_string)
        .or_else(|| {
            state
                .workspaces
                .iter()
                .find(|w| w.id == id && !w.monitor.is_empty())
                .map(|w| w.monitor.clone())
        })
        .or_else(|| state.focused_monitor.clone());
    if let Some(m) = monitor
        .as_deref()
        .and_then(|name| state.monitors.iter_mut().find(|m| m.name == name))
    {
        m.active_workspace_id = id;
    }
    // `createworkspace` carries no monitor: the one it is shown on is its own.
    if let (Some(name), Some(ws)) = (
        &monitor,
        state
            .workspaces
            .iter_mut()
            .find(|w| w.id == id && w.monitor.is_empty()),
    ) {
        ws.monitor.clone_from(name);
    }
    state.focused_monitor = monitor;
}

/// Execute a compositor command synchronously.
pub fn execute_command(cmd: CompositorCommand) -> Result<()> {
    let reply = request(&command_request(&cmd, takes_lua()))?;
    anyhow::ensure!(reply == "ok", "Hyprland refused the command: {reply}");
    Ok(())
}

/// The id of the focused window, `None` while the session is locked: the lock
/// has the keyboard, and `activewindow` does not show it.
pub fn unlocked_window(ask: impl Fn(&str) -> Result<String>) -> Option<String> {
    let lock: HyprLock = serde_json::from_str(&ask("locked").ok()?).ok()?;
    let window: HyprClient = serde_json::from_str(&ask("activewindow").ok()?).ok()?;
    (!lock.locked && !window.address.is_empty()).then_some(window.address)
}

/// Fetch the complete compositor state from Hyprland.
/// Used for initial state and occasional full refresh.
pub fn fetch_full_state() -> Result<CompositorState> {
    let workspaces = query::<Vec<HyprWorkspace>>("workspaces")?
        .into_iter()
        .sorted_by_key(|w| w.id())
        .map(|w| Workspace {
            id: w.id(),
            index: w.id(),
            is_special: w.is_special(),
            name: w.name,
            monitor: w.monitor,
            monitor_id: w.monitor_id,
            windows: w.windows,
        })
        .collect();

    let monitors: Vec<Monitor> = query::<Vec<HyprMonitor>>("monitors all")?
        .into_iter()
        .map(|m| Monitor {
            id: m.id,
            name: m.name,
            active_workspace_id: m.active_workspace.id(),
            special_workspace_id: m.special_workspace.id(),
            width: m.width,
            height: m.height,
            x: m.x,
            y: m.y,
            scale: m.scale,
        })
        .collect();

    let mut windows: Vec<super::types::Window> = query::<Vec<HyprClient>>("clients")?
        .into_iter()
        .map(|c| map_client(c, &monitors))
        .collect();

    let focused_monitor = query::<HyprWorkspace>("activeworkspace")
        .ok()
        .map(|w| w.monitor)
        .filter(|m| !m.is_empty());

    let focused = query::<HyprClient>("activewindow")
        .ok()
        .map(|w| w.address)
        .filter(|a| !a.is_empty());
    for w in windows.iter_mut() {
        w.is_focused = focused.as_ref() == Some(&w.id);
    }

    let keyboard_layout = Devices::get()
        .ok()
        .and_then(|d| main_keyboard(&d.keyboards).map(|k| k.active_keymap.clone()))
        .unwrap_or_else(|| "Unknown".to_string());

    Ok(CompositorState {
        workspaces,
        monitors,
        focused_monitor,
        windows,
        keyboard_layout,
        submap: None,
        // Unknown until the next focus event.
        layer_over_focus: true,
    })
}

/// Follow Hyprland's event socket on a dedicated thread. The socket closing
/// fails the attempt, and the retry refetches whatever it missed.
pub fn start_listener(data: Mutable<CompositorState>, token: RunToken) {
    let mut resync = false;
    token.supervise_blocking("Hyprland", move |token| {
        loop {
            if std::mem::replace(&mut resync, true) {
                resync_state(&data, token)?;
            }
            token.active();
            let started = Instant::now();
            let result = run_listener(&data, token);
            if !token.alive() {
                return Ok(());
            }
            match result {
                // The crate fails on 0.57 workspace events that send a name in place of an id.
                Err(err)
                    if matches!(
                        err.downcast_ref::<HyprError>(),
                        Some(HyprError::Internal(_))
                    ) =>
                {
                    debug!("Resyncing after an unparsed Hyprland event: {err:#}");
                    if started.elapsed() < RESYNC_GAP && !token.sleep_blocking(RESYNC_GAP) {
                        return Ok(());
                    }
                }
                Err(err) => return Err(err),
                Ok(()) => anyhow::bail!("Hyprland event socket closed"),
            }
        }
    });
}

/// Least time between two resyncs after unparsed events.
const RESYNC_GAP: Duration = Duration::from_millis(500);

/// Copy to a refetched `state` what only events carry.
pub fn keep_unsent(old: &CompositorState, state: &mut CompositorState) {
    state.submap.clone_from(&old.submap);
    state.layer_over_focus = old.layer_over_focus;
    for w in state.windows.iter_mut() {
        w.is_urgent = old.windows.iter().any(|o| o.is_urgent && o.id == w.id);
    }
}

/// Refetch the full state after a gap in the events.
fn resync_state(data: &Mutable<CompositorState>, token: &RunToken) -> Result<()> {
    let mut state = fetch_full_state()?;
    token.write(data, |old| {
        keep_unsent(old, &mut state);
        state.layer_over_focus = true;
        *old = state;
    });
    Ok(())
}

/// Refetch window counts and clients, which close and move events do not carry.
fn sync_windows(data: &Mutable<CompositorState>, token: &RunToken) {
    let Ok(workspaces) = query::<Vec<HyprWorkspace>>("workspaces") else {
        return;
    };
    let clients = query::<Vec<HyprClient>>("clients").ok();
    token.write(data, |state| {
        for ws_data in workspaces {
            if let Some(ws) = state.workspaces.iter_mut().find(|w| w.id == ws_data.id()) {
                ws.windows = ws_data.windows;
            }
        }
        if let Some(clients) = clients {
            replace_windows(state, clients);
        }
    });
}

/// Refetch each monitor's special workspace.
fn sync_special(data: &Mutable<CompositorState>, token: &RunToken) {
    if let Ok(monitors) = query::<Vec<HyprMonitor>>("monitors all") {
        token.write(data, |state| {
            for mon_data in monitors {
                if let Some(mon) = state.monitors.iter_mut().find(|m| m.name == mon_data.name) {
                    mon.special_workspace_id = mon_data.special_workspace.id();
                }
            }
        });
    }
}

/// Apply events until the socket closes or the run is cancelled, which
/// drops the read at once.
fn run_listener(data: &Mutable<CompositorState>, token: &RunToken) -> Result<()> {
    info!("Starting Hyprland event listener (incremental updates)");

    let mut listener = EventListener::new();

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_workspace_changed_handler(move |evt| {
            debug!("Workspace changed: {:?}", evt.name);
            token.write(&data, |state| show_workspace(state, evt.id, None));
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_workspace_added_handler(move |evt| {
            debug!("Workspace added: {:?}", evt.name);
            token.write(&data, |state| {
                if !state.workspaces.iter().any(|w| w.id == evt.id) {
                    state.workspaces.push(Workspace {
                        id: evt.id,
                        index: evt.id,
                        name: evt.name.to_string(),
                        monitor: String::new(), // Will be updated by monitor events
                        monitor_id: None,
                        windows: 0,
                        is_special: evt.id < 0,
                    });
                    state.workspaces.sort_by_key(|w| w.id);
                }
            });
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_workspace_deleted_handler(move |evt| {
            debug!("Workspace deleted: {:?}", evt.name);
            token.write(&data, |state| state.workspaces.retain(|w| w.id != evt.id));
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_workspace_moved_handler(move |evt| {
            debug!("Workspace {} moved to monitor {}", evt.id, evt.monitor);
            token.write(&data, |state| {
                if let Some(ws) = state.workspaces.iter_mut().find(|w| w.id == evt.id) {
                    ws.monitor = evt.monitor;
                }
            });
        });
    }

    // Also fires when the focused window's title changes.
    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_active_window_changed_handler(move |evt| {
            debug!("Active window changed: {:?}", evt);
            let address = evt.as_ref().map(|w| w.address.to_string());
            // Focus can land before `openwindow` brings the window in.
            let unknown = address
                .as_ref()
                .is_some_and(|a| !data.lock_ref().windows.iter().any(|w| &w.id == a));
            let clients = unknown
                .then(|| query::<Vec<HyprClient>>("clients").ok())
                .flatten();
            token.write(&data, |state| {
                if let Some(clients) = clients {
                    replace_windows(state, clients);
                }
                let named = evt.as_ref().map(|w| (w.class.as_str(), w.title.as_str()));
                focus_window(state, address.as_deref().zip(named));
            });
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_layer_opened_handler(move |namespace| {
            debug!("Layer opened: {namespace}");
            token.write(&data, |state| state.layer_over_focus = true);
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_urgent_state_changed_handler(move |address| {
            debug!("Urgent window: {}", address);
            let address = address.to_string();
            token.write(&data, |state| {
                if let Some(w) = state
                    .windows
                    .iter_mut()
                    .find(|w| w.id == address && !w.is_focused)
                {
                    w.is_urgent = true;
                }
            });
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_window_opened_handler(move |evt| {
            debug!(
                "Window opened: {} on workspace {:?}",
                evt.window_class, evt.workspace_name
            );
            let clients = query::<Vec<HyprClient>>("clients").ok();
            token.write(&data, |state| {
                if let Some(ws) = state
                    .workspaces
                    .iter_mut()
                    .find(|w| w.name == evt.workspace_name)
                {
                    ws.windows = ws.windows.saturating_add(1);
                }
                if let Some(clients) = clients {
                    replace_windows(state, clients);
                }
            });
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_window_closed_handler(move |_evt| {
            debug!("Window closed");
            sync_windows(&data, &token);
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_window_moved_handler(move |evt| {
            debug!("Window moved to workspace {}", evt.workspace_name);
            sync_windows(&data, &token);
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_active_monitor_changed_handler(move |evt| {
            debug!(
                "Active monitor changed: {} workspace {:?}",
                evt.monitor_name, evt.workspace_name
            );
            let ws_name = evt.workspace_name.as_ref().map(ToString::to_string);
            token.write(&data, |state| {
                let ws_id = ws_name
                    .and_then(|name| state.workspaces.iter().find(|w| w.name == name))
                    .map(|w| w.id);
                match ws_id {
                    Some(id) => show_workspace(state, id, Some(&evt.monitor_name)),
                    None => state.focused_monitor = Some(evt.monitor_name),
                }
            });
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_sub_map_changed_handler(move |submap| {
            debug!("Submap changed: {}", submap);
            token.write(&data, |state| {
                state.submap = (!submap.is_empty()).then_some(submap);
            });
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_layout_changed_handler(move |evt| {
            debug!("Keyboard layout changed: {evt:?}");
            let keyboards = Devices::get().map(|d| d.keyboards).unwrap_or_default();
            if !follows_layout_of(&evt.keyboard_name, &keyboards) {
                return;
            }
            token.write(&data, |state| state.keyboard_layout = evt.layout_name);
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_changed_special_handler(move |evt| {
            debug!("Special workspace changed: {:?}", evt.workspace_name);
            sync_special(&data, &token);
        });
    }

    {
        let (data, token) = (data.clone(), token.clone());
        listener.add_special_removed_handler(move |_evt| {
            debug!("Special workspace removed");
            sync_special(&data, &token);
        });
    }

    let events = listener.start_listener_async();
    match tokio::runtime::Handle::current().block_on(token.run_until_cancelled(events)) {
        Some(result) => Ok(result?),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> HyprWorkspace {
        HyprWorkspace {
            name: name.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn workspaces_parse_with_and_without_an_id() {
        let new: Vec<HyprWorkspace> = serde_json::from_str(
            r#"[
                {"address": "1", "id": 1, "type": "normal", "name": "1", "monitor": "DP-1", "monitorID": 0, "windows": 2},
                {"address": "special:special", "type": "special", "name": "special:special", "monitor": "DP-1", "monitorID": 0, "windows": 1},
                {"address": "notes", "type": "normal", "name": "notes", "monitor": "DP-1", "monitorID": 0, "windows": 0}
            ]"#,
        )
        .unwrap();
        assert_eq!((new[0].id(), new[0].is_special()), (1, false));
        assert!(new[1].id() < 0 && new[1].is_special());
        assert_eq!((new[1].monitor.as_str(), new[1].windows), ("DP-1", 1));
        assert!(new[2].id() < 0 && new[2].is_special());

        let old: Vec<HyprWorkspace> = serde_json::from_str(
            r#"[
                {"id": 1, "name": "1", "monitor": "DP-1", "monitorID": 0, "windows": 2},
                {"id": -99, "name": "special:special", "monitor": "DP-1", "monitorID": 0, "windows": 1}
            ]"#,
        )
        .unwrap();
        assert_eq!((old[0].id(), old[0].is_special()), (1, false));
        assert_eq!((old[1].id(), old[1].is_special()), (-99, true));

        assert_ne!(named("special:a").id(), named("special:b").id());
    }

    #[test]
    fn monitors_parse_with_and_without_a_special_workspace_id() {
        let special_id = |special: &str| {
            let monitors: Vec<HyprMonitor> = serde_json::from_str(&format!(
                r#"[{{"id": 0, "name": "DP-1", "activeWorkspace": {{"id": 1, "name": "1"}},
                    "specialWorkspace": {special}, "width": 1920, "height": 1080, "x": 0, "y": 0, "scale": 1.0}}]"#
            ))
            .unwrap();
            assert_eq!(monitors[0].active_workspace.id(), 1);
            monitors[0].special_workspace.id()
        };

        assert_eq!(special_id(r#"{"address": "", "type": "", "name": ""}"#), 0);
        assert_eq!(
            special_id(
                r#"{"address": "special:special", "type": "special", "name": "special:special"}"#
            ),
            named("special:special").id()
        );
        assert_eq!(special_id(r#"{"id": 0, "name": ""}"#), 0);
        assert_eq!(special_id(r#"{"id": -99, "name": "special:special"}"#), -99);
    }

    #[test]
    fn clients_parse_with_and_without_a_workspace_id() {
        let workspace_id = |workspace: &str| {
            let clients: Vec<HyprClient> = serde_json::from_str(&format!(
                r#"[{{"address": "0x1", "at": [10, 20], "size": [300, 200], "workspace": {workspace},
                    "monitor": 0, "class": "app", "title": "title", "pid": 1}}]"#
            ))
            .unwrap();
            map_client(clients.into_iter().next().unwrap(), &[]).workspace_id
        };

        assert_eq!(
            workspace_id(
                r#"{"address": "special:special", "type": "special", "name": "special:special"}"#
            ),
            named("special:special").id()
        );
        assert_eq!(
            workspace_id(r#"{"address": "2", "id": 2, "type": "normal", "name": "2"}"#),
            2
        );
        assert_eq!(
            workspace_id(r#"{"id": -99, "name": "special:special"}"#),
            -99
        );

        let none: HyprClient = serde_json::from_str("{}").unwrap();
        assert!(none.address.is_empty());
    }

    #[test]
    fn each_command_has_a_request_for_both_config_providers() {
        use CompositorCommand::*;
        let cases = [
            (
                FocusWorkspace(2),
                "dispatch workspace 2",
                "dispatch hl.dsp.focus({ workspace = 2 })",
            ),
            (
                FocusSpecialWorkspace("magic".into()),
                "dispatch workspace special:magic",
                r#"dispatch hl.dsp.focus({ workspace = "special:magic" })"#,
            ),
            (
                ToggleSpecialWorkspace("magic".into()),
                "dispatch togglespecialworkspace magic",
                r#"dispatch hl.dsp.workspace.toggle_special("magic")"#,
            ),
            (
                FocusMonitor(1),
                "dispatch focusmonitor 1",
                "dispatch hl.dsp.focus({ monitor = 1 })",
            ),
            (
                ScrollWorkspace(3),
                "dispatch workspace +1",
                r#"dispatch hl.dsp.focus({ workspace = "+1" })"#,
            ),
            (
                ScrollWorkspace(-3),
                "dispatch workspace -1",
                r#"dispatch hl.dsp.focus({ workspace = "-1" })"#,
            ),
            (
                NextKeyboardLayout,
                "switchxkblayout all next",
                "switchxkblayout all next",
            ),
            (
                FocusWindow("0x5f".into()),
                "dispatch focuswindow address:0x5f",
                r#"dispatch hl.dsp.focus({ window = "address:0x5f" })"#,
            ),
            (
                CloseWindow("0x5f".into()),
                "dispatch closewindow address:0x5f",
                r#"dispatch hl.dsp.window.close({ window = "address:0x5f" })"#,
            ),
        ];
        for (command, hyprlang, lua) in cases {
            assert_eq!(command_request(&command, false), hyprlang);
            assert_eq!(command_request(&command, true), lua);
        }
    }

    #[test]
    fn a_name_cannot_leave_its_lua_string() {
        let name = "a\"b\\\nc";
        assert_eq!(
            command_request(
                &CompositorCommand::ToggleSpecialWorkspace(name.into()),
                true
            ),
            r#"dispatch hl.dsp.workspace.toggle_special("a\"b\\\nc")"#
        );
    }

    fn keyboards(all: &[(&str, &str, bool)]) -> Vec<Keyboard> {
        all.iter()
            .map(|(name, keymap, main)| {
                serde_json::from_value(serde_json::json!({
                    "address": "0x1", "name": name, "rules": "", "model": "", "layout": "us,fr",
                    "variant": "", "options": "", "active_keymap": keymap, "main": main,
                }))
                .unwrap()
            })
            .collect()
    }

    #[test]
    fn only_the_real_keyboard_in_use_sets_the_layout() {
        let idle = keyboards(&[
            ("power-button", "French", false),
            ("laptop", "English (US)", true),
        ]);
        assert!(follows_layout_of("laptop", &idle));
        assert!(!follows_layout_of("power-button", &idle));
        assert_eq!(main_keyboard(&idle).unwrap().name, "laptop");

        let typing = keyboards(&[
            ("laptop", "English (US)", false),
            ("hl-virtual-keyboard-wtype", "error", true),
        ]);
        assert!(!follows_layout_of("hl-virtual-keyboard-wtype", &typing));
        assert!(follows_layout_of("laptop", &typing));
        assert_eq!(main_keyboard(&typing).unwrap().name, "laptop");
        assert!(main_keyboard(&[]).is_none());
    }

    #[test]
    fn a_layer_has_the_keyboard_until_a_window_gets_the_focus() {
        let mut state = CompositorState {
            windows: ["a", "b"]
                .map(|id| super::super::types::Window {
                    id: id.into(),
                    title: "old".into(),
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        };
        let keyboard = |state: &CompositorState| state.keyboard_window().map(|w| w.id.clone());
        focus_window(&mut state, Some(("a", ("", "old"))));
        assert_eq!(keyboard(&state).as_deref(), Some("a"));

        state.layer_over_focus = true;
        assert_eq!(keyboard(&state), None);
        assert!(state.active_window().is_some());

        focus_window(&mut state, Some(("a", ("", "new"))));
        assert_eq!(keyboard(&state), None, "a new title is no focus");
        assert_eq!(state.windows[0].title, "new");

        focus_window(&mut state, Some(("a", ("", "new"))));
        assert_eq!(keyboard(&state).as_deref(), Some("a"));
        state.layer_over_focus = true;
        focus_window(&mut state, Some(("b", ("", "new"))));
        assert_eq!(keyboard(&state).as_deref(), Some("b"));
        focus_window(&mut state, None);
        assert_eq!(keyboard(&state), None);
    }

    #[test]
    fn the_session_lock_takes_the_keyboard() {
        let answer = |locked: &'static str, window: &'static str| {
            unlocked_window(|command| match command {
                "locked" => Ok(locked.into()),
                "activewindow" => Ok(window.into()),
                _ => anyhow::bail!("unexpected request {command}"),
            })
        };
        let window = r#"{"address": "0x1", "class": "a"}"#;
        assert_eq!(answer(r#"{"locked": false}"#, window), Some("0x1".into()));
        assert_eq!(answer(r#"{"locked": true}"#, window), None);
        assert_eq!(answer(r#"{"locked": false}"#, "{}"), None);
        assert_eq!(answer("unknown request", window), None);
    }

    #[test]
    fn a_focus_event_reorders_the_focus_history() {
        let clients: Vec<HyprClient> = serde_json::from_str(
            r#"[
                {"address": "0xa", "focusHistoryID": 0},
                {"address": "0xb", "focusHistoryID": 1},
                {"address": "0xc", "focusHistoryID": 2},
                {"address": "0xd", "focusHistoryID": -1},
                {"address": "0xe"}
            ]"#,
        )
        .unwrap();
        let mut windows: Vec<_> = clients.into_iter().map(|c| map_client(c, &[])).collect();
        let order = |windows: &[crate::Window]| -> Vec<Option<u32>> {
            windows.iter().map(|w| w.focus_order).collect()
        };
        assert_eq!(order(&windows), [Some(0), Some(1), Some(2), None, None]);

        focus_first(&mut windows, "0xb");
        assert_eq!(order(&windows), [Some(1), Some(0), Some(2), None, None]);
        focus_first(&mut windows, "0xb");
        assert_eq!(order(&windows), [Some(1), Some(0), Some(2), None, None]);
        focus_first(&mut windows, "0xd");
        assert_eq!(order(&windows), [Some(2), Some(1), Some(3), Some(0), None]);
        focus_first(&mut windows, "0xunknown");
        assert_eq!(order(&windows), [Some(2), Some(1), Some(3), Some(0), None]);
    }
}
