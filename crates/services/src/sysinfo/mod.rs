//! System information service for monitoring CPU, memory, disk, and network.
//!
//! This module provides a reactive subscriber for monitoring system resources
//! using the sysinfo crate.

use std::time::{Duration, Instant};

use futures_signals::signal::{Mutable, Signal};
use sysinfo::{Components, Disks, Networks, System};
use tracing::debug;

use crate::lifecycle::{Lifecycle, ManagedService, RunToken};
use crate::memory::heap_size;
use crate::{Percent, Recent};

heap_size!(Sample);
heap_size!(NetworkInfo { ip });
heap_size!(DiskInfo { mount_point });
heap_size!(SysInfoData { disks, network });

/// Network speed and IP data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetworkInfo {
    /// Local IP address.
    pub ip: Option<String>,
    /// Download speed in KB/s.
    pub download_speed: u32,
    /// Upload speed in KB/s.
    pub upload_speed: u32,
}

/// Disk usage data.
#[derive(Debug, Clone, PartialEq)]
pub struct DiskInfo {
    /// Mount point path.
    pub mount_point: String,
    /// Usage percentage (0-100).
    pub usage_percent: u32,
    /// Total space in bytes.
    pub total: u64,
    /// Used space in bytes.
    pub used: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sample {
    pub cpu_usage: u32,
    pub memory_usage: u32,
    pub swap_usage: u32,
    pub temperature: Option<i32>,
    pub network: u32,
}

impl Sample {
    fn of(data: &SysInfoData) -> Self {
        Self {
            cpu_usage: data.cpu_usage,
            memory_usage: data.memory_usage,
            swap_usage: data.swap_usage,
            temperature: data.temperature,
            network: data.network.download_speed + data.network.upload_speed,
        }
    }
}

/// System information data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SysInfoData {
    /// CPU usage percentage (0-100).
    pub cpu_usage: u32,
    /// Memory usage percentage (0-100).
    pub memory_usage: u32,
    /// Total memory in bytes.
    pub memory_total: u64,
    /// Used memory in bytes.
    pub memory_used: u64,
    /// Swap usage percentage (0-100).
    pub swap_usage: u32,
    /// CPU temperature in Celsius.
    pub temperature: Option<i32>,
    /// Disk information.
    pub disks: Vec<DiskInfo>,
    /// Network information.
    pub network: NetworkInfo,
}

/// Event-driven system information subscriber.
///
/// This subscriber monitors system resources via sysinfo
/// and provides reactive state updates through `futures_signals`.
#[derive(Debug, Clone, Default)]
pub struct SysInfoSubscriber {
    core: crate::ServiceCore<SysInfoData, ()>,
    /// Apart from `data`, so a new sample alone does not redraw the bar.
    history: Mutable<History>,
}

/// Newest first.
type History = Recent<Sample, HISTORY_LEN>;

impl std::ops::Deref for SysInfoSubscriber {
    type Target = crate::ServiceCore<SysInfoData, ()>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl SysInfoSubscriber {
    /// Create a new sysinfo subscriber. Polling starts with
    /// [`ManagedService::start`], every 5 seconds.
    pub fn new() -> Self {
        Self::default()
    }

    /// Oldest first, as a graph draws it.
    pub fn history(&self) -> Vec<Sample> {
        oldest_first(&self.history.lock_ref())
    }

    pub fn history_signal(&self) -> impl Signal<Item = Vec<Sample>> + Unpin + use<> {
        self.history.signal_ref(oldest_first)
    }
}

impl ManagedService for SysInfoSubscriber {
    fn name(&self) -> &'static str {
        "System Info"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data) + crate::memory::memory_bytes(&self.history)
    }

    fn start(&self) {
        let (data, history) = (self.data.clone(), self.history.clone());
        self.lifecycle
            .begin()
            .supervise_blocking(self.name(), move |token| poll(&data, &history, token));
    }
}

/// Bar readings don't need to be fresher than this, and each poll walks /proc.
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// 60 s at the 5 s poll.
const HISTORY_LEN: usize = 12;

fn oldest_first(history: &History) -> Vec<Sample> {
    history.iter().rev().copied().collect()
}

