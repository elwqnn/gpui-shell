//! VPN section: saved VPN and WireGuard profiles.

use gpui::{App, Div};
use services::{NetworkCommand, NetworkData};
use ui::patterns::control_center::{VpnRow, vpn_card};

use crate::state::{AppState, Command};
use crate::status;

pub fn section(network: &NetworkData, cx: &App) -> Div {
    let service = AppState::network(cx);
    let pending = service.pending();
    let command = |command: NetworkCommand| service.command(command);
    let profiles = network
        .vpn_profiles
        .iter()
        .map(|vpn| {
            let busy = status::busy(&pending, vpn.path.as_str());
            let idle = busy.is_none();
            VpnRow {
                id: format!("vpn-{}", vpn.path.as_str()).into(),
                name: vpn.name.clone().into(),
                active: vpn.active,
                busy,
                on_click: (idle && !vpn.active)
                    .then(|| command(NetworkCommand::ConnectVpn(vpn.path.clone()))),
                on_disconnect: (idle && vpn.active)
                    .then(|| command(NetworkCommand::DisconnectVpn(vpn.path.clone()))),
            }
        })
        .collect();
    vpn_card(profiles, cx)
}
