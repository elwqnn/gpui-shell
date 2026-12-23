//! Control center panel: header, levels, quick toggles and one expanded
//! section. The look lives in `ui::patterns::control_center`; this module
//! feeds it from the services.

mod audio;
mod bluetooth;
pub mod config;
mod power;
mod quick_toggles;
mod sliders;
mod vpn;
mod wifi;

pub use config::{ControlCenterConfig, PowerActionsConfig};

use std::rc::Rc;

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, ScrollHandle, Task, Window, div, prelude::*,
};
use services::{
    AudioData, BluetoothData, BrightnessData, ChargeLimit, NetworkData, UPowerCommand, UPowerData,
};
use ui::Color;
use ui::patterns::PanelFrame;
use ui::patterns::control_center::Header;

use crate::launcher;
use crate::launcher::modules::config::ConfigModule;
use crate::launcher::page::Module;
use crate::state::{AppState, Command, Watched, watch_task};
use crate::status::icons;

use power::PowerSection;
#[allow(unused_imports)]
pub(crate) use power::{command as power_command, run_power_command};
pub use quick_toggles::ExpandedSection;
use quick_toggles::ToggleSection;
use wifi::WifiSection;

pub struct ControlCenter {
    // Service state behind the header, sliders, tiles and sections.
    audio: Watched<AudioData>,
    bluetooth: Watched<BluetoothData>,
    brightness: Watched<BrightnessData>,
    network: Watched<NetworkData>,
    upower: Watched<UPowerData>,
    expanded: ExpandedSection,
    focus_handle: FocusHandle,
    /// Present while the WiFi section is expanded.
    wifi: Option<Entity<WifiSection>>,
    /// Present while the Power section is expanded.
    power: Option<Entity<PowerSection>>,
    /// Signals only the expanded section reads; dropped when it collapses.
    section_watch: Option<Task<()>>,
    /// Take focus back on the next render, e.g. from a closed WiFi prompt.
    refocus: bool,
    scroll: ScrollHandle,
}

impl ControlCenter {
    pub fn new(cx: &mut Context<Self>) -> Self {
        ControlCenter {
            audio: Watched::new(cx, AppState::audio, |this| &mut this.audio),
            bluetooth: Watched::new(cx, AppState::bluetooth, |this| &mut this.bluetooth),
            brightness: Watched::new(cx, AppState::brightness, |this| &mut this.brightness),
            network: Watched::new(cx, AppState::network, |this| &mut this.network),
            upower: Watched::new(cx, AppState::upower, |this| &mut this.upower),
            expanded: ExpandedSection::None,
            focus_handle: cx.focus_handle(),
            wifi: None,
            power: None,
            section_watch: None,
            refocus: false,
            scroll: ScrollHandle::new(),
        }
    }

    fn toggle_section(&mut self, section: ExpandedSection, cx: &mut Context<Self>) {
        self.expanded = if self.expanded == section {
            ExpandedSection::None
        } else {
            section
        };

        // Dropping the section drops its prompt, and any focus it held.
        self.refocus |= self.wifi.is_some();
        self.wifi = (self.expanded == ExpandedSection::WiFi).then(|| {
            let parent_focus = self.focus_handle.clone();
            cx.new(|cx| WifiSection::new(parent_focus, cx))
        });

        self.power =
            (self.expanded == ExpandedSection::Power).then(|| cx.new(|_| PowerSection::default()));

        // Per-row progress comes from the queue, not the item list.
        self.section_watch = match self.expanded {
            ExpandedSection::Bluetooth => Some(watch_task(
                cx,
                AppState::bluetooth(cx).pending_signal(),
                |_, _, cx| cx.notify(),
            )),
            ExpandedSection::Vpn => Some(watch_task(
                cx,
                AppState::network(cx).pending_signal(),
                |_, _, cx| cx.notify(),
            )),
            _ => None,
        };
        cx.notify();
    }
}

impl Focusable for ControlCenter {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ControlCenter {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.refocus) {
            self.focus_handle.focus(window, cx);
        }

