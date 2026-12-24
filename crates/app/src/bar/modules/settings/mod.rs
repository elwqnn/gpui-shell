//! The status island: the recording chip, privacy chips, network, volume,
//! Bluetooth, keep awake and the battery. Clicking opens the Control Center panel, the
//! wheel changes the volume.

use gpui::{
    AnyElement, Context, Pixels, Point, ScrollEvent, SharedString, Window, div, prelude::*,
};
use services::{
    AudioCommand, AudioData, BatteryLevel, BluetoothData, NetworkData, PrivacyData, SessionData,
    UPowerData,
};
use ui::patterns::Chrome;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, IconName, format};

mod config;
pub use config::SettingsConfig;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::ActiveConfig;
use crate::control_center::ControlCenter;
use crate::launcher::modules::capture::record::{self, Recorder};
use crate::state::{AppState, Watched};
use crate::status::connection::{self, Bluetooth};
use crate::status::{Status, battery_line, icons};
use crate::windows::{PanelAnchor, PanelId, ShellWindows, tooltip_zone};

/// The volume of one wheel notch, as the `-` and `+` of the panel.
const VOLUME_STEP: i32 = 5;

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
    session: Watched<SessionData>,
    upower: Watched<UPowerData>,
    /// The time of the recording that runs.
    recording: Option<SharedString>,
    /// The island content, so the panel opens centred on it.
    bounds: ui::BoundsSlot,
    scroll: style::ScrollNotches,
}

impl Settings {
    /// Create a new settings widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Recorder>(|this, cx| {
            let recording = record::time(cx);
            if this.recording != recording {
                this.recording = recording;
                cx.notify();
            }
        })
        .detach();
        Settings {
            audio: Watched::new(cx, AppState::audio, |this| &mut this.audio),
            bluetooth: Watched::new(cx, AppState::bluetooth, |this| &mut this.bluetooth),
            network: Watched::new(cx, AppState::network, |this| &mut this.network),
            privacy: Watched::new(cx, AppState::privacy, |this| &mut this.privacy),
            session: Watched::new(cx, AppState::session, |this| &mut this.session),
            upower: Watched::new(cx, AppState::upower, |this| &mut this.upower),
            recording: record::time(cx),
            bounds: Default::default(),
            scroll: Default::default(),
        }
    }

    /// Toggle the control center panel.
    fn toggle_panel(&self, at: Point<Pixels>, window: &Window, cx: &mut gpui::App) {
        let at = self
            .bounds
            .get()
            .map_or(PanelAnchor::Click(at), PanelAnchor::centre);
        ShellWindows::toggle_panel(
            cx,
            window,
            PanelId::ControlCenter,
            at,
            ui::patterns::control_center::panel_size,
            ControlCenter::new,
        );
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
        matches!(bluetooth, Bluetooth::Connected(_) | Bluetooth::Many(_)).then(|| bluetooth.icon())
    }

    fn tooltip(&self) -> (SharedString, Option<SharedString>) {
        let volume = if self.audio.sink_muted {
            "Muted".into()
        } else {
            format!("Volume {}", format::percent(self.audio.sink_volume.round()))
        };
        let awake = self.session.keep_awake.on.then(|| "Keep awake".into());
        let detail: Vec<String> = [battery_line(&self.upower), Some(volume), awake]
            .into_iter()
            .flatten()
            .collect();
        (
            connection::network_label(&self.network),
            Some(detail.join(" · ").into()),
        )
    }

    fn scroll_volume(&mut self, event: &ScrollEvent, cx: &gpui::App) {
        let step = self.scroll.add(&event.delta) * VOLUME_STEP;
        if step != 0 {
            AppState::audio(cx)
                .dispatch(AudioCommand::AdjustSinkVolume(step.clamp(-100, 100) as i8));
        }
    }
}

/// Toggle the control center from outside the bar (`gpuishell --toggle`).
pub fn toggle_panel(cx: &mut gpui::App) {
    ShellWindows::toggle_panel_from_bar(
        cx,
        PanelId::ControlCenter,
        ui::patterns::control_center::panel_size,
        ControlCenter::new,
    );
}

impl BarWidget for Settings {
    fn render(&mut self, ctx: &BarCtx, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        ShellWindows::anchor_panel(
            cx,
            window,
            PanelId::ControlCenter,
            &self.bounds,
            PanelAnchor::centre,
        );
        let volume_icon = icons::volume_icon(self.audio.sink_volume.round(), self.audio.sink_muted);
        let battery = style::battery(ctx, &self.upower, true, true);
        let icons: Vec<IconName> = [
            Some(connection::network_icon(&self.network)),
            Some(volume_icon),
            self.bluetooth_icon(),
            self.session.keep_awake.on.then_some(IconName::Eye),
        ]
        .into_iter()
        .flatten()
        .collect();

        let island = style::button(
            "settings-widget",
            cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                this.toggle_panel(event.position(), window, cx);
            }),
        )
        .aria_label("Control center")
        .child(parts::status(ctx, &self.privacy_icons(), &icons, battery))
        .child(ui::bounds_of(&self.bounds));

        let recording = self.recording.clone().map(|time| {
            style::button("stop-recording", |_, _, cx| {
                record::stop(cx);
            })
            .aria_label("Stop recording")
            .child(parts::recording(ctx, time))
        });

        let tooltip = tooltip_zone(
            "settings-widget",
            cx.config().bar.position,
            self.tooltip(),
            window,
            cx,
        );
        div()
            .id("settings-scroll")
            .relative()
            .on_scroll(cx.listener(|this, event, _, cx| this.scroll_volume(event, cx)))
            .child(parts::icon_row(ctx).children(recording).child(island))
            .child(tooltip)
            .into_any_element()
    }

    fn chrome(&self) -> Chrome {
        let battery_chip = self
            .upower
            .battery
            .as_ref()
            .is_some_and(|battery| battery.level() != BatteryLevel::Normal);
        let start_chip = self.recording.is_some() || !self.privacy_icons().is_empty();
        Chrome::STATUS.with_chips(start_chip, battery_chip)
    }
}
