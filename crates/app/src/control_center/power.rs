//! Power section: Sleep, Reboot, Power off.

use std::rc::Rc;

use gpui::{App, Div, prelude::*};
use ui::patterns::control_center::{card, power_row};
use ui::{IconName, PanelHeader, v_flex};

use crate::config::ActiveConfig;

pub fn section(cx: &App) -> Div {
    let actions = &cx.config().control_center.power_actions;
    let row = |id, icon, label, command: &str| {
        let command = command.trim().to_string();
        let handler = (!command.is_empty()).then(|| -> ui::patterns::Handler {
            Rc::new(move |_, _| run_power_command(command.clone()))
        });
        power_row(id, icon, label, handler)
    };
    card(cx).child(PanelHeader::new("Power")).child(
        v_flex()
            .child(row("power-sleep", IconName::Moon, "Sleep", &actions.sleep))
            .child(row(
                "power-reboot",
                IconName::Refresh,
                "Reboot",
                &actions.reboot,
            ))
            .child(row(
                "power-poweroff",
                IconName::Power,
                "Power off",
                &actions.poweroff,
            )),
    )
}

fn run_power_command(command: String) {
    if command.trim().is_empty() {
        return;
    }

    std::thread::spawn(move || {
        if let Err(err) = std::process::Command::new("sh")
            .args(["-c", &command])
            .spawn()
        {
            tracing::warn!("Failed to run power action '{}': {}", command, err);
        }
    });
}

/// Format time remaining for battery
pub(crate) fn format_time_remaining(battery: &services::BatteryData) -> Option<String> {
    let duration = if battery.is_charging() {
        battery.time_to_full.as_ref()
    } else {
        battery.time_to_empty.as_ref()
    };

    let seconds = duration?.as_secs();
    if seconds == 0 {
        return None;
    }

    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;

    Some(if hours > 0 {
        format!("{}h {}m", hours, minutes)
    } else {
        format!("{}m", minutes)
    })
}
