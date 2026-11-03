use gpui::{AnyElement, Bounds, Div, ScrollHandle, div, point, size};
use ui::patterns::control_center::{
    ControlCenterPanel, DeviceRow, Header, Level, NetworkRow, NetworkState, PANEL_WIDTH,
    PasswordPrompt, Scan, VpnRow, card, power_row, scan_button, tile_grid,
};

use crate::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Section {
    None,
    Wifi,
    WifiConnecting,
    Password { error: bool },
    Bluetooth { empty: bool },
    Vpn,
    Power,
    Tooltip,
}

#[derive(Clone, Copy)]
struct Fixture {
    charging: bool,
    mic_on: bool,
    section: Section,
}

const fn state(section: Section) -> Fixture {
    Fixture {
        charging: false,
        mic_on: true,
        section,
    }
}

/// The forget button of the hovered row in state 11, from the Figma frame.
const FORGET: (f32, f32, f32) = (283., 356., 22.);

fn header(fixture: Fixture) -> Header {
    let (icon, color, level, status, profile) = if fixture.charging {
        (
            IconName::BatteryCharging,
            Color::Success,
            "64%",
            "Charging · limit 80%",
            IconName::Zap,
        )
    } else {
        (
            IconName::BatteryFull,
            Color::Default,
            "99%",
            "7h 50m remaining",
            IconName::Gauge,
        )
    };
    Header {
        battery_icon: icon,
        battery_color: color,
        level: level.into(),
        status: status.into(),
        charge_limit: Some(fixture.charging),
        profile_icon: profile,
        power_open: fixture.section == Section::Power,
        on_charge_limit: None,
        on_profile: None,
        on_config: None,
        on_power: None,
    }
}

fn level(id: &str, icon: IconName, value: u8, muted: bool) -> Level {
    Level {
        id: id.to_string().into(),
        icon,
        value,
        muted,
        tooltip: "Mute".into(),
        on_icon: None,
        on_change: None,
        on_decrease: None,
        on_increase: None,
    }
}