        let entity = cx.entity().downgrade();
        let toggle: ToggleSection = Rc::new(move |section, cx| {
            entity
                .update(cx, |this, cx| this.toggle_section(section, cx))
                .ok();
        });
        let expanded = self.expanded;
        let power = toggle.clone();

        let section = match expanded {
            ExpandedSection::None => None,
            ExpandedSection::Audio => Some(audio::section(&self.audio, cx).into_any_element()),
            ExpandedSection::WiFi => self.wifi.clone().map(|wifi| wifi.into_any_element()),
            ExpandedSection::Bluetooth => {
                Some(bluetooth::section(&self.bluetooth, cx).into_any_element())
            }
            ExpandedSection::Vpn => Some(vpn::section(&self.network, cx).into_any_element()),
            ExpandedSection::Power => self.power.clone().map(|power| power.into_any_element()),
        };

        div()
            .id("control-center")
            .track_focus(&self.focus_handle)
            .key_context("ControlCenter")
            .size_full()
            .child(
                PanelFrame::new(&self.scroll)
                    .child(header(
                        &self.upower,
                        expanded == ExpandedSection::Power,
                        Rc::new(move |_, cx| power(ExpandedSection::Power, cx)),
                        cx,
                    ))
                    .child(sliders::levels(
                        expanded,
                        toggle.clone(),
                        &self.audio,
                        &self.brightness,
                        cx,
                    ))
                    .child(quick_toggles::tiles(
                        expanded,
                        toggle,
                        &self.network,
                        &self.bluetooth,
                        &self.audio,
                        cx,
                    ))
                    .children(section),
            )
    }
}

fn header(upower: &UPowerData, power_open: bool, on_power: ui::Handler, cx: &App) -> Header {
    let battery = upower.battery.as_ref();
    let status = battery.map_or_else(
        || "No battery".to_string(),
        |b| {
            let remaining = if b.is_charging() {
                b.time_to_full
            } else {
                b.time_to_empty
            };
            // UPower reports 0 s when it has no estimate.
            let remaining = remaining.filter(|d| !d.is_zero()).map(ui::format::duration);
            let status = if let Some(time) = remaining {
                if b.is_charging() {
                    format!("{time} to full")
                } else {
                    format!("{time} remaining")
                }
            } else if b.is_charging() {
                "Charging".to_string()
            } else if b.is_full() {
                "Fully charged".to_string()
            } else if upower.on_battery == Some(false) {
                // Charging paused, e.g. held at the charge limit.
                "Plugged in".to_string()
            } else {
                "On battery".to_string()
            };
            match upower.charge_limit {
                Some(ChargeLimit {
                    enabled: true,
                    end_threshold: Some(end),
                }) => format!("{status} · limit {}", ui::format::percent(end)),
                _ => status,
            }
        },
    );
    let battery_color = match battery {
        Some(b) => Color::Level(crate::status::battery(b.level())),
        None => Color::Muted,
    };
    let charge_limit = upower.charge_limit.map(|limit| limit.enabled);
    let service = AppState::upower(cx).clone();

    Header {
        battery_icon: icons::battery_data_icon(battery),
        battery_color,
        level: battery.map_or_else(|| "AC".into(), |b| ui::format::percent(b.percentage).into()),
        status: status.into(),
        charge_limit,
        profile_icon: icons::power_profile_icon(upower.power_profile),
        power_open,
        on_charge_limit: charge_limit.map(|on| service.command(UPowerCommand::SetChargeLimit(!on))),
        on_profile: upower
            .power_profiles_available
            .then(|| service.command(UPowerCommand::CyclePowerProfile)),
        on_config: Some(Rc::new(|_, cx| open_config_editor(cx))),
        on_power: Some(on_power),
    }
}

/// Swap the panel for the launcher on the config editor's page.
fn open_config_editor(cx: &mut App) {
    launcher::open(ConfigModule::DESCRIPTOR.id, cx);
}
