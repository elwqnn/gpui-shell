//! Control center panel: header, levels, quick toggles and one expanded
//! section. The look lives in `ui::patterns::control_center`; this module
//! feeds it from the services.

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
use services::{ChargeLimit, UPowerCommand, UPowerData};
use ui::Color;
use ui::patterns::control_center::{ControlCenterPanel, Header, PANEL_MAX_HEIGHT, PANEL_WIDTH};

use crate::config::{ActiveConfig, Config};
use crate::icons;
use crate::launcher;
use crate::state::{AppState, watch, watch_task};
use crate::windows::ShellWindows;

pub use quick_toggles::ExpandedSection;
use quick_toggles::ToggleSection;
use wifi::WifiSection;

pub const CONTROL_CENTER_PANEL_WIDTH: f32 = PANEL_WIDTH;
/// Cap for an expanded section; the window host also clamps to the output.
pub const CONTROL_CENTER_PANEL_MAX_HEIGHT: f32 = PANEL_MAX_HEIGHT;

pub struct ControlCenter {
    expanded: ExpandedSection,
    focus_handle: FocusHandle,
    /// Present while the WiFi section is expanded.
    wifi: Option<Entity<WifiSection>>,
    /// Signals only the expanded section reads; dropped when it collapses.
    section_watch: Option<Task<()>>,
    /// Take focus back on the next render, e.g. from a closed WiFi prompt.
    refocus: bool,
    scroll: ScrollHandle,
}

impl ControlCenter {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // Each of these feeds a row shown while every section is collapsed.
        watch(cx, AppState::audio(cx).subscribe(), |_, _, cx| cx.notify());
        watch(cx, AppState::bluetooth(cx).subscribe(), |_, _, cx| {
            cx.notify()
        });
        watch(cx, AppState::brightness(cx).subscribe(), |_, _, cx| {
            cx.notify()
        });
        watch(cx, AppState::network(cx).subscribe(), |_, _, cx| {
            cx.notify()
        });
        watch(cx, AppState::upower(cx).subscribe(), |_, _, cx| cx.notify());

        ControlCenter {
            expanded: ExpandedSection::None,
            focus_handle: cx.focus_handle(),
            wifi: None,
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
            ExpandedSection::WiFi => self.wifi.clone().map(|wifi| wifi.into_any_element()),
            ExpandedSection::Bluetooth => Some(bluetooth::section(cx).into_any_element()),
            ExpandedSection::Vpn => Some(vpn::section(cx).into_any_element()),
            ExpandedSection::Power => Some(power::section(cx).into_any_element()),
        };

        div()
            .id("control-center")
            .track_focus(&self.focus_handle)
            .key_context("ControlCenter")
            .size_full()
            .child(
                ControlCenterPanel::new(&self.scroll)
                    .opacity(Config::global(cx).panels.opacity)
                    .child(header(
                        &AppState::upower(cx).get(),
                        expanded == ExpandedSection::Power,
                        Rc::new(move |_, cx| power(ExpandedSection::Power, cx)),
                        cx,
                    ))
                    .child(sliders::levels(cx))
                    .child(quick_toggles::tiles(expanded, toggle, cx))
                    .children(section),
            )
    }
}

fn header(
    upower: &UPowerData,
    power_open: bool,
    on_power: ui::patterns::Handler,
    cx: &App,
) -> Header {
    let battery = upower.battery.as_ref();
    let status = battery.map_or_else(
        || "No battery".to_string(),
        |b| {
            let status = if let Some(time) = power::format_time_remaining(b) {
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
                }) => format!("{status} · limit {end}%"),
                _ => status,
            }
        },
    );
    let battery_color = match battery {
        Some(b) if b.is_critical() => Color::Error,
        Some(b) if b.is_charging() => Color::Success,
        Some(b) if b.percentage <= 20 => Color::Warning,
        Some(_) => Color::Default,
        None => Color::Muted,
    };
    let charge_limit = upower.charge_limit.map(|limit| limit.enabled);
    let service = AppState::upower(cx).clone();
    let profile = service.clone();

    Header {
        battery_icon: icons::battery_data_icon(battery),
        battery_color,
        level: battery.map_or_else(|| "AC".into(), |b| format!("{}%", b.percentage).into()),
        status: status.into(),
        charge_limit,
        profile_icon: icons::power_profile_icon(upower.power_profile),
        power_open,
        on_charge_limit: charge_limit.map(|on| -> ui::patterns::Handler {
            let service = service.clone();
            Rc::new(move |_, _| service.dispatch(UPowerCommand::SetChargeLimit(!on)))
        }),
        on_profile: Some(Rc::new(move |_, _| {
            profile.dispatch(UPowerCommand::CyclePowerProfile)
        })),
        on_config: Some(Rc::new(|_, cx| open_config_editor(cx))),
        on_power: Some(on_power),
    }
}

/// Swap the panel for the launcher on the config editor's page.
fn open_config_editor(cx: &mut App) {
    let prefix = cx.config().launcher.modules.config.prefix.clone();
    ShellWindows::close_panel(cx);
    launcher::toggle(Some(prefix), cx);
}
