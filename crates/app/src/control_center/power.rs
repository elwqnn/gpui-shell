//! Power section: Sleep, Reboot, Power off.

use std::rc::Rc;

use gpui::{App, Div};
use ui::patterns::Handler;
use ui::patterns::control_center::{PowerActions, power_card};

use crate::config::ActiveConfig;

pub fn section(cx: &App) -> Div {
    let actions = &cx.config().control_center.power_actions;
    let action = |command: &str| {
        let command = command.trim().to_string();
        (!command.is_empty())
            .then(|| -> Handler { Rc::new(move |_, _| run_power_command(command.clone())) })
    };
    power_card(
        PowerActions {
            sleep: action(&actions.sleep),
            reboot: action(&actions.reboot),
            poweroff: action(&actions.poweroff),
        },
        cx,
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
