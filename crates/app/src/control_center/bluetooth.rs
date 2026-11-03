//! Bluetooth section: paired devices, then nearby ones.

use std::rc::Rc;

use gpui::{App, Div, prelude::*};
use services::{BluetoothCommand, BluetoothDevice};
use ui::patterns::Handler;
use ui::patterns::control_center::{DeviceRow, Scan, card, scan_button};
use ui::{EmptyState, IconName, PanelHeader, SectionLabel, v_flex};
use zbus::zvariant::OwnedObjectPath;

use crate::icons;
use crate::state::AppState;

pub fn section(cx: &App) -> Div {
    let service = AppState::bluetooth(cx);
    let bluetooth = service.get();
    let pending = service.pending();
    let discovering = bluetooth.discovering;
    let command = |command: BluetoothCommand| -> Handler {
        let service = service.clone();
        Rc::new(move |_, _| service.dispatch(command.clone()))
    };

    let mut devices = bluetooth.devices;
    devices.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    let (paired, nearby): (Vec<_>, Vec<_>) = devices.into_iter().partition(|d| rank(d) < 2);

    let row = |device: BluetoothDevice| {
        let busy = activity(&pending, &device.path);
        let idle = busy.is_none();
        let path = device.path.clone();
        DeviceRow {
            id: format!("bt-{}", path.as_str()).into(),
            icon: device_icon(&device),
            battery: device
                .battery
                .map(|level| (icons::battery_icon(level, false), level)),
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
    let group = |name: &'static str, devices: Vec<BluetoothDevice>| {
        (!devices.is_empty()).then(|| {
            [
                SectionLabel::new(name)
                    .count(devices.len().to_string())
                    .into_any_element(),
                v_flex()
                    .children(devices.into_iter().map(row))
                    .into_any_element(),
            ]
        })
    };
    let empty = paired.is_empty() && nearby.is_empty();

    card(cx)
        .child(PanelHeader::new("Bluetooth").child(scan_button(
            "bt-scan",
            if discovering {
                Scan::Active
            } else {
                Scan::Idle
            },
            Some(command(if discovering {
                BluetoothCommand::StopDiscovery
            } else {
                BluetoothCommand::StartDiscovery
            })),
        )))
        .when(empty, |card| {
            card.child(EmptyState::new("No paired devices"))
        })
        .children(group("Paired", paired).into_iter().flatten())
        .children(group("Nearby", nearby).into_iter().flatten())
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

/// A device icon from hints in its name.
fn device_icon(device: &BluetoothDevice) -> IconName {
    let name = device.name.to_lowercase();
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
