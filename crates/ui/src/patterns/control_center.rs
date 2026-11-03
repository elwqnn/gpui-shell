//! The control center: panel, header, levels, tiles, section cards and rows.
//! The app fills them from the services, the stories from fixtures.

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, RenderOnce, ScrollHandle,
    SharedString, Window, div, prelude::*, px,
};
use smallvec::SmallVec;

use super::launcher::Handler;
use super::{PanelSurface, panel_scrollbar, surface_gap, surface_padding};
use crate::{
    ActiveTheme, Banner, Button, ButtonCommon, ButtonSize, ButtonStyle, Chip, Clickable, Color,
    Disableable, Divider, EmptyState, F32Handler, Icon, IconButton, IconName, IconSize, Indicator,
    InputField, Label, LabelCommon, ListItem, PanelHeader, Radius, SectionLabel, Severity, Slider,
    Spacing, Spinner, TextRole, ToggleTile, Toggleable, h_flex, swap_on_row_hover, tooltip_above,
    v_flex,
};

pub const PANEL_WIDTH: f32 = 340.;
pub const PANEL_MAX_HEIGHT: f32 = 900.;

/// The panel chrome. Its content scrolls once the window stops growing.
#[derive(IntoElement)]
pub struct ControlCenterPanel {
    scroll: ScrollHandle,
    opacity: Option<f32>,
    children: SmallVec<[AnyElement; 4]>,
}

impl ControlCenterPanel {
    pub fn new(scroll: &ScrollHandle) -> Self {
        Self {
            scroll: scroll.clone(),
            opacity: None,
            children: SmallVec::new(),
        }
    }

    pub fn opacity(mut self, opacity: Option<f32>) -> Self {
        self.opacity = opacity;
        self
    }
}

impl ParentElement for ControlCenterPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ControlCenterPanel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        v_flex()
            .relative()
            .w_full()
            .max_h_full()
            .p(surface_padding())
            .panel_surface_with(self.opacity, cx)
            .text_color(cx.theme().colors().text)
            .child(
                v_flex()
                    .id("control-center-scroll")
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .gap(surface_gap())
                    .children(self.children),
            )
            .child(panel_scrollbar(self.scroll))
    }
}

/// `shell/card`: one well inside the panel.
pub fn card(cx: &App) -> Div {
    v_flex()
        .w_full()
        .p(surface_padding())
        .gap(surface_gap())
        .panel_card(cx)
}

fn on_click(
    handler: Option<Handler>,
) -> Option<impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static> {
    handler.map(|handler| {
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            // A button in a row must not also click the row.
            cx.stop_propagation();
            handler(window, cx)
        }
    })
}

/// `shell/icon-button` with its tooltip above it.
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
}

impl RenderOnce for IconButtonSpec {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let button = IconButton::new(self.id.clone(), self.icon)
            .size(self.size)
            .toggle_state(self.active)
            .when(self.round, IconButton::round)
            .when_some(self.icon_color, IconButton::icon_color)
            .when_some(on_click(self.handler), Clickable::on_click);
        tooltip_above(
            ElementId::Name(format!("{}-tip", self.id).into()),
            self.tooltip,
            button,
        )
    }
}

/// `control-center/header`: battery, then the panel's own buttons.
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
    pub on_profile: Option<Handler>,
    pub on_config: Option<Handler>,
    pub on_power: Option<Handler>,
}

impl RenderOnce for Header {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let md = ButtonSize::Default;
        h_flex()
            .w_full()
            .h(px(36.))
            .gap(Spacing::Medium.pixels())
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .pl(px(10.))
                    .gap(px(10.))
                    .child(
                        Icon::new(self.battery_icon)
                            .size(IconSize::design(18.))
                            .color(self.battery_color),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(Label::new(self.level).role(TextRole::DataMd))
                            .child(
                                Label::new(self.status)
                                    .role(TextRole::Tag)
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
            .child(icon_button(
                "power-profile",
                self.profile_icon,
                "Power profile",
                md,
                self.on_profile,
            ))
            .child(Divider::vertical().length(px(16.)))
            .child(icon_button("config", IconName::Sliders, "Settings", md, self.on_config).round())
            .child(
                icon_button("power", IconName::Power, "Power", md, self.on_power)
                    .round()
                    .active(self.power_open),
            )
    }
}

/// One `shell/slider` row of `control-center/levels`, with its step buttons.
#[derive(IntoElement)]
pub struct Level {
    pub id: SharedString,
    pub icon: IconName,
    pub value: u8,
    pub muted: bool,
    pub tooltip: SharedString,
    pub on_icon: Option<Handler>,
    pub on_change: Option<F32Handler>,
    pub on_decrease: Option<Handler>,
    pub on_increase: Option<Handler>,
}

impl RenderOnce for Level {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let id = |part: &str| SharedString::from(format!("{}-{part}", self.id));
        let sm = ButtonSize::Compact;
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
                        .when(self.muted, |button| button.icon_color(Color::Error)),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Slider::new(id("slider"), f32::from(self.value))
                                .step(1.)
                                .show_value(true)
                                .unit("%")
                                .muted(self.muted)
                                .when_some(self.on_change, |slider, handler| {
                                    slider.on_change(move |value, window, cx| {
                                        handler(value, window, cx)
                                    })
                                }),
                        ),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(Spacing::XXSmall.pixels())
                    .child(
                        IconButton::new(id("decrease"), IconName::Dash)
                            .size(sm)
                            .when_some(on_click(self.on_decrease), Clickable::on_click),
                    )
                    .child(
                        IconButton::new(id("increase"), IconName::Plus)
                            .size(sm)
                            .when_some(on_click(self.on_increase), Clickable::on_click),
                    ),
            )
    }
}

