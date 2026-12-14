//! Bluetooth section: paired devices, then nearby ones.

use std::rc::Rc;

use gpui::{App, Div};
use services::{BatteryLevel, BluetoothCommand, BluetoothData, BluetoothDevice};
use ui::IconName;
use ui::patterns::Handler;
use ui::patterns::control_center::{BluetoothCard, DeviceRow, bluetooth_card};
use zbus::zvariant::OwnedObjectPath;

use crate::icons;
use crate::state::AppState;

pub fn section(bluetooth: &BluetoothData, cx: &App) -> Div {
    let service = AppState::bluetooth(cx);
    let pending = service.pending();
    let discovering = bluetooth.discovering;
    let command = |command: BluetoothCommand| -> Handler {
        let service = service.clone();
        Rc::new(move |_, _| service.dispatch(command.clone()))
    };

    let mut devices = bluetooth.devices.clone();
    devices.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    let (paired, nearby): (Vec<_>, Vec<_>) = devices.into_iter().partition(|d| rank(d) < 2);

    let row = |device: BluetoothDevice| {
        let busy = activity(&pending, &device.path);
        let idle = busy.is_none();
        let path = device.path.clone();
        DeviceRow {
            id: format!("bt-{}", path.as_str()).into(),
            icon: device_icon(device.icon.as_deref(), &device.name),
            battery: device.battery.map(|charge| {
                let level = crate::status::battery(BatteryLevel::from_percent(charge));
                (icons::battery_icon(charge, false), charge, level)
            }),
            busy: busy.map(Into::into),
            hovered: false,
            on_click: (idle && !device.connected).then(|| {
                command(if device.paired {
                    BluetoothCommand::ConnectDevice(path.clone())
                } else {
                    BluetoothCommand::PairDevice(path.clone())
                })
            }),
            on_disconnect: Some(command(BluetoothCommand::DisconnectDevice(path.clone()))),
            on_pair: Some(command(BluetoothCommand::PairDevice(path.clone()))),
            on_remove: Some(command(BluetoothCommand::RemoveDevice(path))),
            name: device.name.into(),
            connected: device.connected,
            paired: device.paired,
        }
    };
    bluetooth_card(
        BluetoothCard {
            discovering,
            on_scan: Some(command(if discovering {
                BluetoothCommand::StopDiscovery
            } else {
                BluetoothCommand::StartDiscovery
            })),
            paired: paired.into_iter().map(row).collect(),
            nearby: nearby.into_iter().map(row).collect(),
        },
        cx,
    )
}

fn rank(device: &BluetoothDevice) -> u8 {
    if device.connected {
        0
    } else if device.paired {
        1
    } else {
        2
    }
}

/// What the queue is doing to a device right now.
fn activity(pending: &[BluetoothCommand], path: &OwnedObjectPath) -> Option<&'static str> {
    pending.iter().rev().find_map(|command| match command {
        BluetoothCommand::ConnectDevice(p) if p == path => Some("Connecting..."),
        BluetoothCommand::DisconnectDevice(p) if p == path => Some("Disconnecting..."),
        BluetoothCommand::PairDevice(p) if p == path => Some("Pairing..."),
        BluetoothCommand::RemoveDevice(p) if p == path => Some("Removing..."),
        _ => None,
    })
}

fn device_icon(icon: Option<&str>, name: &str) -> IconName {
    let from_bluez = match icon {
        Some("audio-headset" | "audio-headphones") => Some(IconName::Headphones),
        Some("audio-card" | "audio-speakers") => Some(IconName::Volume),
        Some("input-mouse") => Some(IconName::Mouse),
        Some("input-keyboard") => Some(IconName::Keyboard),
        Some("input-gaming") => Some(IconName::Gamepad),
        Some("phone") => Some(IconName::Phone),
        _ => None,
    };
    if let Some(icon) = from_bluez {
        return icon;
    }
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["airpod", "headphone", "buds"]) {
        IconName::Headphones
    } else if has(&["mouse"]) {
        IconName::Mouse
    } else if has(&["keyboard"]) {
        IconName::Keyboard
    } else if has(&["speaker", "soundbar"]) {
        IconName::Volume
    } else if has(&["phone", "android"]) {
        IconName::Phone
    } else if has(&["watch"]) {
        IconName::Clock
    } else if has(&["controller", "gamepad"]) {
        IconName::Gamepad
    } else {
        IconName::Bluetooth
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bluez_icon_wins_over_the_name() {
        assert_eq!(
            device_icon(Some("audio-headset"), "WH-1000XM4"),
            IconName::Headphones
        );
        assert_eq!(
            device_icon(Some("input-keyboard"), "Studio Mouse"),
            IconName::Keyboard
        );
        assert_eq!(device_icon(None, "MX Master Mouse"), IconName::Mouse);
        assert_eq!(device_icon(Some("computer"), "Desk"), IconName::Bluetooth);
    }
}
