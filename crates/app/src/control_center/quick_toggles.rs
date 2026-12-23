//! Quick toggles: WiFi, Bluetooth / Mic, VPN.

use std::rc::Rc;

use gpui::{App, Div};
use services::{
    AudioCommand, AudioData, BluetoothCommand, BluetoothData, NetworkCommand, NetworkData,
};
use ui::Handler;
use ui::patterns::control_center::{Tile, Toggles, toggles};

use crate::state::{AppState, Command};
use crate::status::Status;
use crate::status::connection::{Bluetooth, Vpn, Wifi};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExpandedSection {
    #[default]
    None,
    Audio,
    WiFi,
    Bluetooth,
    Vpn,
    Power,
}

pub type ToggleSection = Rc<dyn Fn(ExpandedSection, &mut App)>;

pub fn tiles(
    expanded: ExpandedSection,
    toggle: ToggleSection,
    network: &NetworkData,
    bluetooth: &BluetoothData,
    audio: &AudioData,
    cx: &App,
) -> Div {
    let open = |section: ExpandedSection| -> Option<Handler> {
        let toggle = toggle.clone();
        Some(Rc::new(move |_, cx| toggle(section, cx)))
    };

    let wifi = Tile {
        status: Wifi::new(network).label(),
        on: network.wifi_enabled,
        expanded: Some(expanded == ExpandedSection::WiFi),
        on_click: Some(AppState::network(cx).command(NetworkCommand::ToggleWifi)),
        on_expand: open(ExpandedSection::WiFi),
    };

    let bt_status = Bluetooth::new(bluetooth);
    let bt = Tile {
        on: !matches!(bt_status, Bluetooth::Off),
        status: bt_status.label(),
        expanded: Some(expanded == ExpandedSection::Bluetooth),
        on_click: Some(AppState::bluetooth(cx).command(BluetoothCommand::Toggle)),
        on_expand: open(ExpandedSection::Bluetooth),
    };

    let muted = audio.source_muted;
    let mic = Tile {
        status: if muted { "Muted" } else { "On" }.into(),
        on: !muted,
        expanded: None,
        on_click: Some(AppState::audio(cx).command(AudioCommand::ToggleSourceMute)),
        on_expand: None,
    };

    let vpn = (!network.vpn_profiles.is_empty()).then(|| {
        let status = Vpn::new(network).label();
        let service = AppState::network(cx).clone();
        let disconnect: Vec<Handler> = network
            .active_vpns()
            .map(|v| service.command(NetworkCommand::DisconnectVpn(v.path.clone())))
            .collect();
        let pick = toggle.clone();
        Tile {
            status,
            on: !disconnect.is_empty(),
            expanded: Some(expanded == ExpandedSection::Vpn),
            // Off when any is on; otherwise pick one from the list.
            on_click: Some(Rc::new(move |window, cx| {
                if disconnect.is_empty() {
                    pick(ExpandedSection::Vpn, cx);
                }
                for handler in &disconnect {
                    handler(window, cx);
                }
            })),
            on_expand: open(ExpandedSection::Vpn),
        }
    });

    toggles(Toggles {
        wifi,
        bluetooth: bt,
        mic,
        vpn,
    })
}
