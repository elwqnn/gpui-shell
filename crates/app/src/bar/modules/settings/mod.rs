//! The status island: privacy chips, network, volume, Bluetooth and the
//! battery. Clicking opens the Control Center panel.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, Bounds, Context, Pixels, Point, Window, canvas, prelude::*};
use services::{AudioData, BatteryLevel, BluetoothData, NetworkData, PrivacyData, UPowerData};
use ui::dimension;
use ui::patterns::Chrome;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, ButtonLike, ButtonStyle, Clickable, IconName};

mod config;
pub use config::SettingsConfig;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::Config;
use crate::control_center::ControlCenter;
use crate::state::{AppState, Watched};
use crate::status::connection::{self, Bluetooth};
use crate::status::{Status, icons};
use crate::windows::{PanelConfig, PanelSize, ShellWindows, panel_placement_from_event};

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "Settings",
            aliases: &["Info", "ControlCenter"],
            label: "Settings",
            description: "Opens the control center.",
            icon: IconName::Settings,
        },
        |cx| boxed(cx, Settings::new),
    )
}

/// Settings widget for the bar that shows system status icons.
pub struct Settings {
    audio: Watched<AudioData>,
    bluetooth: Watched<BluetoothData>,
    network: Watched<NetworkData>,
    privacy: Watched<PrivacyData>,
    upower: Watched<UPowerData>,
    /// The island content, so the panel opens centred on it.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Settings {
    /// Create a new settings widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Settings {
            audio: Watched::new(cx, AppState::audio, |this| &mut this.audio),
            bluetooth: Watched::new(cx, AppState::bluetooth, |this| &mut this.bluetooth),
            network: Watched::new(cx, AppState::network, |this| &mut this.network),
            privacy: Watched::new(cx, AppState::privacy, |this| &mut this.privacy),
            upower: Watched::new(cx, AppState::upower, |this| &mut this.upower),
            bounds: Rc::default(),
        }
    }

    /// Toggle the control center panel.
    fn toggle_panel(&self, at: Point<Pixels>, window: &Window, cx: &mut gpui::App) {
        let at = self.bounds.get().map_or(at, |bounds| bounds.center());
        let config = Config::global(cx);
        let size = PanelSize::fit_height(|| {
            gpui::size(
                dimension(|s| s.control_center_width),
                dimension(|s| s.control_center_max_height),
            )
        });
        let (anchor, margin) =
            panel_placement_from_event(config.bar.position, at, window, cx, size.initial());
        let config = PanelConfig {
            size,
            anchor,
            margin,
            namespace: "control-center".to_string(),
        };

        ShellWindows::toggle_panel(cx, window, "control-center", config, move |cx| {
            ControlCenter::new(cx)
        });
    }

    /// One chip per source in use: screen, camera, microphone.
    fn privacy_icons(&self) -> Vec<IconName> {
        [
            (self.privacy.screenshare_access(), IconName::ScreenShare),
            (self.privacy.webcam_access(), IconName::Camera),
            (self.privacy.microphone_access(), IconName::Mic),
        ]
        .into_iter()
        .filter(|(active, _)| *active)
        .map(|(_, icon)| icon)
        .collect()
    }

    /// Shown only while a device is connected.
    fn bluetooth_icon(&self) -> Option<IconName> {
        let bluetooth = Bluetooth::new(&self.bluetooth);
        matches!(bluetooth, Bluetooth::Connected(_)).then(|| bluetooth.icon())
    }

    fn render(&self, ctx: &BarCtx, cx: &mut Context<Self>) -> AnyElement {
        let volume_icon = icons::volume_icon(self.audio.sink_volume.round(), self.audio.sink_muted);
        let battery = style::battery(ctx, &self.upower, true, true);
        let icons: Vec<IconName> = [
            Some(connection::network_icon(&self.network)),
            Some(volume_icon),
            self.bluetooth_icon(),
        ]
        .into_iter()
        .flatten()
        .collect();

        ButtonLike::new("settings-widget")
            .style(ButtonStyle::Transparent)
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                this.toggle_panel(event.position(), window, cx);
            }))
            .child(parts::status(ctx, &self.privacy_icons(), &icons, battery))
            .child({
                let bounds = self.bounds.clone();
                canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .into_any_element()
    }
}

impl BarWidget for Settings {
    fn chrome(&self) -> Chrome {
        let battery_chip = self
            .upower
            .battery
            .as_ref()
            .is_some_and(|battery| battery.level() != BatteryLevel::Normal);
        Chrome::STATUS.with_chips(!self.privacy_icons().is_empty(), battery_chip)
    }

    fn render_vertical(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, cx)
    }

    fn render_horizontal(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, cx)
    }
}