/// `control-center/levels`: brightness only with a backlight.
pub fn levels_card(levels: impl IntoIterator<Item = Level>, cx: &App) -> Div {
    card(cx).children(levels)
}

/// One quick toggle; `expanded: None` has no chevron zone.
pub struct Tile {
    pub status: SharedString,
    pub on: bool,
    pub expanded: Option<bool>,
    pub on_click: Option<Handler>,
    pub on_expand: Option<Handler>,
}

/// `control-center/toggles`; VPN only with a profile.
pub struct Toggles {
    pub wifi: Tile,
    pub bluetooth: Tile,
    pub mic: Tile,
    pub vpn: Option<Tile>,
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
        ]
        .into_iter()
        .flatten(),
    )
}

/// A lone tile keeps half the row.
fn tile_grid(tiles: impl IntoIterator<Item = ToggleTile>) -> Div {
    let mut grid = v_flex().w_full().gap(Spacing::Medium.pixels());
    let mut tiles = tiles.into_iter();
    while let Some(first) = tiles.next() {
        let second = tiles.next();
        grid = grid.child(
            h_flex()
                .w_full()
                .gap(Spacing::Medium.pixels())
                .child(first)
                .map(|row| match second {
                    Some(tile) => row.child(tile),
                    None => row.child(div().flex_1()),
                }),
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
) -> AnyElement {
    if spinning {
        return h_flex()
            .flex_none()
            .size(px(28.))
            .justify_center()
            .child(
                Spinner::new()
                    .icon(IconName::Refresh)
                    .size(IconSize::design(16.))
                    .color(Color::Muted),
            )
            .into_any_element();
    }
    icon_button(id, IconName::Refresh, "Scan", ButtonSize::Default, handler)
        .active(active)
        .into_any_element()
}

struct RowParts {
    id: SharedString,
    icon: IconName,
    label: SharedString,
    sublabel: Option<SharedString>,
    selected: bool,
    hovered: bool,
    on_click: Option<Handler>,
    trailing: Vec<AnyElement>,
    /// The trailing items while hovered, when the row has hover-only actions.
    hover: Option<Vec<AnyElement>>,
}

/// `shell/list-row` for the sections; `hovered` pins the hover (stories).
fn row(parts: RowParts, cx: &App) -> AnyElement {
    let items = |items: Vec<AnyElement>| h_flex().gap(Spacing::Small.pixels()).children(items);
    let end = match parts.hover {
        Some(hover) if parts.hovered => Some(items(hover).into_any_element()),
        Some(hover) => {
            Some(swap_on_row_hover(items(parts.trailing), items(hover)).into_any_element())
        }
        None => (!parts.trailing.is_empty()).then(|| items(parts.trailing).into_any_element()),
    };
    let pinned = parts.hovered && !parts.selected;
    let hover_fill = cx.theme().colors().element_hover;

    let item =
        ListItem::new(ElementId::Name(parts.id))
            .start_slot(Icon::new(parts.icon).size(IconSize::design(16.)).color(
                if parts.selected {
                    Color::Accent
                } else {
                    Color::Default
                },
            ))
            .label(parts.label)
            .when_some(parts.sublabel, ListItem::sublabel)
            .toggle_state(parts.selected)
            .when_some(parts.on_click, |item, handler| {
                item.on_click(move |_, window, cx| handler(window, cx))
            })
            .when_some(end, ListItem::end_slot);

    div()
        .w_full()
        .rounded(Radius::Large.pixels())
        .when(pinned, |row| row.bg(hover_fill))
        .child(item)
        .into_any_element()
}

fn spinner() -> AnyElement {
    Spinner::new()
        .size(IconSize::design(14.))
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let sublabel = match self.state {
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
                        .size(IconSize::design(14.))
                        .color(Color::Muted)
                        .into_any_element(),
                ),
                NetworkState::Open => None,
                NetworkState::Connecting => Some(spinner()),
                NetworkState::Failed => {
                    Some(Indicator::dot().color(Color::Error).into_any_element())
                }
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
        let parts = RowParts {
            id: self.id.clone(),
            icon: self.signal,
            label: self.ssid.clone(),
            sublabel,
            selected: self.state == NetworkState::Connected,
            hovered: self.hovered,
            on_click: self.on_click.clone(),
            trailing: trailing(false),
            hover: self.on_forget.is_some().then(|| trailing(true)),
        };
        row(parts, cx)
    }
}

#[derive(IntoElement)]
pub struct DeviceRow {
    pub id: SharedString,
    pub name: SharedString,
    pub icon: IconName,
    pub connected: bool,
    pub paired: bool,
    /// The battery icon and level of a connected device.
    pub battery: Option<(IconName, u8)>,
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let removable = self.busy.is_none() && self.paired && self.on_remove.is_some();
        let trailing = |hovered: bool| -> Vec<AnyElement> {
            let mut items = Vec::new();
            if self.busy.is_some() {
                items.push(spinner());
                return items;
            }
            if self.connected
                && let Some((icon, level)) = self.battery
            {
                let color = match level {
                    0..=20 => Color::Error,
                    21..=40 => Color::Warning,
                    _ => Color::Muted,
                };
                items.push(
                    h_flex()
                        .gap(Spacing::Small.pixels())
                        .child(Icon::new(icon).size(IconSize::design(14.)).color(color))
                        .child(
                            Label::new(format!("{level}%"))
                                .role(TextRole::DataSm)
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
        let parts = RowParts {
            id: self.id.clone(),
            icon: self.icon,
            label: self.name.clone(),
            sublabel: self.busy.clone(),
            selected: self.connected,
            hovered: self.hovered,
            on_click: self.on_click.clone(),
            trailing: trailing(false),
            hover: removable.then(|| trailing(true)),
        };
        row(parts, cx)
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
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
        row(
            RowParts {
                id: self.id,
                icon: IconName::Shield,
                label: self.name,
                sublabel: self.busy,
                selected: self.active,
                hovered: false,
                on_click: self.on_click,
                trailing: trailing.into_iter().collect(),
                hover: None,
            },
            cx,
        )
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

/// `control-center/password`, in place of the network list.
#[derive(IntoElement)]
pub struct PasswordPrompt {
    pub ssid: SharedString,
    pub detail: SharedString,
    /// The masked input line.
    pub field: AnyElement,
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
                    .pl(px(10.))
                    .gap(px(10.))
                    .child(
                        Icon::new(IconName::Lock)
                            .size(IconSize::design(16.))
                            .color(Color::Accent),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(Label::new(self.ssid).role(TextRole::Title).truncate())
                            .child(
                                Label::new(self.detail)
                                    .role(TextRole::Tag)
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
                    .focused(self.error.is_none())
                    .error(self.error.is_some()),
            )
            .when_some(self.error, |prompt, error| {
                prompt.child(Banner::new(Severity::Error, error))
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

/// The password view takes the place of the network list.
pub fn password_card(prompt: PasswordPrompt, cx: &App) -> Div {
    card(cx).child(prompt)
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
    let group = |name: &'static str, devices: Vec<DeviceRow>| {
        (!devices.is_empty()).then(|| {
            [
                SectionLabel::new(name)
                    .count(devices.len().to_string())
                    .into_any_element(),
                v_flex().children(devices).into_any_element(),
            ]
        })
    };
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
        .children(group("Paired", paired).into_iter().flatten())
        .children(group("Nearby", nearby).into_iter().flatten())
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

/// No handler shows that action disabled.
pub struct PowerActions {
    pub sleep: Option<Handler>,
    pub reboot: Option<Handler>,
    pub poweroff: Option<Handler>,
}

pub fn power_card(actions: PowerActions, cx: &App) -> Div {
    card(cx).child(PanelHeader::new("Power")).child(
        v_flex()
            .child(power_row(
                "power-sleep",
                IconName::Moon,
                "Sleep",
                actions.sleep,
            ))
            .child(power_row(
                "power-reboot",
                IconName::Refresh,
                "Reboot",
                actions.reboot,
            ))
            .child(power_row(
                "power-poweroff",
                IconName::Power,
                "Power off",
                actions.poweroff,
            )),
    )
}
