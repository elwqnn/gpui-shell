//! The status island: privacy chips, network, volume, Bluetooth and the
//! battery. Clicking opens the Control Center panel.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, Bounds, Context, Pixels, Point, Window, canvas, prelude::*};
use services::{
    ActiveConnectionInfo, AudioData, BluetoothData, BluetoothState, NetworkData, PrivacyData,
    UPowerData,
};
use ui::dimension;
use ui::patterns::IslandEnds;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, ButtonLike, ButtonStyle, Clickable, IconName};

mod config;
pub use config::SettingsConfig;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::Config;
use crate::control_center::ControlCenter;
use crate::state::{AppState, watch};
use crate::windows::{PanelConfig, PanelSize, ShellWindows, panel_placement_from_event};

use crate::icons;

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
    audio: AudioData,
    bluetooth: BluetoothData,
    network: NetworkData,
    privacy: PrivacyData,
    upower: UPowerData,
    /// The island content, so the panel opens centred on it.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Settings {
    /// Create a new settings widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let audio = AppState::audio(cx).get();
        let bluetooth = AppState::bluetooth(cx).get();
        let network = AppState::network(cx).get();
        let privacy = AppState::privacy(cx).get();
        let upower = AppState::upower(cx).get();

        watch(cx, AppState::audio(cx).subscribe(), |this, data, cx| {
            this.audio = data;
            cx.notify();
        });
        watch(cx, AppState::bluetooth(cx).subscribe(), |this, data, cx| {
            this.bluetooth = data;
            cx.notify();
        });
        watch(cx, AppState::network(cx).subscribe(), |this, data, cx| {
            this.network = data;
            cx.notify();
        });
        watch(cx, AppState::privacy(cx).subscribe(), |this, data, cx| {
            this.privacy = data;
            cx.notify();
        });
        watch(cx, AppState::upower(cx).subscribe(), |this, data, cx| {
            this.upower = data;
            cx.notify();
        });

        Settings {
            audio,
            bluetooth,
            network,
            privacy,
            upower,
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

    /// Get the network icon based on current state.
    fn network_icon(&self) -> IconName {
        if self
            .network
            .active_connections
            .iter()
            .any(|c| matches!(c, ActiveConnectionInfo::Wired { .. }))
        {
            return IconName::Ethernet;
        }

        if !self.network.wifi_enabled {
            return IconName::WifiOff;
        }

        if self
            .network
            .active_connections
            .iter()
            .any(|c| matches!(c, ActiveConnectionInfo::WiFi { .. }))
        {
            IconName::Wifi
        } else {
            IconName::WifiOff
        }
    }

    /// Get bluetooth icon if any device is connected.
    fn bluetooth_icon(&self) -> Option<IconName> {
        if self.bluetooth.state == BluetoothState::Active
            && self.bluetooth.devices.iter().any(|d| d.connected)
        {
            Some(IconName::Bluetooth)
        } else {
            None
        }
    }

    fn render(&self, ctx: &BarCtx, cx: &mut Context<Self>) -> AnyElement {
        let volume_icon = icons::volume_icon(self.audio.sink_volume, self.audio.sink_muted);
        let battery = style::battery(ctx, &self.upower, true, true);
        let icons: Vec<IconName> = [
            Some(self.network_icon()),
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
    fn is_interactive(&self) -> bool {
        true
    }

    fn ends(&self) -> IslandEnds {
        let battery_chip = self
            .upower
            .battery
            .as_ref()
            .is_some_and(|battery| battery.is_low());
        IslandEnds::STATUS.with_chips(!self.privacy_icons().is_empty(), battery_chip)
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
