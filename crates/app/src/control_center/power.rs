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

    if let Err(err) = services::process::spawn("sh", &["-c", &command]) {
        tracing::warn!("Failed to run power action '{}': {}", command, err);
    }
}
