//! The control center: header, levels, tiles, section cards and rows.
//! The app fills them from the services, the stories from fixtures.

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Window,
    div, prelude::*,
};

use strum::IntoEnumIterator;

use super::surface::{card, on_click};
use crate::components::focus::on_delete;
use crate::traits::Handler;
use crate::{
    ActiveTheme, Banner, Button, ButtonCommon, ButtonSize, ButtonStyle, Chip, Clickable, Color,
    Disableable, Divider, EmptyState, Expands, F32Handler, Icon, IconButton, IconName, IconSize,
    InputField, Label, LabelCommon, Level, LevelDot, ListItem, PanelHeader, Radius, SectionLabel,
    Slider, Spacing, Spinner, Stepper, TextRole, ToggleTile, Toggleable, dimension, h_flex,
    swap_on_row_hover, tooltip_above, v_flex,
};

/// The control center window: its width and the height its content fits under.
pub fn panel_size() -> gpui::Size<gpui::Pixels> {
    gpui::size(
        dimension(|s| s.control_center_width),
        dimension(|s| s.control_center_max_height),
    )
}

pub fn icon_button(
    id: impl Into<SharedString>,
    icon: IconName,
    tooltip: impl Into<SharedString>,
    size: ButtonSize,
    handler: Option<Handler>,
) -> IconButtonSpec {
    IconButtonSpec {
        id: id.into(),
        icon,
        tooltip: tooltip.into(),
        size,
        active: false,
        round: false,
        icon_color: None,
        spinning: false,
        handler,
    }
}

#[derive(IntoElement)]
pub struct IconButtonSpec {
    id: SharedString,
    icon: IconName,
    tooltip: SharedString,
    size: ButtonSize,
    active: bool,
    round: bool,
    icon_color: Option<Color>,
    spinning: bool,
    handler: Option<Handler>,
}

impl IconButtonSpec {
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    pub fn icon_color(mut self, color: Color) -> Self {
        self.icon_color = Some(color);
        self
    }

    /// Busy: the icon turns, and the button takes no click but keeps the focus.
    fn spinning(mut self, spinning: bool) -> Self {
        self.spinning = spinning;
        self
    }
}

impl RenderOnce for IconButtonSpec {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let spinner = Spinner::new().icon(self.icon).size(IconSize::Medium);
        let button = IconButton::new(self.id.clone(), self.icon)
            .aria_label(self.tooltip.clone())
            .size(self.size)
            .toggle_state(self.active)
            .when(self.round, IconButton::round)
            .when_some(self.icon_color, IconButton::icon_color)
            .when(self.spinning, |button| button.busy(spinner))
            .when_some(on_click(self.handler), Clickable::on_click);
        tooltip_above(
            ElementId::Name(format!("{}-tip", self.id).into()),
            self.tooltip,
            button,
        )
    }
}

#[derive(IntoElement)]
pub struct Header {
    pub battery_icon: IconName,
    pub battery_color: Color,
    pub level: SharedString,
    pub status: SharedString,
    /// `None` when the battery has no charge limit.
    pub charge_limit: Option<bool>,
    pub profile_icon: IconName,
    pub power_open: bool,
    pub on_charge_limit: Option<Handler>,
    /// `None` hides the button: no power profile service answers.
    pub on_profile: Option<Handler>,
    pub on_config: Option<Handler>,
    pub on_power: Option<Handler>,
}

impl RenderOnce for Header {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let md = ButtonSize::Default;
        h_flex()
            .w_full()
            .h(dimension(|s| s.control_xlarge))
            .gap(Spacing::Medium.pixels())
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .pl(Spacing::Large.pixels())
                    .gap(Spacing::Medium.pixels())
                    .child(
                        Icon::new(self.battery_icon)
                            .size(IconSize::Large)
                            .color(self.battery_color),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(Label::new(self.level).size(TextRole::DataMd))
                            .child(
                                Label::new(self.status)
                                    .size(TextRole::Tag)
                                    .color(Color::Muted)
                                    .truncate(),
                            ),
                    ),
            )
            .when_some(self.charge_limit, |row, on| {
                row.child(
                    icon_button(
                        "charge-limit",
                        IconName::Heart,
                        "Charge limit",
                        md,
                        self.on_charge_limit,
                    )
                    .active(on),
                )
            })
            .when_some(self.on_profile, |row, handler| {
                row.child(icon_button(
                    "power-profile",
                    self.profile_icon,
                    "Power profile",
                    md,
                    Some(handler),
                ))
            })
            .child(Divider::vertical().length(IconSize::Medium.pixels()))
            .child(icon_button("config", IconName::Sliders, "Settings", md, self.on_config).round())
            .child(
                icon_button("power", IconName::Power, "Power", md, self.on_power)
                    .round()
                    .active(self.power_open),
            )
    }
}

