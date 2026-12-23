//! Network service for NetworkManager integration.
//!
//! This module provides a reactive subscriber for monitoring and controlling
//! network connections via NetworkManager D-Bus interface.

mod dbus;
mod nm;
mod types;

pub use types::*;

use std::collections::HashMap;
use std::time::Duration;

use anyhow::Context as _;
use futures_signals::signal::Mutable;
use futures_util::StreamExt;
use futures_util::stream::select_all;
use tracing::{debug, info, warn};
use zbus::Connection;

use self::dbus::access_point::AccessPointProxy;
use self::dbus::settings::SettingsProxy;
use self::nm::{NetworkManager, await_activation};
use crate::core::{MutableExt, snapshot_then_listen, watch_property};
use crate::latest::{Latest, timed};
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};

/// How long a requested scan may take before the UI stops showing it.
const SCAN_TIMEOUT: Duration = Duration::from_secs(20);

/// Event-driven network subscriber.
///
/// This subscriber monitors network state via NetworkManager D-Bus
/// and provides reactive state updates through `futures_signals`.
#[derive(Debug, Clone, Default)]
pub struct NetworkSubscriber {
    core: crate::ServiceCore<NetworkData, NetworkCommand>,
    /// Only the latest scan request's timeout clears `scanning`.
    scan: Latest,
    /// Renewed per connect or dismiss, so a finished older attempt leaves
    /// `wifi_attempt` alone.
    attempt: Latest,
}

