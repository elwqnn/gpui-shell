//! VPN section: saved VPN and WireGuard profiles.

use std::rc::Rc;

use gpui::{App, Div, prelude::*};
use services::NetworkCommand;
use ui::patterns::Handler;
use ui::patterns::control_center::{VpnRow, card};
use ui::{EmptyState, PanelHeader, v_flex};
use zbus::zvariant::OwnedObjectPath;

use crate::state::AppState;

pub fn section(cx: &App) -> Div {
    let service = AppState::network(cx);
    let profiles = service.get().vpn_profiles;
    let pending = service.pending();
    let command = |command: NetworkCommand| -> Handler {
        let service = service.clone();
        Rc::new(move |_, _| service.dispatch(command.clone()))
    };

    card(cx)
        .child(PanelHeader::new("VPN"))
        .when(profiles.is_empty(), |card| {
            card.child(EmptyState::new("No VPN profiles"))
        })
        .when(!profiles.is_empty(), |card| {
            card.child(v_flex().children(profiles.into_iter().map(|vpn| {
                let busy = activity(&pending, &vpn.path);
                let idle = busy.is_none();
                VpnRow {
                    id: format!("vpn-{}", vpn.path.as_str()).into(),
                    name: vpn.name.into(),
                    active: vpn.active,
                    busy: busy.map(Into::into),
                    on_click: (idle && !vpn.active)
                        .then(|| command(NetworkCommand::ConnectVpn(vpn.path.clone()))),
                    on_disconnect: (idle && vpn.active)
                        .then(|| command(NetworkCommand::DisconnectVpn(vpn.path.clone()))),
                }
            })))
        })
}

/// What the queue is doing to a profile right now.
fn activity(pending: &[NetworkCommand], path: &OwnedObjectPath) -> Option<&'static str> {
    pending.iter().rev().find_map(|command| match command {
        NetworkCommand::ConnectVpn(p) if p == path => Some("Connecting..."),
        NetworkCommand::DisconnectVpn(p) if p == path => Some("Disconnecting..."),
        _ => None,
    })
}
