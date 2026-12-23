use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Div, Entity, FocusHandle, Focusable, ScrollHandle, div, point, size,
};
use ui::Handler;
use ui::patterns::PanelFrame;
use ui::patterns::control_center::{
    AudioRow, BluetoothCard, DeviceRow, Header, LevelSlider, NetworkRow, NetworkState,
    PasswordPrompt, PowerAction, Tile, Toggles, VpnRow, WifiCard, audio_card, bluetooth_card,
    levels_card, password_card, power_card, toggles, vpn_card, wifi_card,
};

use crate::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Section {
    None,
    Audio,
    Wifi,
    WifiConnecting,
    Password { error: bool },
    Bluetooth { empty: bool },
    Vpn,
    Power { confirm: bool },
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

fn noop() -> Option<Handler> {
    Some(Rc::new(|_, _| {}))
}

fn header(fixture: Fixture) -> Header {
    let (icon, color, level, status, profile) = if fixture.charging {
        (
            IconName::BatteryCharging,
            Color::Level(Level::Success),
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
        power_open: matches!(fixture.section, Section::Power { .. }),
        on_charge_limit: None,
        on_profile: noop(),
        on_config: None,
        on_power: None,
    }
}

fn level(id: &str, icon: IconName, value: u8, muted: bool, expanded: Option<bool>) -> LevelSlider {
    LevelSlider {
        id: id.to_string().into(),
        name: id.to_string().into(),
        icon,
        value,
        muted,
        tooltip: "Mute".into(),
        on_icon: None,
        on_change: None,
        on_step: None,
        expanded,
        on_expand: None,
    }
}

fn levels(fixture: Fixture, cx: &App) -> Div {
    let open = Some(fixture.section == Section::Audio);
    let volume = if fixture.charging {
        level("volume", IconName::VolumeOff, 72, true, open)
    } else {
        level("volume", IconName::Volume, 72, false, open)
    };
    let brightness =
        (!fixture.charging).then(|| level("brightness", IconName::Sun, 60, false, None));
    levels_card([Some(volume), brightness].into_iter().flatten(), cx)
}

fn tile(status: &str, on: bool, expanded: Option<bool>) -> Tile {
    Tile {
        status: status.to_string().into(),
        on,
        expanded,
        on_click: None,
        on_expand: None,
    }
}

fn tiles(fixture: Fixture) -> Div {
    let section = fixture.section;
    let wifi_open = matches!(
        section,
        Section::Wifi | Section::WifiConnecting | Section::Password { .. } | Section::Tooltip
    );
    let bt_status = if section == (Section::Bluetooth { empty: true }) {
        "On"
    } else {
        "WH-1000XM4"
    };
    let vpn_on = section == Section::Vpn;
    toggles(Toggles {
        wifi: tile("Studio 5G", true, Some(wifi_open)),
        bluetooth: tile(
            bt_status,
            true,
            Some(matches!(section, Section::Bluetooth { .. })),
        ),
        mic: tile(
            if fixture.mic_on { "On" } else { "Muted" },
            fixture.mic_on,
            None,
        ),
        vpn: (!fixture.charging)
            .then(|| tile(if vpn_on { "wg-home" } else { "Off" }, vpn_on, Some(vpn_on))),
        night_light: if fixture.charging {
            tile("Needs hyprsunset", false, None)
        } else {
            tile("On", true, None)
        },
        keep_awake: tile(
            if fixture.charging { "On" } else { "Off" },
            fixture.charging,
            None,
        ),
    })
}

fn audio(cx: &App) -> Div {
    let row = |name: &str, icon: IconName, active: bool| AudioRow {
        id: name.to_string().into(),
        name: name.to_string().into(),
        icon,
        active,
        on_click: None,
    };
    audio_card(
        vec![
            row("Built-in speakers", IconName::Volume, false),
            row("Studio Headset", IconName::Headphones, true),
        ],
        vec![row("Internal microphone", IconName::Mic, true)],
        cx,
    )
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

fn wifi(fixture: Fixture, cx: &App) -> Div {
    let networks = if fixture.section == Section::WifiConnecting {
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
    wifi_card(
        WifiCard {
            enabled: true,
            scanning: false,
            on_scan: None,
            networks,
        },
        cx,
    )
}

fn password(error: bool, field: Option<Entity<TextField>>, cx: &App) -> Div {
    password_card(
        PasswordPrompt {
            ssid: "Atelier 3F".into(),
            detail: "Secured · signal 64%".into(),
            field: field
                .map(IntoElement::into_any_element)
                .unwrap_or_else(|| div().into_any_element()),
            focused: true,
            error: error.then(|| "Wrong or missing password".into()),
            connecting: false,
            can_submit: true,
            on_cancel: None,
            on_connect: None,
        },
        cx,
    )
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
        battery: connected.then_some((IconName::BatteryMedium, 80, Level::Neutral)),
        busy: busy.map(|text| text.to_string().into()),
        hovered: false,
        on_click: None,
        on_disconnect: noop(),
        on_pair: noop(),
        on_remove: noop(),
    }
}

fn bluetooth(empty: bool, cx: &App) -> Div {
    let (paired, nearby) = if empty {
        (Vec::new(), Vec::new())
    } else {
        (
            vec![
                device("WH-1000XM4", IconName::Headphones, true, true, None),
                device("MX Master 3", IconName::Mouse, false, true, None),
            ],
            vec![device(
                "Keychron K2",
                IconName::Keyboard,
                false,
                false,
                Some("Pairing..."),
            )],
        )
    };
    bluetooth_card(
        BluetoothCard {
            discovering: !empty,
            on_scan: None,
            paired,
            nearby,
        },
        cx,
    )
}

fn vpn(cx: &App) -> Div {
    let row = |name: &str, active: bool| VpnRow {
        id: name.to_string().into(),
        name: name.to_string().into(),
        active,
        busy: None,
        on_click: None,
        on_disconnect: noop(),
    };
    vpn_card(vec![row("wg-home", true), row("Office", false)], cx)
}

fn power(confirm: bool, cx: &App) -> Div {
    power_card(confirm.then_some(PowerAction::Reboot), |_| noop(), cx)
}

/// One Figma state, drawn at 1:1 from the top left.
pub struct ControlCenterState {
    fixture: Fixture,
    scroll: ScrollHandle,
    tooltip: Option<Entity<Tooltip>>,
    field: Option<Entity<TextField>>,
    /// The prompt opens focused, as in the app.
    pending_focus: Option<FocusHandle>,
}

impl Render for ControlCenterState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(handle) = self.pending_focus.take() {
            window.focus(&handle, cx);
        }
        let fixture = self.fixture;
        let section: Option<AnyElement> = match fixture.section {
            Section::None => None,
            Section::Audio => Some(audio(cx).into_any_element()),
            Section::Wifi | Section::WifiConnecting | Section::Tooltip => {
                Some(wifi(fixture, cx).into_any_element())
            }
            Section::Password { error } => {
                Some(password(error, self.field.clone(), cx).into_any_element())
            }
            Section::Bluetooth { empty } => Some(bluetooth(empty, cx).into_any_element()),
            Section::Vpn => Some(vpn(cx).into_any_element()),
            Section::Power { confirm } => Some(power(confirm, cx).into_any_element()),
        };
        // gpui draws a tooltip at the pointer + 1.
        let tooltip = self.tooltip.clone().map(|tooltip| {
            tooltip.update(cx, |tooltip, _| *tooltip = forget_tooltip());
            let (x, y, side) = FORGET;
            div()
                .absolute()
                .left(px(x + side / 2. + 1.))
                .top(px(y + side / 2. + 1.))
                .child(tooltip)
        });

        div()
            .relative()
            .w(ui::patterns::control_center::panel_size().width)
            .h_full()
            .child(
                PanelFrame::new(&self.scroll)
                    .child(header(fixture))
                    .child(levels(fixture, cx))
                    .child(tiles(fixture))
                    .children(section),
            )
            .children(tooltip)
    }
}

/// Built at render: the panel width is a live token.
fn forget_tooltip() -> Tooltip {
    let (x, y, side) = FORGET;
    let forget = Bounds::new(point(px(x), px(y)), size(px(side), px(side)));
    let panel = Bounds::new(
        point(px(0.), px(0.)),
        size(ui::patterns::control_center::panel_size().width, px(482.)),
    );
    Tooltip::new("Forget network")
        .above(forget, forget.center())
        .inside(panel)
}

fn view(fixture: Fixture, cx: &mut App) -> AnyView {
    let tooltip = (fixture.section == Section::Tooltip).then(|| cx.new(|_| forget_tooltip()));
    let field = matches!(fixture.section, Section::Password { .. }).then(|| {
        cx.new(|cx| {
            TextField::with_value(cx, "hunter22")
                .bare()
                .masked('•')
                .placeholder("Password")
        })
    });
    let pending_focus = field.as_ref().map(|field| field.focus_handle(cx));
    cx.new(|_| ControlCenterState {
        fixture,
        scroll: ScrollHandle::new(),
        tooltip,
        field,
        pending_focus,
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
    view(state(Section::Power { confirm: false }), cx)
}

pub fn power_confirm(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Power { confirm: true }), cx)
}

pub fn audio_devices(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Audio), cx)
}

pub fn tooltip(_: &mut Window, cx: &mut App) -> AnyView {
    view(state(Section::Tooltip), cx)
}
