//! Brightness service for backlight control.
//!
//! This module provides a reactive subscriber for monitoring and controlling
//! display backlight brightness. Uses udev for device discovery and change
//! monitoring, and D-Bus (systemd-logind) for unprivileged brightness control.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};

use anyhow::Result;
use futures_signals::signal::Mutable;
use tokio::io::unix::AsyncFd;
use tracing::{debug, info, warn};
use zbus::proxy;

use crate::Percent;
use crate::core::MutableExt;
use crate::jobs::JobQueue;
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};

/// Brightness data state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrightnessData {
    /// Current brightness value (raw).
    pub current: u32,
    /// Maximum brightness value.
    pub max: u32,
}

impl BrightnessData {
    pub fn percentage(&self) -> Percent {
        if self.max == 0 {
            Percent::default()
        } else {
            Percent::from_ratio(self.current as f64 / self.max as f64)
        }
    }
}

crate::memory::heap_size!(BrightnessData);

/// Commands for controlling brightness.
#[derive(Debug, Clone)]
pub enum BrightnessCommand {
    /// Set brightness to an absolute value.
    Set(u32),
    /// Set brightness as a percentage (0-100).
    SetPercent(Percent),
    /// Increase brightness by a percentage.
    Increase(u8),
    /// Decrease brightness by a percentage.
    Decrease(u8),
}

/// Event-driven brightness subscriber.
///
/// This subscriber monitors backlight brightness changes using udev
/// and provides reactive state updates through `futures_signals`.
/// No backlight device leaves the service `Unavailable`: that status is the
/// one place availability lives.
#[derive(Debug, Clone)]
pub struct BrightnessSubscriber {
    core: crate::ServiceCore<BrightnessData, BrightnessCommand>,
}

impl std::ops::Deref for BrightnessSubscriber {
    type Target = crate::ServiceCore<BrightnessData, BrightnessCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl Default for BrightnessSubscriber {
    fn default() -> Self {
        Self {
            // A slider drag only needs its last absolute value.
            core: crate::ServiceCore::with_jobs(JobQueue::new("Brightness").coalesce(
                |older, newer| {
                    use BrightnessCommand::{Set, SetPercent};
                    matches!(older, Set(_) | SetPercent(_))
                        && matches!(newer, Set(_) | SetPercent(_))
                },
            )),
        }
    }
}

impl BrightnessSubscriber {
    /// Create a new brightness subscriber. Device discovery and monitoring
    /// happen in [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Commands run one at a time, and each one leaves its value in `data`
    /// before the next starts, so relative steps build on each other
    /// instead of all reading the same `current`.
    async fn execute(&self, command: BrightnessCommand, device_name: &str) -> Result<()> {
        let (max, current, percent) = {
            let data = self.data.lock_ref();
            (data.max, data.current, data.percentage())
        };
        let raw = |percent: Percent| (percent.ratio() * max as f64).round() as u32;

        let new_value = match command {
            BrightnessCommand::Set(v) => v.min(max),
            BrightnessCommand::SetPercent(p) => raw(p),
            BrightnessCommand::Increase(p) => raw(percent.step(p.into())),
            // Never down to 0: a dark backlight cannot show the way back.
            BrightnessCommand::Decrease(p) => raw(percent.step(-f64::from(p))).max(1),
        };

        // Skip if no change needed
        if new_value == current {
            return Ok(());
        }

        debug!(
            "Setting brightness to {} (device: {})",
            new_value, device_name
        );

        let conn = crate::bus::system().await?;
        let proxy = BrightnessCtrlProxy::new(&conn).await?;
        proxy
            .set_brightness("backlight", device_name, new_value)
            .await?;

        // Immediately update internal state (optimistic update)
        // This prevents race conditions when clicking buttons rapidly
        self.data.update_if_changed(|data| data.current = new_value);

        Ok(())
    }
}

impl ManagedService for BrightnessSubscriber {
    fn name(&self) -> &'static str {
        "Brightness"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    fn start(&self) {
        let device = find_backlight_device();
        let name = device
            .as_ref()
            .and_then(|path| Some(path.file_name()?.to_str()?.to_string()));
        let (Some(device_path), Some(name)) = (device, name) else {
            warn!("No backlight device found");
            self.lifecycle.begin();
            self.lifecycle.set_unavailable();
            return;
        };

        let data = self.data.clone();
        self.begin(
            (self.clone(), name),
            |(this, name), command, _| async move { this.execute(command, &name).await },
        )
        .supervise(self.name(), move |token| {
            run(data.clone(), device_path.clone(), token)
        });
    }
}

// D-Bus proxy for systemd-logind brightness control.
#[proxy(
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1/session/auto",
    interface = "org.freedesktop.login1.Session"
)]
trait BrightnessCtrl {
    /// Set the brightness of a backlight device.
    fn set_brightness(&self, subsystem: &str, name: &str, value: u32) -> zbus::Result<()>;
}

/// Find the backlight device path using udev.
fn find_backlight_device() -> Option<PathBuf> {
    let mut enumerator = udev::Enumerator::new().ok()?;
    enumerator.match_subsystem("backlight").ok()?;

    enumerator
        .scan_devices()
        .ok()?
        .find(|d| d.subsystem().and_then(|s| s.to_str()) == Some("backlight"))
        .map(|d| d.syspath().to_path_buf())
}

/// Read brightness data from sysfs.
fn read_brightness(device_path: &Path) -> Result<BrightnessData> {
    let max = std::fs::read_to_string(device_path.join("max_brightness"))?
        .trim()
        .parse()?;
    let current = std::fs::read_to_string(device_path.join("actual_brightness"))?
        .trim()
        .parse()?;
    Ok(BrightnessData { current, max })
}

/// One run: read the backlight, then follow its udev change events.
async fn run(data: Mutable<BrightnessData>, device_path: PathBuf, token: RunToken) -> Result<()> {
    // libudev is `!Send`, so it only sets up the socket: the subsystem filter
    // lives on the kernel socket, which the duplicated fd keeps open.
    let fd = udev::MonitorBuilder::new()?
        .match_subsystem("backlight")?
        .listen()?
        .as_fd()
        .try_clone_to_owned()?;
    // SAFETY: the `File` owns the fd and lives inside the `AsyncFd`, which never swaps it.
    let mut socket = unsafe { AsyncFd::register(File::from(fd)) }?;

    // Read after subscribing, so a change in between is not lost.
    let initial = read_brightness(&device_path)?;
    info!("Brightness: {} (max: {})", initial.current, initial.max);
    data.update_if_changed(|d| *d = initial);
    token.active();

    // Every message is a backlight event; the content is not needed.
    let mut buf = [0u8; 8192];
    loop {
        let mut guard = socket.readable_mut().await?;
        while let Ok(read) = guard.try_io(|socket| socket.get_mut().read(&mut buf)) {
            read?;
        }
        if let Ok(new_data) = read_brightness(&device_path)
            && data.update_if_changed(|data| data.current = new_data.current)
        {
            debug!("Brightness changed: {}", new_data.current);
        }
    }
}