#[derive(IntoElement)]
pub struct LevelSlider {
    pub id: SharedString,
    /// What a screen reader calls the slider.
    pub name: SharedString,
    pub icon: IconName,
    pub value: u8,
    pub muted: bool,
    pub tooltip: SharedString,
    pub on_icon: Option<Handler>,
    pub on_change: Option<F32Handler>,
    /// The -/+ buttons, with the signed step of 5.
    pub on_step: Option<F32Handler>,
    /// Whether the audio devices are open; `None` leaves the chevron's place
    /// empty, so every slider of the card has the same width.
    pub expanded: Option<bool>,
    pub on_expand: Option<Handler>,
}

impl RenderOnce for LevelSlider {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let id = |part: &str| SharedString::from(format!("{}-{part}", self.id));
        let chevron = self.expanded.map(|open| {
            icon_button(
                id("expand"),
                Expands::Below.chevron(open),
                "Audio devices",
                ButtonSize::Compact,
                self.on_expand,
            )
        });
        h_flex()
            .w_full()
            .gap(Spacing::Medium.pixels())
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(Spacing::Medium.pixels())
                    .child(
                        icon_button(
                            id("icon"),
                            self.icon,
                            self.tooltip,
                            ButtonSize::Default,
                            self.on_icon,
                        )
                        .when(self.muted, |button| button.icon_color(Color::Muted)),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Slider::new(id("slider"), f32::from(self.value))
                                .aria_label(self.name)
                                .step(1.)
                                .show_value(true)
                                .unit("%")
                                .muted(self.muted)
                                .when_some(self.on_change.clone(), |slider, handler| {
                                    slider.on_change(move |value, window, cx| {
                                        handler(value, window, cx)
                                    })
                                }),
                        ),
                    ),
            )
            .child(
                Stepper::new(id("step"), f64::from(self.value))
                    .step(5.)
                    .inline()
                    .when_some(self.on_step, |stepper, handler| {
                        let value = f64::from(self.value);
                        stepper.on_change(move |next, window, cx| {
                            handler((next - value) as f32, window, cx)
                        })
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .size(ButtonSize::Compact.height())
                    .children(chevron),
            )
    }
}

pub fn levels_card(levels: impl IntoIterator<Item = LevelSlider>, cx: &App) -> Div {
    card(cx).children(levels)
}

/// `expanded: None` has no chevron zone.
pub struct Tile {
    pub status: SharedString,
    pub on: bool,
    pub expanded: Option<bool>,
    pub on_click: Option<Handler>,
    pub on_expand: Option<Handler>,
}

pub struct Toggles {
    pub wifi: Tile,
    pub bluetooth: Tile,
    pub mic: Tile,
    pub vpn: Option<Tile>,
    pub night_light: Tile,
    pub keep_awake: Tile,
}

pub fn toggles(toggles: Toggles) -> Div {
    let tile = |id: &'static str, icon: IconName, label: &'static str, tile: Tile| {
        ToggleTile::new(id, icon, label)
            .status(tile.status)
            .toggle_state(tile.on)
            .when_some(tile.expanded, ToggleTile::expanded)
            .when_some(tile.on_click, |this, handler| {
                this.on_click(move |_, window, cx| handler(window, cx))
            })
            .when_some(tile.on_expand, |this, handler| {
                this.on_expand(move |_, window, cx| handler(window, cx))
            })
    };
    let Toggles {
        wifi,
        bluetooth,
        mic,
        vpn,
        night_light,
        keep_awake,
    } = toggles;
    let wifi_icon = if wifi.on {
        IconName::Wifi
    } else {
        IconName::WifiOff
    };
    let bluetooth_icon = if bluetooth.on {
        IconName::Bluetooth
    } else {
        IconName::BluetoothOff
    };
    let mic_icon = if mic.on {
        IconName::Mic
    } else {
        IconName::MicOff
    };
    tile_grid(
        [
            Some(tile("wifi-toggle", wifi_icon, "WiFi", wifi)),
            Some(tile("bt-toggle", bluetooth_icon, "Bluetooth", bluetooth)),
            Some(tile("mic-toggle", mic_icon, "Mic", mic)),
            vpn.map(|vpn| tile("vpn-toggle", IconName::Shield, "VPN", vpn)),
            Some(tile(
                "night-light-toggle",
                IconName::SunDim,
                "Night light",
                night_light,
            )),
            Some(tile(
                "keep-awake-toggle",
                IconName::Eye,
                "Keep awake",
                keep_awake,
            )),
        ]
        .into_iter()
        .flatten(),
    )
}