impl std::ops::Deref for NetworkSubscriber {
    type Target = crate::ServiceCore<NetworkData, NetworkCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl NetworkSubscriber {
    /// Create a new network subscriber. Monitoring starts with
    /// [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }

    async fn execute(&self, command: NetworkCommand, token: &RunToken) -> anyhow::Result<()> {
        let conn = crate::bus::system().await?;
        let nm = NetworkManager::new(&conn).await?;

        match command {
            NetworkCommand::SetWifiEnabled(enabled) => {
                debug!("Setting WiFi enabled: {}", enabled);
                nm.set_wireless_enabled(enabled).await?;
            }
            NetworkCommand::ToggleWifi => {
                let current = nm.wireless_enabled().await?;
                debug!("Toggling WiFi: {} -> {}", current, !current);
                nm.set_wireless_enabled(!current).await?;
            }
            NetworkCommand::RequestScan => {
                debug!("Requesting WiFi scan");
                // Cleared by the `LastScan` change that ends the scan, or by
                // this scan's own timeout when no device reports one.
                self.data.update_if_changed(|d| d.scanning = true);
                let data = self.data.clone();
                timed(&self.scan, SCAN_TIMEOUT, token, async move {
                    data.update_if_changed(|d| d.scanning = false);
                });

                let mut started = false;
                for device in nm.wireless_devices().await? {
                    let wireless = dbus::device::wireless::WirelessDeviceProxy::builder(&conn)
                        .path(&device)?
                        .build()
                        .await?;
                    match wireless.request_scan(HashMap::new()).await {
                        Ok(()) => started = true,
                        // NM refuses scans right after another one.
                        Err(e) => debug!("Scan request on {device} refused: {e}"),
                    }
                }
                if !started {
                    self.data.update_if_changed(|d| d.scanning = false);
                }
            }
            NetworkCommand::Connect {
                ssid,
                password,
                hidden,
            } => {
                debug!("Connecting to: {}", ssid);
                let connect = self.connect(&conn, &nm, ssid, password, hidden, token);
                connect.await?;
            }
            NetworkCommand::Disconnect(ssid) => {
                debug!("Disconnecting: {}", ssid);
                nm.disconnect_by_ssid(&ssid).await?;
            }
            NetworkCommand::Forget(ssid) => {
                debug!("Forgetting: {}", ssid);
                nm.forget_wifi(&ssid).await?;
                // Its last failure was about the profile just deleted.
                self.data.update_if_changed(|data| {
                    if data.wifi_attempt.as_ref().is_some_and(|a| {
                        a.ssid == ssid && a.status != WifiAttemptStatus::Connecting
                    }) {
                        data.wifi_attempt = None;
                    }
                });
            }
            NetworkCommand::DismissWifiAttempt => {
                self.attempt.begin();
                self.data.update_if_changed(|d| d.wifi_attempt = None);
            }
            NetworkCommand::ConnectVpn(profile) => {
                debug!("Connecting VPN {profile}");
                nm.connect_vpn(&profile).await?;
            }
            NetworkCommand::DisconnectVpn(profile) => {
                debug!("Disconnecting VPN {profile}");
                nm.disconnect_vpn(&profile).await?;
            }
        }

        Ok(())
    }

    /// Start a WiFi connect and follow it in the background, so a slow
    /// handshake does not hold up the queue. The outcome lands in
    /// `wifi_attempt`.
    async fn connect(
        &self,
        conn: &Connection,
        nm: &NetworkManager<'_>,
        ssid: String,
        password: Option<String>,
        hidden: bool,
        token: &RunToken,
    ) -> anyhow::Result<()> {
        let ticket = self.attempt.begin();
        let set_status = {
            let data = self.data.clone();
            let attempt = self.attempt.clone();
            let ssid = ssid.clone();
            move |status: Option<WifiAttemptStatus>| {
                // A newer attempt or a dismiss owns the field now.
                if attempt.is_current(ticket) {
                    data.update_if_changed(|d| {
                        d.wifi_attempt = status.map(|status| WifiAttempt {
                            ssid: ssid.clone(),
                            status,
                        })
                    });
                }
            }
        };
        set_status(Some(WifiAttemptStatus::Connecting));

        let activation = match nm.connect_by_ssid(&ssid, password, hidden).await {
            Ok(activation) => activation,
            Err(e) => {
                set_status(Some(WifiAttemptStatus::Failed(e.to_string())));
                return Err(e);
            }
        };

        let conn = conn.clone();
        let data = self.data.clone();
        let follow = async move {
            let outcome = await_activation(&conn, &activation).await;
            if let Err(status) = &outcome {
                match status {
                    WifiAttemptStatus::Failed(reason) => {
                        warn!("Connecting to {ssid} failed: {reason}")
                    }
                    _ => debug!("Connecting to {ssid} failed: {status:?}"),
                }
                // Keep a rejected key from turning the network into a
                // "known" one that fails the same way next time.
                if let Some(profile) = &activation.created
                    && let Ok(nm) = NetworkManager::new(&conn).await
                    && let Err(e) = nm.delete_profile(profile).await
                {
                    debug!("Could not delete failed profile {profile}: {e}");
                }
            }
            set_status(outcome.err());
            if let Ok(nm) = NetworkManager::new(&conn).await
                && let Ok(aps) = nm.wireless_access_points().await
            {
                data.update_if_changed(|d| d.wireless_access_points = aps);
            }
        };
        let token = token.clone();
        tokio::spawn(async move {
            token.run_until_cancelled(follow).await;
        });
        Ok(())
    }
}

impl ManagedService for NetworkSubscriber {
    fn name(&self) -> &'static str {
        "Network"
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

crate::memory::heap_size!(DeviceState, ConnectivityState, WifiAttemptStatus);
crate::memory::heap_size!(AccessPoint {
    ssid,
    path,
    device_path
});
crate::memory::heap_size!(VpnProfile { name, path });
crate::memory::heap_size!(WifiAttempt { ssid });
crate::memory::heap_size!(NetworkData {
    active_connections,
    wireless_access_points,
    vpn_profiles,
    wifi_attempt
});

impl crate::memory::HeapSize for ActiveConnectionInfo {
    fn heap_size(&self) -> usize {
        match self {
            Self::Wired { name, .. } => name.heap_size(),
            Self::WiFi {
                id,
                name,
                device,
                object_path,
            } => id.heap_size() + name.heap_size() + device.heap_size() + object_path.heap_size(),
        }
    }
}

impl crate::memory::HeapSize for zbus::zvariant::ObjectPath<'static> {
    fn heap_size(&self) -> usize {
        self.as_str().len()
    }
}

/// One run: snapshot, then follow NetworkManager; a new or vanished access
/// point rebuilds both.
async fn run(data: Mutable<NetworkData>, token: RunToken) -> anyhow::Result<()> {
    let conn = crate::bus::system()
        .await
        .context("connecting to the system bus")?;
    let (data, conn) = (&data, &conn);
    info!("Network subscriber started");
    snapshot_then_listen(
        data,
        &token,
        || async move {
            let mut fetched = fetch_network_data(conn)
                .await
                .context("fetching network state")?;
            // Shell-side state that NetworkManager does not hold.
            let current = data.lock_ref();
            fetched.scanning = current.scanning;
            fetched.wifi_attempt = current.wifi_attempt.clone();
            Ok(fetched)
        },
        || listen(data, conn),
    )
    .await
}

/// Fetch current network data from NetworkManager.
async fn fetch_network_data(conn: &Connection) -> anyhow::Result<NetworkData> {
    let nm = NetworkManager::new(conn).await?;

    let wifi_enabled = nm.wireless_enabled().await?;
    let connectivity = nm.connectivity().await?.into();
    let active_connections = nm.active_connections().await?;
    let wireless_access_points = nm.wireless_access_points().await?;
    let vpn_profiles = nm.vpn_profiles().await.unwrap_or_default();

    Ok(NetworkData {
        wifi_enabled,
        connectivity,
        active_connections,
        wireless_access_points,
        scanning: false,
        vpn_profiles,
        wifi_attempt: None,
    })
}

/// Refetch what an active connection or a profile change can move.
async fn refresh(data: &Mutable<NetworkData>, conn: &Connection, connections: bool) {
    let Ok(nm) = NetworkManager::new(conn).await else {
        return;
    };
    let active = match connections {
        true => nm.active_connections().await.ok(),
        false => None,
    };
    let aps = nm.wireless_access_points().await.ok();
    let vpns = nm.vpn_profiles().await.ok();
    data.update_if_changed(|d| {
        if let Some(active) = active {
            d.active_connections = active;
        }
        if let Some(aps) = aps {
            d.wireless_access_points = aps;
        }
        if let Some(vpns) = vpns {
            d.vpn_profiles = vpns;
        }
    });
}

/// Follow NetworkManager until the set of access points changes (`Ok`) or
/// the bus goes (`Err`). Each handler writes only on a real change.
async fn listen(data: &Mutable<NetworkData>, conn: &Connection) -> anyhow::Result<()> {
    let nm = NetworkManager::new(conn).await?;

    let mut properties = vec![
        watch_property(
            data,
            nm.receive_wireless_enabled_changed().await,
            |d, value| d.wifi_enabled = value,
        ),
        watch_property(
            data,
            nm.receive_connectivity_changed().await,
            |d, value: u32| d.connectivity = value.into(),
        ),
    ];

    // Saved profiles decide `known` and the VPN list; follow edits made
    // elsewhere, e.g. with nmcli.
    let settings = SettingsProxy::new(conn).await?;
    let mut refreshes = select_all(vec![
        nm.receive_active_connections_changed()
            .await
            .map(|_| true)
            .boxed(),
        settings
            .receive_new_connection()
            .await?
            .map(|_| false)
            .boxed(),
        settings
            .receive_connection_removed()
            .await?
            .map(|_| false)
            .boxed(),
    ]);

    // A finished scan refreshes the access point list.
    let mut scans = Vec::new();
    for device_path in nm.wireless_devices().await? {
        if let Ok(wireless) = dbus::device::wireless::WirelessDeviceProxy::builder(conn)
            .path(device_path)?
            .build()
            .await
        {
            scans.push(wireless.receive_last_scan_changed().await.map(|_| ()));
        }
    }
    let mut scans = select_all(scans);

    for ap in nm.wireless_access_points().await? {
        if let Ok(proxy) = AccessPointProxy::builder(conn)
            .path(ap.path.clone())?
            .build()
            .await
        {
            let ssid = ap.ssid;
            properties.push(watch_property(
                data,
                proxy.receive_strength_changed().await,
                move |d, value| {
                    if let Some(ap) = d
                        .wireless_access_points
                        .iter_mut()
                        .find(|ap| ap.ssid == ssid)
                    {
                        ap.strength = value;
                    }
                },
            ));
        }
    }
    let mut properties = select_all(properties);

    loop {
        tokio::select! {
            Some(()) = properties.next() => {}
            Some(connections) = refreshes.next() => {
                debug!("Network connections or profiles changed");
                refresh(data, conn, connections).await;
            }
            Some(()) = scans.next() => {
                let Ok(aps) = nm.wireless_access_points().await else { continue };
                let mut topology_changed = false;
                data.update_if_changed(|d| {
                    topology_changed = d.wireless_access_points.len() != aps.len()
                        || d.wireless_access_points
                            .iter()
                            .any(|old| !aps.iter().any(|new| new.path == old.path));
                    d.wireless_access_points = aps;
                    d.scanning = false;
                });
                debug!("Access points refreshed after scan");
                if topology_changed {
                    return Ok(());
                }
            }
            else => anyhow::bail!("network event streams ended"),
        }
    }
}
