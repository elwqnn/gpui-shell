//! Wi-Fi, Bluetooth and VPN as the bar and the control center show them.

use gpui::SharedString;
use services::{
    AccessPoint, ActiveConnectionInfo, BluetoothCommand, BluetoothData, BluetoothState,
    NetworkCommand, NetworkData, WifiAttempt, WifiAttemptStatus,
};
use ui::patterns::control_center::NetworkState;
use ui::{IconName, Level};

use super::{Busy, Status};

pub enum Wifi {
    Off,
    On,
    Connected(SharedString),
}

impl Wifi {
    pub fn new(network: &NetworkData) -> Self {
        match (network.wifi_enabled, network.wifi_ssid()) {
            (false, _) => Self::Off,
            (true, Some(ssid)) => Self::Connected(ssid.to_string().into()),
            (true, None) => Self::On,
        }
    }
}

impl Status for Wifi {
    fn label(&self) -> SharedString {
        match self {
            Self::Off => "Off".into(),
            Self::On => "On".into(),
            Self::Connected(ssid) => ssid.clone(),
        }
    }

    fn icon(&self) -> IconName {
        match self {
            Self::Connected(_) => IconName::Wifi,
            Self::Off | Self::On => IconName::WifiOff,
        }
    }

    fn level(&self) -> Level {
        match self {
            Self::Off => Level::Muted,
            Self::On => Level::Neutral,
            Self::Connected(_) => Level::Success,
        }
    }
}

/// A Wi-Fi row's state, from the connected SSID and the last connect attempt.
pub fn ap_state(
    ap: &AccessPoint,
    attempt: Option<&WifiAttempt>,
    connected: Option<&str>,
) -> NetworkState {
    if connected == Some(ap.ssid.as_str()) {
        return NetworkState::Connected;
    }
    match attempt.filter(|a| a.ssid == ap.ssid).map(|a| &a.status) {
        Some(WifiAttemptStatus::Connecting) => NetworkState::Connecting,
        // Open networks get no prompt, so say it here.
        Some(_) => NetworkState::Failed,
        None if ap.known => NetworkState::Saved,
        None if !ap.public => NetworkState::Secured,
        None => NetworkState::Open,
    }
}

/// The bar's network icon: a cable wins over Wi-Fi.
pub fn network_icon(network: &NetworkData) -> IconName {
    let wired = network
        .active_connections
        .iter()
        .any(|c| matches!(c, ActiveConnectionInfo::Wired { .. }));
    if wired {
        IconName::Ethernet
    } else {
        Wifi::new(network).icon()
    }
}

pub enum Bluetooth {
    Off,
    On,
    Connected(usize),
}

impl Bluetooth {
    pub fn new(bluetooth: &BluetoothData) -> Self {
        if bluetooth.state != BluetoothState::Active {
            return Self::Off;
        }
        match bluetooth.connected_devices().count() {
            0 => Self::On,
            n => Self::Connected(n),
        }
    }
}

impl Status for Bluetooth {
    fn label(&self) -> SharedString {
        match self {
            Self::Off => "Off".into(),
            Self::On => "On".into(),
            Self::Connected(n) => format!("{n} conn").into(),
        }
    }

    fn icon(&self) -> IconName {
        match self {
            Self::Off => IconName::BluetoothOff,
            Self::On | Self::Connected(_) => IconName::Bluetooth,
        }
    }

    fn level(&self) -> Level {
        match self {
            Self::Off => Level::Muted,
            Self::On => Level::Neutral,
            Self::Connected(_) => Level::Success,
        }
    }
}

pub enum Vpn {
    Off,
    On(SharedString),
    Many(usize),
}

impl Vpn {
    pub fn new(network: &NetworkData) -> Self {
        let mut active = network.active_vpns();
        match (active.next(), active.count()) {
            (None, _) => Self::Off,
            (Some(vpn), 0) => Self::On(vpn.name.clone().into()),
            (Some(_), rest) => Self::Many(rest + 1),
        }
    }
}

impl Status for Vpn {
    fn label(&self) -> SharedString {
        match self {
            Self::Off => "Off".into(),
            Self::On(name) => name.clone(),
            Self::Many(n) => format!("{n} on").into(),
        }
    }

    fn icon(&self) -> IconName {
        IconName::Shield
    }

    fn level(&self) -> Level {
        match self {
            Self::Off => Level::Muted,
            Self::On(_) | Self::Many(_) => Level::Success,
        }
    }
}

impl Busy for BluetoothCommand {
    fn busy(&self) -> Option<(&str, &'static str)> {
        match self {
            Self::ConnectDevice(p) => Some((p.as_str(), "Connecting...")),
            Self::DisconnectDevice(p) => Some((p.as_str(), "Disconnecting...")),
            Self::PairDevice(p) => Some((p.as_str(), "Pairing...")),
            Self::RemoveDevice(p) => Some((p.as_str(), "Removing...")),
            _ => None,
        }
    }
}

impl Busy for NetworkCommand {
    fn busy(&self) -> Option<(&str, &'static str)> {
        match self {
            Self::ConnectVpn(p) => Some((p.as_str(), "Connecting...")),
            Self::DisconnectVpn(p) => Some((p.as_str(), "Disconnecting...")),
            _ => None,
        }
    }
}
