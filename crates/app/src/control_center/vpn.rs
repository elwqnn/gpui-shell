//! VPN section: saved VPN and WireGuard profiles.

use std::rc::Rc;

use gpui::{App, Div};
use services::{NetworkCommand, NetworkData};
use ui::patterns::Handler;
use ui::patterns::control_center::{VpnRow, vpn_card};
use zbus::zvariant::OwnedObjectPath;

use crate::state::AppState;

pub fn section(network: &NetworkData, cx: &App) -> Div {
    let service = AppState::network(cx);
    let pending = service.pending();
    let command = |command: NetworkCommand| -> Handler {
        let service = service.clone();
        Rc::new(move |_, _| service.dispatch(command.clone()))
    };
    let profiles = network
        .vpn_profiles
        .iter()
        .map(|vpn| {
            let busy = activity(&pending, &vpn.path);
            let idle = busy.is_none();
            VpnRow {
                id: format!("vpn-{}", vpn.path.as_str()).into(),
                name: vpn.name.clone().into(),
                active: vpn.active,
                busy: busy.map(Into::into),
                on_click: (idle && !vpn.active)
                    .then(|| command(NetworkCommand::ConnectVpn(vpn.path.clone()))),
                on_disconnect: (idle && vpn.active)
                    .then(|| command(NetworkCommand::DisconnectVpn(vpn.path.clone()))),
            }
        })
        .collect();
    vpn_card(profiles, cx)
}

/// What the queue is doing to a profile right now.
fn activity(pending: &[NetworkCommand], path: &OwnedObjectPath) -> Option<&'static str> {
    pending.iter().rev().find_map(|command| match command {
        NetworkCommand::ConnectVpn(p) if p == path => Some("Connecting..."),
        NetworkCommand::DisconnectVpn(p) if p == path => Some("Disconnecting..."),
        _ => None,
    })
}
