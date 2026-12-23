//! Bluetooth service for device management via BlueZ.
//!
//! This module provides a reactive subscriber for monitoring and controlling
//! Bluetooth adapters and devices using BlueZ D-Bus interface.

mod dbus;
mod types;

pub use types::*;

use anyhow::Context as _;
use dbus::BluetoothDbus;
use futures_signals::signal::Mutable;
use futures_util::StreamExt;
use futures_util::stream::{BoxStream, select_all};
use inotify::WatchMask;
use std::path::Path;
use std::time::Duration;
use tracing::{debug, error, warn};

use crate::core::MutableExt;
use crate::latest::{Latest, timed};
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};

crate::memory::heap_size!(BluetoothState);
crate::memory::heap_size!(BluetoothDevice { name, path, icon });
crate::memory::heap_size!(BluetoothData { devices });

/// How long a discovery runs before it stops on its own.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(15);

/// Event-driven Bluetooth subscriber.
///
/// This subscriber monitors Bluetooth adapter and device state via BlueZ D-Bus
/// and provides reactive state updates through `futures_signals`.
#[derive(Debug, Clone, Default)]
pub struct BluetoothSubscriber {
    core: crate::ServiceCore<BluetoothData, BluetoothCommand>,
    /// Renewed by every discovery command, so the stop timer of an earlier
    /// scan cannot cut a newer one short.
    discovery: Latest,
}

impl std::ops::Deref for BluetoothSubscriber {
    type Target = crate::ServiceCore<BluetoothData, BluetoothCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl BluetoothSubscriber {
    /// Create a new Bluetooth subscriber. Monitoring starts with
    /// [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }

    async fn execute(&self, command: BluetoothCommand, token: &RunToken) -> anyhow::Result<()> {
        let conn = crate::bus::system().await?;
        let bluetooth = BluetoothDbus::new(&conn).await?;

        if matches!(
            command,
            BluetoothCommand::StartDiscovery | BluetoothCommand::StopDiscovery
        ) {
            self.discovery.begin();
        }

        match command {
            BluetoothCommand::Toggle => {
                let state = bluetooth.state().await?;
                match state {
                    BluetoothState::Active => {
                        debug!("Turning Bluetooth off");
                        bluetooth.set_powered(false).await?;
                    }
                    BluetoothState::Inactive => {
                        debug!("Turning Bluetooth on");
                        bluetooth.set_powered(true).await?;
                    }
                    BluetoothState::Unavailable => {
                        warn!("Cannot toggle Bluetooth: no adapter available");
                    }
                }
            }
            BluetoothCommand::SetPowered(powered) => {
                debug!("Setting Bluetooth powered: {powered}");
                bluetooth.set_powered(powered).await?;
            }
            BluetoothCommand::StartDiscovery => {
                debug!("Starting Bluetooth discovery");
                bluetooth.start_discovery().await?;

                // A run that ends first leaves the discovery to BlueZ.
                let run = token.clone();
                timed(&self.discovery, DISCOVERY_TIMEOUT, token, async move {
                    run.run_until_cancelled(async {
                        if let Ok(bt) = BluetoothDbus::new(&conn).await {
                            let _ = bt.stop_discovery().await;
                            debug!("Auto-stopped Bluetooth discovery after {DISCOVERY_TIMEOUT:?}");
                        }
                    })
                    .await;
                });
            }
            BluetoothCommand::StopDiscovery => {
                debug!("Stopping Bluetooth discovery");
                bluetooth.stop_discovery().await?;
            }
            BluetoothCommand::PairDevice(device_path) => {
                debug!("Pairing Bluetooth device: {:?}", device_path);
                bluetooth.pair_device(&device_path).await?;
            }
            BluetoothCommand::ConnectDevice(device_path) => {
                debug!("Connecting to Bluetooth device: {:?}", device_path);
                bluetooth.connect_device(&device_path).await?;
            }
            BluetoothCommand::DisconnectDevice(device_path) => {
                debug!("Disconnecting Bluetooth device: {:?}", device_path);
                bluetooth.disconnect_device(&device_path).await?;
            }
            BluetoothCommand::RemoveDevice(device_path) => {
                debug!("Removing Bluetooth device: {:?}", device_path);
                bluetooth.remove_device(&device_path).await?;
            }
        }

        Ok(())
    }
}

/// Whether any Bluetooth radio is soft-blocked, read from sysfs instead of
/// forking `rfkill` on every BlueZ signal.
fn check_rfkill_soft_block() -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/class/rfkill") else {
        return false;
    };
    entries.flatten().any(|entry| {
        let read = |name| std::fs::read_to_string(entry.path().join(name)).unwrap_or_default();
        read("type").trim() == "bluetooth" && read("soft").trim() == "1"
    })
}

