//! Bluetooth section: paired devices, then nearby ones.

use gpui::{App, Div};
use services::{BatteryLevel, BluetoothCommand, BluetoothData, BluetoothDevice};
use ui::IconName;
use ui::patterns::control_center::{BluetoothCard, DeviceRow, bluetooth_card};

use crate::state::{AppState, Command};
use crate::status::identity::{self, Kind};
use crate::status::{self, icons};

pub fn section(bluetooth: &BluetoothData, cx: &App) -> Div {
    let service = AppState::bluetooth(cx);
    let pending = service.pending();
    let discovering = bluetooth.discovering;
    let command = |command: BluetoothCommand| service.command(command);

    let mut devices = bluetooth.devices.clone();
    devices.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    let (paired, nearby): (Vec<_>, Vec<_>) = devices.into_iter().partition(|d| rank(d) < 2);

    let row = |device: BluetoothDevice| {
        let busy = status::busy(&pending, device.path.as_str());
        let idle = busy.is_none();
        let path = device.path.clone();
        DeviceRow {
            id: format!("bt-{}", path.as_str()).into(),
            icon: identity::icon(
                &[Kind::Device],
                &[device.icon.as_deref().unwrap_or_default(), &device.name],
                IconName::Bluetooth,
            ),
            battery: device.battery.map(|charge| {
                let level = status::battery(BatteryLevel::from_percent(charge));
                (icons::battery_icon(charge, false), charge, level)
            }),
            busy,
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
