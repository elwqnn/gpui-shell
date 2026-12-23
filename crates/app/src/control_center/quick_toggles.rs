//! Quick toggles: WiFi, Bluetooth / Mic, VPN / Night light, Keep awake.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Div, SharedString};
use services::{
    AudioCommand, BluetoothCommand, Latest, NetworkCommand, SessionCommand, SessionSwitch,
};
use ui::Handler;
use ui::patterns::control_center::{Tile, Toggles, toggles};

use super::ControlCenter;
use crate::config::ActiveConfig;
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

/// A radio that switches faster than this shows no progress.
const SLOW_AFTER: Duration = Duration::from_millis(100);

/// The power switch of a radio while its command waits in the queue.
#[derive(Default)]
pub struct PowerSwitch {
    /// The state that the queued command sets.
    wanted: Option<bool>,
    slow: bool,
    timer: Latest,
}

impl PowerSwitch {
    /// Follow the queue: `pick` finds the switch in `view`.
    pub fn follow<V: 'static>(
        view: &mut V,
        pick: fn(&mut V) -> &mut Self,
        wanted: Option<bool>,
        cx: &mut Context<V>,
    ) {
        let switch = pick(view);
        if switch.wanted == wanted {
            return;
        }
        switch.wanted = wanted;
        switch.slow = false;

        let timer = cx.background_executor().timer(SLOW_AFTER);
        let this = cx.weak_entity();
        crate::task::spawn_latest(cx, &switch.timer, timer, move |(), cx| {
            this.update(cx, |view, cx| {
                pick(view).slow = true;
                cx.notify();
            })
            .ok();
        });
    }

    fn status(&self, label: SharedString) -> SharedString {
        match self.wanted.filter(|_| self.slow) {
            Some(true) => "Turning on...".into(),
            Some(false) => "Turning off...".into(),
            None => label,
        }
    }

    /// Sends the wanted state, so a second click cannot undo the first. No
    /// click while a command waits.
    fn on_click(&self, on: bool, set: impl FnOnce(bool) -> Handler) -> Option<Handler> {
        self.wanted.is_none().then(|| set(!on))
    }
}

pub fn wifi_wanted(pending: &[NetworkCommand]) -> Option<bool> {
    pending.iter().rev().find_map(|command| match command {
        NetworkCommand::SetWifiEnabled(on) => Some(*on),
        _ => None,
    })
}

pub fn bluetooth_wanted(pending: &[BluetoothCommand]) -> Option<bool> {
    pending.iter().rev().find_map(|command| match command {
        BluetoothCommand::SetPowered(on) => Some(*on),
        _ => None,
    })
}

fn session_tile(switch: &SessionSwitch, on_click: Handler) -> Tile {
    let status = match &switch.error {
        Some(error) => error.clone().into(),
        None => if switch.on { "On" } else { "Off" }.into(),
    };
    Tile {
        status,
        on: switch.on,
        expanded: None,
        on_click: Some(on_click),
        on_expand: None,
    }
}

pub fn tiles(panel: &ControlCenter, toggle: ToggleSection, cx: &App) -> Div {
    let ControlCenter {
        expanded,
        network,
        audio,
        session,
        wifi_switch,
        bluetooth_switch,
        ..
    } = panel;
    let expanded = *expanded;
    let open = |section: ExpandedSection| -> Option<Handler> {
        let toggle = toggle.clone();
        Some(Rc::new(move |_, cx| toggle(section, cx)))
    };

    let wifi = Tile {
        status: wifi_switch.status(Wifi::new(network).label()),
        on: network.wifi_enabled,
        expanded: Some(expanded == ExpandedSection::WiFi),
        on_click: wifi_switch.on_click(network.wifi_enabled, |on| {
            AppState::network(cx).command(NetworkCommand::SetWifiEnabled(on))
        }),
        on_expand: open(ExpandedSection::WiFi),
    };

    let bt_status = Bluetooth::new(&panel.bluetooth);
    let bt_on = !matches!(bt_status, Bluetooth::Off);
    let bt = Tile {
        on: bt_on,
        status: bluetooth_switch.status(bt_status.label()),
        expanded: Some(expanded == ExpandedSection::Bluetooth),
        on_click: bluetooth_switch.on_click(bt_on, |on| {
            AppState::bluetooth(cx).command(BluetoothCommand::SetPowered(on))
        }),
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

    let service = AppState::session(cx);
    let kelvin = cx.config().control_center.night_light_temperature;
    let night_light = SessionCommand::SetNightLight((!session.night_light.on).then_some(kelvin));
    let keep_awake = SessionCommand::SetKeepAwake(!session.keep_awake.on);

    toggles(Toggles {
        wifi,
        bluetooth: bt,
        mic,
        vpn,
        night_light: session_tile(&session.night_light, service.command(night_light)),
        keep_awake: session_tile(&session.keep_awake, service.command(keep_awake)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext};
    use std::cell::RefCell;

    /// What the click handler of a tile asks for.
    fn clicked(switch: &PowerSwitch, on: bool) -> Option<bool> {
        let asked = RefCell::new(None);
        switch
            .on_click(on, |wanted| {
                asked.replace(Some(wanted));
                Rc::new(|_, _| {})
            })
            .and(asked.take())
    }

    #[test]
    fn clicks_on_one_snapshot_ask_for_the_same_state() {
        let idle = PowerSwitch::default();
        assert_eq!([clicked(&idle, true); 2], [Some(false); 2]);
        assert_eq!([clicked(&idle, false); 2], [Some(true); 2]);
    }

    #[test]
    fn only_a_set_command_holds_the_switch() {
        assert_eq!(
            wifi_wanted(&[
                NetworkCommand::RequestScan,
                NetworkCommand::SetWifiEnabled(false)
            ]),
            Some(false)
        );
        assert_eq!(wifi_wanted(&[NetworkCommand::ToggleWifi]), None);
        assert_eq!(
            bluetooth_wanted(&[
                BluetoothCommand::SetPowered(true),
                BluetoothCommand::StartDiscovery
            ]),
            Some(true)
        );
        assert_eq!(bluetooth_wanted(&[BluetoothCommand::Toggle]), None);
    }

    #[gpui::test]
    fn a_slow_switch_takes_no_click_and_says_so_after_100_ms(cx: &mut TestAppContext) {
        let switch = cx.new(|_| PowerSwitch::default());
        let follow = |cx: &mut TestAppContext, wanted| {
            switch.update(cx, |this, cx| {
                PowerSwitch::follow(this, |this| this, wanted, cx)
            });
        };
        let after = |cx: &mut TestAppContext, ms| {
            cx.executor().advance_clock(Duration::from_millis(ms));
            cx.run_until_parked();
            switch.read_with(cx, |switch, _| {
                (switch.status("On".into()), clicked(switch, true))
            })
        };

        follow(cx, Some(false));
        assert_eq!(after(cx, 99), ("On".into(), None));
        assert_eq!(after(cx, 1), ("Turning off...".into(), None));
        follow(cx, None);
        assert_eq!(after(cx, 0), ("On".into(), Some(false)));

        follow(cx, Some(true));
        assert_eq!(after(cx, 60), ("On".into(), None));
        follow(cx, None);
        follow(cx, Some(true));
        assert_eq!(after(cx, 60), ("On".into(), None));
        assert_eq!(after(cx, 40), ("Turning on...".into(), None));
    }
}