/// Two tiles a row; an odd last tile spans the row rather than sit by a hole.
fn tile_grid(tiles: impl IntoIterator<Item = ToggleTile>) -> Div {
    let mut grid = v_flex().w_full().gap(Spacing::Medium.pixels());
    let mut tiles = tiles.into_iter();
    while let Some(first) = tiles.next() {
        grid = grid.child(
            h_flex()
                .w_full()
                .gap(Spacing::Medium.pixels())
                .child(first)
                .children(tiles.next()),
        );
    }
    grid
}

/// WiFi spins while it scans; Bluetooth stays on while it discovers.
fn scan_button(
    id: &'static str,
    spinning: bool,
    active: bool,
    handler: Option<Handler>,
) -> IconButtonSpec {
    icon_button(id, IconName::Refresh, "Scan", ButtonSize::Default, handler)
        .active(active)
        .spinning(spinning)
}

/// One status line of a list: icon, label, the busy (or failed) word under
/// it, and a level. A non-neutral level draws the row selected in its tone.
#[derive(IntoElement)]
struct StatusRow {
    id: SharedString,
    icon: IconName,
    label: SharedString,
    busy: Option<SharedString>,
    level: Level,
    /// Pins the hover, for a story.
    hovered: bool,
    on_click: Option<Handler>,
    /// Runs on the Delete key: the keyboard does not reach a hover-only button.
    on_delete: Option<Handler>,
    trailing: Vec<AnyElement>,
    /// The trailing items while hovered, when the row has hover-only actions.
    hover: Option<Vec<AnyElement>>,
}

impl RenderOnce for StatusRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let items = |items: Vec<AnyElement>| h_flex().gap(Spacing::Medium.pixels()).children(items);
        let selected = self.level != Level::Neutral;
        let end = match self.hover {
            Some(hover) if self.hovered => Some(items(hover).into_any_element()),
            Some(hover) => {
                Some(swap_on_row_hover(items(self.trailing), items(hover)).into_any_element())
            }
            None => (!self.trailing.is_empty()).then(|| items(self.trailing).into_any_element()),
        };
        let pinned = self.hovered && !selected;
        let hover_fill = cx.theme().colors().element_hover;

        let item = ListItem::new(ElementId::Name(self.id))
            .start_slot(
                Icon::new(self.icon)
                    .size(IconSize::Medium)
                    .color(Color::Level(self.level)),
            )
            .label(self.label)
            .keep_focus()
            .when_some(self.busy, ListItem::sublabel)
            .toggle_state(selected)
            .when_some(self.on_click, |item, handler| {
                item.on_click(move |_, window, cx| handler(window, cx))
            })
            .when_some(end, ListItem::end_slot);

        let row = div()
            .w_full()
            .rounded(Radius::Large.pixels())
            .when(pinned, |row| row.bg(hover_fill))
            .child(item);
        on_delete(row, self.on_delete)
    }
}

/// The level of a row that is on (connected, active) or idle.
fn on(on: bool) -> Level {
    if on { Level::Accent } else { Level::Neutral }
}

fn spinner() -> AnyElement {
    Spinner::new()
        .size(IconSize::Medium)
        .color(Color::Accent)
        .into_any_element()
}