/// Poll until the run ends. Reads cannot fail, so this never retries.
fn poll(
    data: &Mutable<SysInfoData>,
    history: &Mutable<History>,
    token: &RunToken,
) -> anyhow::Result<()> {
    let mut system = System::new();
    let mut components = Components::new_with_refreshed_list();
    let mut disks = Disks::new_with_refreshed_list();
    let mut networks = Networks::new_with_refreshed_list();
    let mut last_check: Option<Instant> = None;
    let mut last_received: u64 = 0;
    let mut last_transmitted: u64 = 0;
    // A restart draws a fresh minute, as before.
    token.write(history, |history| *history = History::default());
    token.active();

    loop {
        let new_data = fetch_system_info(
            &mut system,
            &mut components,
            &mut disks,
            &mut networks,
            &mut last_check,
            &mut last_received,
            &mut last_transmitted,
        );
        token.write(history, |history| {
            history.push(Sample::of(&new_data));
        });

        // Through the token: a stop can land during the sleep, and this
        // thread must not publish after it.
        let line = format!(
            "CPU {}%, MEM {}%, TEMP {:?}°C",
            new_data.cpu_usage, new_data.memory_usage, new_data.temperature
        );
        if token.write(data, |data| *data = new_data) {
            debug!("SysInfo updated: {line}");
        }

        if !token.sleep_blocking(POLL_INTERVAL) {
            return Ok(());
        }
    }
}

/// `part` of `whole` in whole percent, 0 for an empty whole.
fn share(part: u64, whole: u64) -> u32 {
    percent(Percent::from_ratio(part as f64 / whole as f64))
}

fn percent(value: Percent) -> u32 {
    u32::from(value.round())
}

/// Fetch current system information.
fn fetch_system_info(
    system: &mut System,
    components: &mut Components,
    disks: &mut Disks,
    networks: &mut Networks,
    last_check: &mut Option<Instant>,
    last_received: &mut u64,
    last_transmitted: &mut u64,
) -> SysInfoData {
    system.refresh_memory();
    system.refresh_cpu_specifics(sysinfo::CpuRefreshKind::everything());
    components.refresh(true);
    disks.refresh(true);
    networks.refresh(true);

    let cpu_usage = percent(Percent::new(f64::from(system.global_cpu_usage())));

    let memory_total = system.total_memory();
    let memory_used = memory_total.saturating_sub(system.available_memory());
    let memory_usage = share(memory_used, memory_total);
    let total_swap = system.total_swap();
    let swap_usage = share(total_swap.saturating_sub(system.free_swap()), total_swap);

    // Try common temperature sensors
    let temperature = components
        .iter()
        .find(|c| {
            let label = c.label().to_lowercase();
            label.contains("coretemp")
                || label.contains("k10temp")
                || label.contains("cpu")
                || label.contains("package")
        })
        .and_then(|c| c.temperature().map(|t| t as i32));

    let disk_data: Vec<DiskInfo> = disks
        .iter()
        .filter(|d| !d.is_removable() && d.total_space() > 0)
        .map(|d| {
            let total = d.total_space();
            let used = total.saturating_sub(d.available_space());
            DiskInfo {
                mount_point: d.mount_point().to_string_lossy().to_string(),
                usage_percent: share(used, total),
                total,
                used,
            }
        })
        .collect();

    // Calculate network speeds
    let elapsed_secs = last_check.map(|t| t.elapsed().as_secs()).unwrap_or(0);

    let mut total_received: u64 = 0;
    let mut total_transmitted: u64 = 0;
    let mut ip: Option<String> = None;

    for (name, net_data) in networks.iter() {
        if name.contains("en")
            || name.contains("eth")
            || name.contains("wl")
            || name.contains("wlan")
        {
            total_received += net_data.received();
            total_transmitted += net_data.transmitted();
            if ip.is_none() {
                ip = net_data
                    .ip_networks()
                    .iter()
                    .find(|ipn| ipn.addr.is_ipv4())
                    .map(|ipn| ipn.addr.to_string());
            }
        }
    }

    let (download_speed, upload_speed) = if elapsed_secs > 0 && *last_received > 0 {
        let recv_diff = total_received.saturating_sub(*last_received);
        let trans_diff = total_transmitted.saturating_sub(*last_transmitted);
        (
            (recv_diff / 1000 / elapsed_secs) as u32,
            (trans_diff / 1000 / elapsed_secs) as u32,
        )
    } else {
        (0, 0)
    };

    *last_check = Some(Instant::now());
    *last_received = total_received;
    *last_transmitted = total_transmitted;

    SysInfoData {
        cpu_usage,
        memory_usage,
        memory_total,
        memory_used,
        swap_usage,
        temperature,
        disks: disk_data,
        network: NetworkInfo {
            ip,
            download_speed,
            upload_speed,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_keeps_the_last_minute() {
        let mut history = History::default();
        for cpu_usage in 0..100 {
            history.push(Sample {
                cpu_usage,
                ..Sample::default()
            });
        }
        let oldest_first = oldest_first(&history);
        assert_eq!(oldest_first.len(), HISTORY_LEN);
        assert_eq!(oldest_first.last().map(|s| s.cpu_usage), Some(99));
        assert_eq!(HISTORY_LEN, 12);
    }
}
