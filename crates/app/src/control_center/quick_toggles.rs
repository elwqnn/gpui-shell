//! Quick toggles: WiFi, Bluetooth / Mic, VPN.

use std::rc::Rc;

use gpui::{App, Div};
use services::{
    ActiveConnectionInfo, AudioCommand, BluetoothCommand, BluetoothState, NetworkCommand,
};
use ui::patterns::control_center::tile_grid;
use ui::{IconName, ToggleTile, Toggleable};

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
    let expand = |section: ExpandedSection| {
        let toggle = toggle.clone();
        move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut App| toggle(section, cx)
    };

    let wifi_on = network.wifi_enabled;
    let ssid = network.active_connections.iter().find_map(|c| match c {
        ActiveConnectionInfo::WiFi { name, .. } => Some(name.clone()),
        _ => None,
    });
    let wifi_service = AppState::network(cx).clone();
    let wifi = ToggleTile::new(
        "wifi-toggle",
        if wifi_on {
            IconName::Wifi
        } else {
            IconName::WifiOff
        },
        "WiFi",
    )
    .status(match (wifi_on, ssid) {
        (false, _) => "Off".to_string(),
        (true, Some(name)) => name,
        (true, None) => "On".to_string(),
    })
    .toggle_state(wifi_on)
    .expanded(expanded == ExpandedSection::WiFi)
    .on_click(move |_, _, _| wifi_service.dispatch(NetworkCommand::ToggleWifi))
    .on_expand(expand(ExpandedSection::WiFi));

    let bt_on = bluetooth.state == BluetoothState::Active;
    let connected = bluetooth.devices.iter().filter(|d| d.connected).count();
    let bt_service = AppState::bluetooth(cx).clone();
    let bt = ToggleTile::new(
        "bt-toggle",
        if bt_on {
            IconName::Bluetooth
        } else {
            IconName::BluetoothOff
        },
        "Bluetooth",
    )
    .status(match (bt_on, connected) {
        (false, _) => "Off".to_string(),
        (true, 0) => "On".to_string(),
        (true, n) => format!("{n} conn"),
    })
    .toggle_state(bt_on)
    .expanded(expanded == ExpandedSection::Bluetooth)
    .on_click(move |_, _, _| bt_service.dispatch(BluetoothCommand::Toggle))
    .on_expand(expand(ExpandedSection::Bluetooth));

    let muted = audio.source_muted;
    let mic_service = AppState::audio(cx).clone();
    let mic = ToggleTile::new(
        "mic-toggle",
        if muted {
            IconName::MicOff
        } else {
            IconName::Mic
        },
        "Mic",
    )
    .status(if muted { "Muted" } else { "On" })
    .toggle_state(!muted)
    .on_click(move |_, _, _| mic_service.dispatch(AudioCommand::ToggleSourceMute));

    let vpn = (!network.vpn_profiles.is_empty()).then(|| {
        let active: Vec<_> = network.vpn_profiles.iter().filter(|v| v.active).collect();
        let status = match active.as_slice() {
            [] => "Off".to_string(),
            [vpn] => vpn.name.clone(),
            many => format!("{} on", many.len()),
        };
        let paths: Vec<_> = active.iter().map(|v| v.path.clone()).collect();
        let service = AppState::network(cx).clone();
        let pick = toggle.clone();
        ToggleTile::new("vpn-toggle", IconName::Shield, "VPN")
            .status(status)
            .toggle_state(!paths.is_empty())
            .expanded(expanded == ExpandedSection::Vpn)
            // Off when any is on; otherwise pick one from the list.
            .on_click(move |_, _, cx| {
                if paths.is_empty() {
                    pick(ExpandedSection::Vpn, cx);
                }
                for path in &paths {
                    service.dispatch(NetworkCommand::DisconnectVpn(path.clone()));
                }
            })
            .on_expand(expand(ExpandedSection::Vpn))
    });

    tile_grid(
        [Some(wifi), Some(bt), Some(mic), vpn]
            .into_iter()
            .flatten()
            .collect(),
    )
}