fn row_button(
    id: &SharedString,
    part: &str,
    icon: IconName,
    tooltip: &'static str,
    handler: &Option<Handler>,
) -> Option<AnyElement> {
    handler.clone().map(|handler| {
        icon_button(
            format!("{id}-{part}"),
            icon,
            tooltip,
            ButtonSize::Compact,
            Some(handler),
        )
        .into_any_element()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkState {
    Connected,
    Saved,
    /// Secured, and no password is saved.
    Secured,
    Open,
    Connecting,
    Failed,
}

#[derive(IntoElement)]
pub struct NetworkRow {
    pub id: SharedString,
    pub ssid: SharedString,
    pub signal: IconName,
    pub state: NetworkState,
    pub hovered: bool,
    pub on_click: Option<Handler>,
    pub on_disconnect: Option<Handler>,
    /// Shows on hover.
    pub on_forget: Option<Handler>,
}

impl RenderOnce for NetworkRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let busy = match self.state {
            NetworkState::Connecting => Some("Connecting...".into()),
            NetworkState::Failed => Some("Connection failed".into()),
            _ => None,
        };
        let trailing = |hovered: bool| -> Vec<AnyElement> {
            let item = match self.state {
                NetworkState::Connected => row_button(
                    &self.id,
                    "disconnect",
                    IconName::Close,
                    "Disconnect",
                    &self.on_disconnect,
                ),
                NetworkState::Saved => Some(Chip::new("Saved").into_any_element()),
                NetworkState::Secured => Some(
                    Icon::new(IconName::Lock)
                        .size(IconSize::Medium)
                        .color(Color::Muted)
                        .into_any_element(),
                ),
                NetworkState::Open => None,
                NetworkState::Connecting => Some(spinner()),
                NetworkState::Failed => Some(LevelDot(Level::Error).into_any_element()),
            };
            let forget = hovered
                .then(|| {
                    row_button(
                        &self.id,
                        "forget",
                        IconName::Trash,
                        "Forget network",
                        &self.on_forget,
                    )
                })
                .flatten();
            item.into_iter().chain(forget).collect()
        };
        StatusRow {
            id: self.id.clone(),
            icon: self.signal,
            label: self.ssid.clone(),
            busy,
            level: on(self.state == NetworkState::Connected),
            hovered: self.hovered,
            on_click: self.on_click.clone(),
            on_delete: self.on_forget.clone(),
            trailing: trailing(false),
            hover: self.on_forget.is_some().then(|| trailing(true)),
        }
    }
}

#[derive(IntoElement)]
pub struct DeviceRow {
    pub id: SharedString,
    pub name: SharedString,
    pub icon: IconName,
    pub connected: bool,
    pub paired: bool,
    /// The battery icon, charge and level of a connected device.
    pub battery: Option<(IconName, u8, Level)>,
    /// "Pairing...", "Removing..." while the queue works on it.
    pub busy: Option<SharedString>,
    pub hovered: bool,
    pub on_click: Option<Handler>,
    pub on_disconnect: Option<Handler>,
    pub on_pair: Option<Handler>,
    /// Shows on hover.
    pub on_remove: Option<Handler>,
}

impl RenderOnce for DeviceRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let removable = self.busy.is_none() && self.paired && self.on_remove.is_some();
        let trailing = |hovered: bool| -> Vec<AnyElement> {
            let mut items = Vec::new();
            if self.busy.is_some() {
                items.push(spinner());
                return items;
            }
            if self.connected
                && let Some((icon, charge, level)) = self.battery
            {
                let color = match level {
                    Level::Neutral => Color::Muted,
                    level => Color::Level(level),
                };
                items.push(
                    h_flex()
                        .gap(Spacing::Medium.pixels())
                        .child(Icon::new(icon).size(IconSize::Medium).color(color))
                        .child(
                            Label::new(crate::format::percent(charge))
                                .size(TextRole::DataSm)
                                .color(color),
                        )
                        .into_any_element(),
                );
            }
            if self.connected {
                items.extend(row_button(
                    &self.id,
                    "disconnect",
                    IconName::Close,
                    "Disconnect",
                    &self.on_disconnect,
                ));
            }
            if !self.paired {
                items.extend(row_button(
                    &self.id,
                    "pair",
                    IconName::Plus,
                    "Pair",
                    &self.on_pair,
                ));
            }
            if hovered && removable {
                items.extend(row_button(
                    &self.id,
                    "remove",
                    IconName::Trash,
                    "Remove device",
                    &self.on_remove,
                ));
            }
            items
        };
        StatusRow {
            id: self.id.clone(),
            icon: self.icon,
            label: self.name.clone(),
            busy: self.busy.clone(),
            level: on(self.connected),
            hovered: self.hovered,
            on_click: self.on_click.clone(),
            on_delete: self.on_remove.clone().filter(|_| removable),
            trailing: trailing(false),
            hover: removable.then(|| trailing(true)),
        }
    }
}

