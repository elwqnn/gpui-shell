//! Quick toggles: WiFi, Bluetooth / Mic, VPN.

use std::rc::Rc;

use gpui::{App, Div};
use services::{
    ActiveConnectionInfo, AudioCommand, BluetoothCommand, BluetoothState, NetworkCommand,
};
use ui::patterns::Handler;
use ui::patterns::control_center::{Tile, Toggles, toggles};

use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExpandedSection {
    #[default]
    None,
    WiFi,
    Bluetooth,
    Vpn,
    Power,
}

pub type ToggleSection = Rc<dyn Fn(ExpandedSection, &mut App)>;

pub fn tiles(expanded: ExpandedSection, toggle: ToggleSection, cx: &App) -> Div {
    let network = AppState::network(cx).get();
    let bluetooth = AppState::bluetooth(cx).get();
    let audio = AppState::audio(cx).get();
    let open = |section: ExpandedSection| -> Option<Handler> {
        let toggle = toggle.clone();
        Some(Rc::new(move |_, cx| toggle(section, cx)))
    };

    let wifi_on = network.wifi_enabled;
    let ssid = network.active_connections.iter().find_map(|c| match c {
        ActiveConnectionInfo::WiFi { name, .. } => Some(name.clone()),
        _ => None,
    });
    let wifi_service = AppState::network(cx).clone();
    let wifi = Tile {
        status: match (wifi_on, ssid) {
            (false, _) => "Off".into(),
            (true, Some(name)) => name.into(),
            (true, None) => "On".into(),
        },
        on: wifi_on,
        expanded: Some(expanded == ExpandedSection::WiFi),
        on_click: Some(Rc::new(move |_, _| {
            wifi_service.dispatch(NetworkCommand::ToggleWifi)
        })),
        on_expand: open(ExpandedSection::WiFi),
    };

    let bt_on = bluetooth.state == BluetoothState::Active;
    let connected = bluetooth.devices.iter().filter(|d| d.connected).count();
    let bt_service = AppState::bluetooth(cx).clone();
    let bt = Tile {
        status: match (bt_on, connected) {
            (false, _) => "Off".into(),
            (true, 0) => "On".into(),
            (true, n) => format!("{n} conn").into(),
        },
        on: bt_on,
        expanded: Some(expanded == ExpandedSection::Bluetooth),
        on_click: Some(Rc::new(move |_, _| {
            bt_service.dispatch(BluetoothCommand::Toggle)
        })),
        on_expand: open(ExpandedSection::Bluetooth),
    };

    let muted = audio.source_muted;
    let mic_service = AppState::audio(cx).clone();
    let mic = Tile {
        status: if muted { "Muted" } else { "On" }.into(),
        on: !muted,
        expanded: None,
        on_click: Some(Rc::new(move |_, _| {
            mic_service.dispatch(AudioCommand::ToggleSourceMute)
        })),
        on_expand: None,
    };

    let vpn = (!network.vpn_profiles.is_empty()).then(|| {
        let active: Vec<_> = network.vpn_profiles.iter().filter(|v| v.active).collect();
        let status = match active.as_slice() {
            [] => "Off".into(),
            [vpn] => vpn.name.clone().into(),
            many => format!("{} on", many.len()).into(),
        };
        let paths: Vec<_> = active.iter().map(|v| v.path.clone()).collect();
        let service = AppState::network(cx).clone();
        let pick = toggle.clone();
        Tile {
            status,
            on: !paths.is_empty(),
            expanded: Some(expanded == ExpandedSection::Vpn),
            // Off when any is on; otherwise pick one from the list.
            on_click: Some(Rc::new(move |_, cx| {
                if paths.is_empty() {
                    pick(ExpandedSection::Vpn, cx);
                }
                for path in &paths {
                    service.dispatch(NetworkCommand::DisconnectVpn(path.clone()));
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
