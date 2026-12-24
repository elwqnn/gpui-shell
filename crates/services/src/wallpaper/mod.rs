//! Wallpaper service with pluggable engine support.
//!
//! Manages wallpaper setting via external tools. Currently supports `awww`.
//! Spawns the daemon on startup and provides commands to set wallpapers.

use std::path::PathBuf;

use anyhow::Context;
use tracing::debug;

use crate::core::MutableExt;
use crate::jobs::JobQueue;
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};

/// Supported wallpaper engines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WallpaperEngine {
    #[default]
    Awww,
}

/// Current wallpaper state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WallpaperData {
    /// Path to the currently set wallpaper, if known.
    pub current: Option<PathBuf>,
    /// Active wallpaper engine.
    pub engine: WallpaperEngine,
}

crate::memory::heap_size!(WallpaperEngine);
crate::memory::heap_size!(WallpaperData { current });

/// Commands for the wallpaper service.
#[derive(Debug, Clone)]
pub enum WallpaperCommand {
    /// Set wallpaper to the given image path.
    SetWallpaper(PathBuf),
}

/// Reactive wallpaper subscriber.
#[derive(Debug, Clone)]
pub struct WallpaperSubscriber {
    core: crate::ServiceCore<WallpaperData, WallpaperCommand>,
}

impl std::ops::Deref for WallpaperSubscriber {
    type Target = crate::ServiceCore<WallpaperData, WallpaperCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl Default for WallpaperSubscriber {
    fn default() -> Self {
        Self {
            core: crate::ServiceCore::with_jobs(
                // Clicking through the picker only needs the last pick applied.
                JobQueue::new("Wallpaper").coalesce(|_, _| true),
            ),
        }
    }
}

impl WallpaperSubscriber {
    /// Create a new wallpaper subscriber. The daemon is spawned by
    /// [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }

    async fn execute(&self, command: WallpaperCommand) -> anyhow::Result<()> {
        match command {
            WallpaperCommand::SetWallpaper(path) => {
                let shown = path.clone();
                tokio::task::spawn_blocking(move || set_wallpaper_awww(&shown)).await??;
                self.data
                    .update_if_changed(|data| data.current = Some(path));
            }
        }
        Ok(())
    }
}

impl ManagedService for WallpaperSubscriber {
    fn name(&self) -> &'static str {
        "Wallpaper"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    /// Stopping only detaches the shell: `awww-daemon` is an external process
    /// and keeps the current wallpaper up.
    fn start(&self) {
        self.begin(self.clone(), |this, command, _| async move {
            this.execute(command).await
        })
        .supervise_blocking(self.name(), start_daemon);
    }
}

/// Start the awww daemon if it's not already running.
fn start_daemon(token: &RunToken) -> anyhow::Result<()> {
    match crate::process::output("awww", &["query"]) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            anyhow::bail!("awww is not installed")
        }
        Ok(output) if output.status.success() => debug!("awww daemon already running"),
        _ => {
            debug!("Starting awww daemon");
            crate::process::spawn("awww-daemon", &[] as &[&str]).context("starting awww-daemon")?;
        }
    }
    token.active();
    Ok(())
}

/// Set wallpaper using awww, waiting for it so the child is reaped and a
/// failure is reported instead of assumed away.
fn set_wallpaper_awww(path: &std::path::Path) -> anyhow::Result<()> {
    let output = crate::process::output(
        "awww",
        &[
            "img",
            &path.to_string_lossy(),
            "--transition-type",
            "fade",
            "--transition-duration",
            "1",
        ],
    )?;
    anyhow::ensure!(
        output.status.success(),
        "awww img exited with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    debug!("Wallpaper set to: {}", path.display());
    Ok(())
}