#[derive(IntoElement)]
pub struct VpnRow {
    pub id: SharedString,
    pub name: SharedString,
    pub active: bool,
    pub busy: Option<SharedString>,
    pub on_click: Option<Handler>,
    pub on_disconnect: Option<Handler>,
}

impl RenderOnce for VpnRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let trailing = if self.busy.is_some() {
            Some(spinner())
        } else if self.active {
            row_button(
                &self.id,
                "disconnect",
                IconName::Close,
                "Disconnect",
                &self.on_disconnect,
            )
        } else {
            None
        };
        StatusRow {
            id: self.id,
            icon: IconName::Shield,
            label: self.name,
            busy: self.busy,
            level: on(self.active),
            hovered: false,
            on_click: self.on_click,
            on_delete: None,
            trailing: trailing.into_iter().collect(),
            hover: None,
        }
    }
}

/// An audio output or input; the active one is the default.
#[derive(IntoElement)]
pub struct AudioRow {
    pub id: SharedString,
    pub name: SharedString,
    pub icon: IconName,
    pub active: bool,
    pub on_click: Option<Handler>,
}

impl RenderOnce for AudioRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        StatusRow {
            id: self.id,
            icon: self.icon,
            label: self.name,
            busy: None,
            level: on(self.active),
            hovered: false,
            on_click: self.on_click,
            on_delete: None,
            trailing: Vec::new(),
            hover: None,
        }
    }
}

/// No handler shows the row disabled.
fn power_row(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    handler: Option<Handler>,
) -> ListItem {
    ListItem::new(id)
        .icon(icon)
        .label(label)
        .disabled(handler.is_none())
        .when_some(handler, |item, handler| {
            item.on_click(move |_, window, cx| handler(window, cx))
        })
}

#[derive(IntoElement)]
pub struct PasswordPrompt {
    pub ssid: SharedString,
    pub detail: SharedString,
    /// The masked input line.
    pub field: AnyElement,
    pub focused: bool,
    pub error: Option<SharedString>,
    pub connecting: bool,
    pub can_submit: bool,
    pub on_cancel: Option<Handler>,
    pub on_connect: Option<Handler>,
}

impl RenderOnce for PasswordPrompt {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let label = if self.connecting {
            "Connecting..."
        } else {
            "Connect"
        };
        v_flex()
            .w_full()
            .gap(Spacing::Medium.pixels())
            .child(
                h_flex()
                    .w_full()
                    .pl(Spacing::Large.pixels())
                    .gap(Spacing::Medium.pixels())
                    .child(
                        Icon::new(IconName::Lock)
                            .size(IconSize::Medium)
                            .color(Color::Accent),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(Label::new(self.ssid).size(TextRole::Title).truncate())
                            .child(
                                Label::new(self.detail)
                                    .size(TextRole::Tag)
                                    .color(Color::Muted)
                                    .truncate(),
                            ),
                    )
                    .child(icon_button(
                        "wifi-cancel",
                        IconName::Close,
                        "Cancel",
                        ButtonSize::Compact,
                        self.on_cancel,
                    )),
            )
            .child(
                InputField::new(self.field)
                    .icon(IconName::Lock)
                    .focused(self.focused && self.error.is_none())
                    .error(self.error.is_some()),
            )
            .when_some(self.error, |prompt, error| {
                prompt.child(Banner::new(Level::Error, error))
            })
            .child(
                h_flex().w_full().justify_end().child(
                    Button::new("wifi-connect", label)
                        .style(ButtonStyle::Filled)
                        .end_icon(IconName::CornerDownLeft)
                        .disabled(!self.can_submit)
                        .when_some(on_click(self.on_connect), Clickable::on_click),
                ),
            )
    }
}

