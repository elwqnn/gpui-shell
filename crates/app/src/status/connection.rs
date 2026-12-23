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

fn wired(network: &NetworkData) -> Option<&str> {
    network.active_connections.iter().find_map(|c| match c {
        ActiveConnectionInfo::Wired { name, .. } => Some(name.as_str()),
        ActiveConnectionInfo::WiFi { .. } => None,
    })
}

/// The bar's network icon: a cable wins over Wi-Fi.
pub fn network_icon(network: &NetworkData) -> IconName {
    match wired(network) {
        Some(_) => IconName::Ethernet,
        None => Wifi::new(network).icon(),
    }
}

/// The name of the connection that [`network_icon`] shows.
pub fn link(network: &NetworkData) -> Option<SharedString> {
    match (wired(network), Wifi::new(network)) {
        (Some(name), _) => Some(name.to_string().into()),
        (None, Wifi::Connected(ssid)) => Some(ssid),
        (None, Wifi::Off | Wifi::On) => None,
    }
}

/// The [`link`], or why there is none.
pub fn network_label(network: &NetworkData) -> SharedString {
    link(network).unwrap_or_else(|| match network.wifi_enabled {
        true => "WiFi not connected".into(),
        false => "WiFi off".into(),
    })
}

#[derive(Debug, PartialEq)]
pub enum Bluetooth {
    Off,
    On,
    Connected(SharedString),
    Many(usize),
}

impl Bluetooth {
    pub fn new(bluetooth: &BluetoothData) -> Self {
        if bluetooth.state != BluetoothState::Active {
            return Self::Off;
        }
        let mut connected = bluetooth.connected_devices();
        match (connected.next(), connected.count()) {
            (None, _) => Self::On,
            (Some(device), 0) => Self::Connected(device.name.clone().into()),
            (Some(_), rest) => Self::Many(rest + 1),
        }
    }
}

impl Status for Bluetooth {
    fn label(&self) -> SharedString {
        match self {
            Self::Off => "Off".into(),
            Self::On => "On".into(),
            Self::Connected(name) => name.clone(),
            Self::Many(n) => format!("{n} devices").into(),
        }
    }

    fn icon(&self) -> IconName {
        match self {
            Self::Off => IconName::BluetoothOff,
            Self::On | Self::Connected(_) | Self::Many(_) => IconName::Bluetooth,
        }
    }

    fn level(&self) -> Level {
        match self {
            Self::Off => Level::Muted,
            Self::On => Level::Neutral,
            Self::Connected(_) | Self::Many(_) => Level::Success,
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

#[cfg(test)]
mod tests {
    use super::*;
    use services::BluetoothDevice;

    #[test]
    fn bluetooth_names_one_device_and_counts_more() {
        let label = |state, connected: &[bool]| {
            let devices = connected.iter().enumerate().map(|(ix, &connected)| {
                let path = format!("/org/bluez/hci0/dev_{ix}");
                BluetoothDevice {
                    name: format!("Headset {ix}"),
                    battery: None,
                    path: path.try_into().unwrap(),
                    connected,
                    paired: true,
                    icon: None,
                }
            });
            let status = Bluetooth::new(&BluetoothData {
                state,
                devices: devices.collect(),
                discovering: false,
            });
            status.label()
        };
        assert_eq!(label(BluetoothState::Inactive, &[true]), "Off");
        assert_eq!(label(BluetoothState::Active, &[false]), "On");
        assert_eq!(label(BluetoothState::Active, &[false, true]), "Headset 1");
        assert_eq!(label(BluetoothState::Active, &[true, true]), "2 devices");
    }
}