/// Fetch the current Bluetooth data state.
async fn fetch_bluetooth_data(conn: &zbus::Connection) -> anyhow::Result<BluetoothData> {
    let bluetooth = BluetoothDbus::new(conn).await?;

    let state = bluetooth.state().await?;
    let rfkill_soft_block = check_rfkill_soft_block();

    // Account for rfkill soft block
    let state = match state {
        BluetoothState::Unavailable => BluetoothState::Unavailable,
        BluetoothState::Active if rfkill_soft_block => BluetoothState::Inactive,
        state => state,
    };

    let devices = bluetooth.devices().await?;
    let discovering = bluetooth.discovering().await.unwrap_or(false);

    Ok(BluetoothData {
        state,
        devices,
        discovering,
    })
}

impl ManagedService for BluetoothSubscriber {
    fn name(&self) -> &'static str {
        "Bluetooth"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    fn start(&self) {
        let data = self.data.clone();
        self.begin(self.clone(), |this, command, token| async move {
            this.execute(command, &token).await
        })
        .supervise(self.name(), move |token| run(data.clone(), token));
    }
}

/// One run: snapshot, then follow BlueZ; an adapter or device that comes or
/// goes rebuilds both.
async fn run(data: Mutable<BluetoothData>, token: RunToken) -> anyhow::Result<()> {
    let conn = crate::bus::system()
        .await
        .context("connecting to the system bus")?;
    let (data, conn) = (&data, &conn);
    crate::core::snapshot_then_listen(
        data,
        &token,
        || async move {
            fetch_bluetooth_data(conn)
                .await
                .context("fetching Bluetooth state")
        },
        || listen(data, conn),
    )
    .await
}

/// Follow BlueZ until the topology changes (`Ok`) or the bus goes (`Err`).
///
/// `discovering` is one property and is applied as it comes. Power and the
/// rfkill block still refetch: the state combines both, and the devices'
/// connected flags, which follow power, have no watch of their own.
async fn listen(data: &Mutable<BluetoothData>, conn: &zbus::Connection) -> anyhow::Result<()> {
    let bluetooth = BluetoothDbus::new(conn).await?;
    let topology = futures_util::stream::select(
        bluetooth
            .bluez
            .receive_interfaces_added()
            .await?
            .map(|_| ()),
        bluetooth
            .bluez
            .receive_interfaces_removed()
            .await?
            .map(|_| ()),
    );

    let mut refetches: Vec<BoxStream<'static, &'static str>> = Vec::new();
    let mut properties: Vec<BoxStream<'static, ()>> = Vec::new();
    if let Some(adapter) = &bluetooth.adapter {
        refetches.push(
            adapter
                .receive_powered_changed()
                .await
                .map(|_| "powered state changed")
                .boxed(),
        );
        properties.push(crate::core::watch_property(
            data,
            adapter.receive_discovering_changed().await,
            |data, discovering| data.discovering = discovering,
        ));
    }
    if let Some(rfkill) = rfkill_changes() {
        refetches.push(rfkill);
    }

    let mut topology = std::pin::pin!(topology);
    let mut refetches = select_all(refetches);
    let mut properties = select_all(properties);
    loop {
        tokio::select! {
            Some(()) = topology.next() => {
                // A discovery burst adds many devices: resubscribe once.
                crate::latest::debounce((), &mut topology, Duration::from_millis(200)).await;
                debug!("Bluetooth topology changed");
                return Ok(());
            }
            Some(change) = refetches.next() => {
                debug!("Bluetooth {change}");
                if let Ok(new_data) = fetch_bluetooth_data(conn).await {
                    data.update_if_changed(|d| *d = new_data);
                }
            }
            Some(()) = properties.next() => {}
            else => anyhow::bail!("Bluetooth event streams ended"),
        }
    }
}

/// rfkill soft-block changes, watched with inotify on the tokio reactor so
/// the watch goes away with the run instead of parking a thread.
fn rfkill_changes() -> Option<BoxStream<'static, &'static str>> {
    let events = crate::watcher::watch_path(Path::new("/dev/rfkill"), WatchMask::MODIFY)
        .inspect_err(|e| error!("Error watching rfkill events: {}", e))
        .ok()?;

    Some(
        events
            .take_while(|event| {
                if let Err(e) = event {
                    error!("Error reading rfkill events: {}", e);
                }
                std::future::ready(event.is_ok())
            })
            .map(|_| "rfkill state changed")
            .boxed(),
    )
}