pub struct WifiCard {
    pub enabled: bool,
    pub scanning: bool,
    pub on_scan: Option<Handler>,
    pub networks: Vec<NetworkRow>,
}

pub fn wifi_card(wifi: WifiCard, cx: &App) -> Div {
    let header = PanelHeader::new("WiFi").child(scan_button(
        "wifi-refresh",
        wifi.scanning,
        false,
        wifi.on_scan,
    ));
    card(cx)
        .child(header)
        .map(|card| match (wifi.enabled, wifi.networks.is_empty()) {
            (false, _) => card.child(EmptyState::new("WiFi is off")),
            (true, true) => card.child(EmptyState::new("No networks found")),
            (true, false) => card.child(v_flex().children(wifi.networks)),
        })
}

pub fn password_card(prompt: PasswordPrompt, cx: &App) -> Div {
    card(cx).child(prompt)
}

/// The rows of a card under their name and count; no rows draw nothing.
fn group(name: &'static str, rows: Vec<impl IntoElement>) -> Vec<AnyElement> {
    if rows.is_empty() {
        return Vec::new();
    }
    vec![
        SectionLabel::new(name)
            .count(rows.len().to_string())
            .into_any_element(),
        v_flex().children(rows).into_any_element(),
    ]
}

pub fn audio_card(outputs: Vec<AudioRow>, inputs: Vec<AudioRow>, cx: &App) -> Div {
    let empty = outputs.is_empty() && inputs.is_empty();
    card(cx)
        .child(PanelHeader::new("Audio"))
        .when(empty, |card| {
            card.child(EmptyState::new("No audio devices"))
        })
        .children(group("Output", outputs))
        .children(group("Input", inputs))
}

pub struct BluetoothCard {
    pub discovering: bool,
    pub on_scan: Option<Handler>,
    pub paired: Vec<DeviceRow>,
    pub nearby: Vec<DeviceRow>,
}

pub fn bluetooth_card(bluetooth: BluetoothCard, cx: &App) -> Div {
    let BluetoothCard {
        discovering,
        on_scan,
        paired,
        nearby,
    } = bluetooth;
    let empty = paired.is_empty() && nearby.is_empty();
    card(cx)
        .child(PanelHeader::new("Bluetooth").child(scan_button(
            "bt-scan",
            false,
            discovering,
            on_scan,
        )))
        .when(empty, |card| {
            card.child(EmptyState::new("No paired devices"))
        })
        .children(group("Paired", paired))
        .children(group("Nearby", nearby))
}

pub fn vpn_card(profiles: Vec<VpnRow>, cx: &App) -> Div {
    card(cx).child(PanelHeader::new("VPN")).map(|card| {
        if profiles.is_empty() {
            card.child(EmptyState::new("No VPN profiles"))
        } else {
            card.child(v_flex().children(profiles))
        }
    })
}

/// What the Power section can do, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter)]
pub enum PowerAction {
    Lock,
    Sleep,
    LogOut,
    Reboot,
    PowerOff,
}

impl PowerAction {
    /// It ends the session, so the first press only asks.
    pub fn confirms(self) -> bool {
        matches!(self, Self::LogOut | Self::Reboot | Self::PowerOff)
    }

    pub fn row(self) -> (&'static str, IconName, &'static str) {
        match self {
            Self::Lock => ("power-lock", IconName::Lock, "Lock"),
            Self::Sleep => ("power-sleep", IconName::Moon, "Sleep"),
            Self::LogOut => ("power-logout", IconName::LogOut, "Log out"),
            Self::Reboot => ("power-reboot", IconName::Refresh, "Reboot"),
            Self::PowerOff => ("power-poweroff", IconName::Power, "Power off"),
        }
    }
}

/// `confirm` is the action that waits for its second press. No handler shows
/// an action disabled.
pub fn power_card(
    confirm: Option<PowerAction>,
    handler: impl Fn(PowerAction) -> Option<Handler>,
    cx: &App,
) -> Div {
    let rows = PowerAction::iter().map(|action| {
        let (id, icon, label) = action.row();
        let label = if confirm == Some(action) {
            "Confirm"
        } else {
            label
        };
        power_row(id, icon, label, handler(action))
    });
    card(cx)
        .child(PanelHeader::new("Power"))
        .child(v_flex().children(rows))
}