fn tiles(fixture: Fixture) -> Div {
    let section = fixture.section;
    let wifi_open = matches!(
        section,
        Section::Wifi | Section::WifiConnecting | Section::Password { .. } | Section::Tooltip
    );
    let bt_open = matches!(section, Section::Bluetooth { .. });
    let bt_status = if section == (Section::Bluetooth { empty: true }) {
        "On"
    } else {
        "1 conn"
    };
    let mic = if fixture.mic_on {
        ToggleTile::new("mic", IconName::Mic, "Mic")
            .status("On")
            .toggle_state(true)
    } else {
        ToggleTile::new("mic", IconName::MicOff, "Mic").status("Muted")
    };
    let vpn_on = section == Section::Vpn;
    let vpn = (!fixture.charging).then(|| {
        ToggleTile::new("vpn", IconName::Shield, "VPN")
            .status(if vpn_on { "wg-home" } else { "Off" })
            .toggle_state(vpn_on)
            .expanded(vpn_on)
    });
    tile_grid(
        [
            Some(
                ToggleTile::new("wifi", IconName::Wifi, "WiFi")
                    .status("Studio 5G")
                    .toggle_state(true)
                    .expanded(wifi_open),
            ),
            Some(
                ToggleTile::new("bt", IconName::Bluetooth, "Bluetooth")
                    .status(bt_status)
                    .toggle_state(true)
                    .expanded(bt_open),
            ),
            Some(mic),
            vpn,
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

fn noop() -> Option<ui::patterns::Handler> {
    Some(std::rc::Rc::new(|_, _| {}))
}

fn network(ssid: &str, signal: IconName, state: NetworkState, hovered: bool) -> NetworkRow {
    NetworkRow {
        id: ssid.to_string().into(),
        ssid: ssid.to_string().into(),
        signal,
        state,
        hovered,
        on_click: None,
        on_disconnect: noop(),
        on_forget: noop(),
    }
}

fn wifi(fixture: Fixture, cx: &App) -> AnyElement {
    let rows = if fixture.section == Section::WifiConnecting {
        vec![
            network("Studio 5G", IconName::Wifi, NetworkState::Connected, false),
            network(
                "Atelier 3F",
                IconName::WifiHigh,
                NetworkState::Connecting,
                false,
            ),
            network(
                "Café Public",
                IconName::WifiZero,
                NetworkState::Failed,
                false,
            ),
            network(
                "Studio 2.4G",
                IconName::WifiHigh,
                NetworkState::Saved,
                false,
            ),
        ]
    } else {
        let hover = fixture.section == Section::Tooltip;
        vec![
            network("Studio 5G", IconName::Wifi, NetworkState::Connected, false),
            network(
                "Studio 2.4G",
                IconName::WifiHigh,
                NetworkState::Saved,
                hover,
            ),
            network(
                "Atelier 3F",
                IconName::WifiLow,
                NetworkState::Secured,
                false,
            ),
            network("Café Public", IconName::WifiZero, NetworkState::Open, false),
        ]
    };
    card(cx)
        .child(PanelHeader::new("WiFi").child(scan_button("wifi-refresh", Scan::Idle, None)))
        .child(v_flex().children(rows))
        .into_any_element()
}

fn password(error: bool, cx: &App) -> AnyElement {
    card(cx)
        .child(PasswordPrompt {
            ssid: "Atelier 3F".into(),
            detail: "Secured · signal 64%".into(),
            field: render_masked_input_line(&InputBuffer::new("hunter22"), "Password", '•', cx),
            error: error.then(|| "Wrong or missing password".into()),
            connecting: false,
            can_submit: true,
            on_cancel: None,
            on_connect: None,
        })
        .into_any_element()
}

fn device(
    name: &str,
    icon: IconName,
    connected: bool,
    paired: bool,
    busy: Option<&str>,
) -> DeviceRow {
    DeviceRow {
        id: name.to_string().into(),
        name: name.to_string().into(),
        icon,
        connected,
        paired,
        battery: connected.then_some((IconName::BatteryMedium, 80)),
        busy: busy.map(|text| text.to_string().into()),
        hovered: false,
        on_click: None,
        on_disconnect: noop(),
        on_pair: noop(),
        on_remove: noop(),
    }
}

fn bluetooth(empty: bool, cx: &App) -> AnyElement {
    let header = PanelHeader::new("Bluetooth").child(scan_button(
        "bt-scan",
        if empty { Scan::Idle } else { Scan::Active },
        None,
    ));
    if empty {
        return card(cx)
            .child(header)
            .child(EmptyState::new("No paired devices"))
            .into_any_element();
    }
    card(cx)
        .child(header)
        .child(SectionLabel::new("Paired").count("2"))
        .child(
            v_flex()
                .child(device("WH-1000XM4", IconName::Headphones, true, true, None))
                .child(device("MX Master 3", IconName::Mouse, false, true, None)),
        )
        .child(SectionLabel::new("Nearby").count("1"))
        .child(v_flex().child(device(
            "Keychron K2",
            IconName::Keyboard,
            false,
            false,
            Some("Pairing..."),
        )))
        .into_any_element()
}

fn vpn(cx: &App) -> AnyElement {
    let row = |name: &str, active: bool| VpnRow {
        id: name.to_string().into(),
        name: name.to_string().into(),
        active,
        busy: None,
        on_click: None,
        on_disconnect: noop(),
    };
    card(cx)
        .child(PanelHeader::new("VPN"))
        .child(
            v_flex()
                .child(row("wg-home", true))
                .child(row("Office", false)),
        )
        .into_any_element()
}

fn power(cx: &App) -> AnyElement {
    card(cx)
        .child(PanelHeader::new("Power"))
        .child(
            v_flex()
                .child(power_row("sleep", IconName::Moon, "Sleep", noop()))
                .child(power_row("reboot", IconName::Refresh, "Reboot", noop()))
                .child(power_row("poweroff", IconName::Power, "Power off", noop())),
        )
        .into_any_element()
}

/// One Figma state, drawn at 1:1 from the top left.
pub struct ControlCenterState {
    fixture: Fixture,
    scroll: ScrollHandle,
}

impl Render for ControlCenterState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fixture = self.fixture;
        let section = match fixture.section {
            Section::None => None,
            Section::Wifi | Section::WifiConnecting | Section::Tooltip => Some(wifi(fixture, cx)),
            Section::Password { error } => Some(password(error, cx)),
            Section::Bluetooth { empty } => Some(bluetooth(empty, cx)),
            Section::Vpn => Some(vpn(cx)),
            Section::Power => Some(power(cx)),
        };
        let levels = card(cx)
            .child(level(
                "volume",
                if fixture.charging {
                    IconName::VolumeOff
                } else {
                    IconName::Volume
                },
                72,
                fixture.charging,
            ))
            .when(!fixture.charging, |card| {
                card.child(level("brightness", IconName::Sun, 60, false))
            });
        let tooltip = (fixture.section == Section::Tooltip).then(|| {
            let tooltip = Tooltip::new("Forget network");
            let (x, y, side) = FORGET;
            let at = tooltip_origin(
                Bounds::new(point(px(x), px(y)), size(px(side), px(side))),
                tooltip.chip_size(window),
                size(px(PANEL_WIDTH), window.viewport_size().height),
            );
            div()
                .absolute()
                .left(at.x)
                .top(at.y)
                .child(tooltip.chip(cx))
        });

        div()
            .relative()
            .w(px(PANEL_WIDTH))
            .h_full()
            .child(
                ControlCenterPanel::new(&self.scroll)
                    .child(header(fixture))
                    .child(levels)
                    .child(tiles(fixture))
                    .children(section),
            )
            .children(tooltip)
    }
}

fn view(fixture: Fixture, cx: &mut App) -> AnyView {
    cx.new(|_| ControlCenterState {
        fixture,
        scroll: ScrollHandle::new(),
    })
    .into()
}

pub fn default(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        Fixture {
            mic_on: false,
            ..state(Section::None)
        },
        cx,
    )
}

pub fn charging(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        Fixture {
            charging: true,
            ..state(Section::None)
        },
        cx,
    )
}

pub fn wifi_list(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Wifi), cx)
}

pub fn wifi_connecting(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::WifiConnecting), cx)
}

pub fn wifi_password(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Password { error: false }), cx)
}

pub fn password_error(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Password { error: true }), cx)
}

pub fn bluetooth_list(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Bluetooth { empty: false }), cx)
}

pub fn bluetooth_empty(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Bluetooth { empty: true }), cx)
}

pub fn vpn_list(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Vpn), cx)
}

pub fn power_open(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Power), cx)
}

pub fn tooltip(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Tooltip), cx)
}
