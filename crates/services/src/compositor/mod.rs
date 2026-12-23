//! Compositor service for workspace and monitor management.
//!
//! This module provides an event-driven subscriber for monitoring compositor state
//! (workspaces, monitors, active window, keyboard layout) and executing commands.
//! It supports multiple compositor backends (Hyprland, Niri, Mango).
//!
//! Uses incremental updates with direct Mutable mutation for efficiency.

pub mod hyprland;
pub mod mango;
pub mod niri;
pub mod types;

use anyhow::Result;
use futures_signals::signal::Mutable;
use tracing::info;

use crate::ServiceCore;
use crate::core::MutableExt;
use crate::jobs::JobQueue;
use crate::lifecycle::{Lifecycle, ManagedService, ServiceMode};
use crate::memory::heap_size;
pub use types::{
    CompositorBackend, CompositorCommand, CompositorState, Monitor, Window, WindowGeometry,
    Workspace,
};

/// The layers of the shell that never take the keyboard, by namespace.
pub const PASSIVE_LAYERS: [&str; 6] = [
    "bar",
    "dock",
    "frame",
    "frame-exclusion",
    "osd",
    "notification-popup",
];

heap_size!(WindowGeometry);
heap_size!(Workspace { name, monitor });
heap_size!(Monitor { name });
heap_size!(Window {
    id,
    app_id,
    title,
    monitor,
    geometry
});
heap_size!(CompositorState {
    workspaces,
    monitors,
    focused_monitor,
    windows,
    keyboard_layout,
    submap
});

/// Event-driven compositor subscriber.
///
/// This subscriber monitors compositor state (workspaces, monitors, windows)
/// and provides reactive state updates through `futures_signals`.
///
/// Uses incremental updates - only the changed fields are updated on each event,
/// rather than refetching the entire state.
#[derive(Debug, Clone)]
pub struct CompositorSubscriber {
    core: ServiceCore<CompositorState, CompositorCommand>,
    backend: CompositorBackend,
}

impl std::ops::Deref for CompositorSubscriber {
    type Target = ServiceCore<CompositorState, CompositorCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl CompositorSubscriber {
    /// Create a new compositor subscriber and start monitoring.
    ///
    /// Automatically detects the running compositor backend.
    /// Returns an error if no supported compositor is detected.
    pub async fn new() -> Result<Self> {
        let backend = detect_backend().ok_or_else(|| {
            anyhow::anyhow!("No supported compositor detected (Hyprland, Niri or Mango)")
        })?;

        info!("Detected compositor backend: {}", backend.name());

        let this = Self {
            core: ServiceCore {
                data: Mutable::new(fetch_full_state(backend)?),
                lifecycle: Lifecycle::new(ServiceMode::Eager),
                jobs: JobQueue::new("Compositor"),
            },
            backend,
        };
        this.start();
        Ok(this)
    }

    /// Get the detected compositor backend.
    pub fn backend(&self) -> CompositorBackend {
        self.backend
    }

    /// The id of the window that gets the keys, asked now, blocking: the state
    /// is late by an event. On Hyprland, `None` when the session lock or a
    /// layer can get them instead.
    pub fn focused_now(&self) -> Option<String> {
        if self.backend == CompositorBackend::Hyprland {
            let window = hyprland::reachable_window(hyprland::request)?;
            return (!self.data.lock_ref().layer_over_focus).then_some(window);
        }
        let state = fetch_full_state(self.backend).ok()?;
        state.active_window().map(|window| window.id.clone())
    }

    /// Refetch the full state, blocking. Hyprland and Niri send no event with
    /// the new size of a monitor.
    pub fn refresh(&self) -> Result<()> {
        if self.backend == CompositorBackend::Niri {
            return niri::refresh(&self.data);
        }
        let mut state = fetch_full_state(self.backend)?;
        self.data.update_if_changed(|d| {
            if self.backend == CompositorBackend::Hyprland {
                hyprland::keep_unsent(d, &mut state);
            }
            *d = state;
        });
        Ok(())
    }
}

impl ManagedService for CompositorSubscriber {
    fn name(&self) -> &'static str {
        "Compositor"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    /// Every backend's IPC is a blocking socket round trip (two on Mango for
    /// a workspace switch), so commands run on the blocking pool, in order.
    fn start(&self) {
        let token = self.begin(self.backend, |backend, command, _| async move {
            tokio::task::spawn_blocking(move || execute(backend, command)).await?
        });
        let data = self.data.clone();
        match self.backend {
            CompositorBackend::Hyprland => hyprland::start_listener(data, token),
            CompositorBackend::Niri => niri::start_listener(data, token),
            CompositorBackend::Mango => mango::start_listener(data, token),
        }
    }

    /// The shell has no meaning without a compositor connection, so it is
    /// started by [`CompositorSubscriber::new`] and shown read-only.
    fn controllable(&self) -> bool {
        false
    }
}

fn fetch_full_state(backend: CompositorBackend) -> Result<CompositorState> {
    match backend {
        CompositorBackend::Hyprland => hyprland::fetch_full_state(),
        CompositorBackend::Niri => niri::fetch_full_state(),
        CompositorBackend::Mango => mango::fetch_full_state(),
    }
}

/// Run one command against the backend (blocking IPC).
fn execute(backend: CompositorBackend, command: CompositorCommand) -> Result<()> {
    match backend {
        CompositorBackend::Hyprland => hyprland::execute_command(command),
        CompositorBackend::Niri => niri::execute_command(command),
        CompositorBackend::Mango => mango::execute_command(command),
    }
}

/// Detect which compositor backend is available.
pub(crate) fn detect_backend() -> Option<CompositorBackend> {
    if hyprland::is_available() {
        Some(CompositorBackend::Hyprland)
    } else if niri::is_available() {
        Some(CompositorBackend::Niri)
    } else if mango::is_available() {
        Some(CompositorBackend::Mango)
    } else {
        None
    }
}
