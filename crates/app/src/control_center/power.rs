//! Power section: Lock, Sleep, Log out, Reboot and Power off. It lives only
//! while it is expanded, so an action that waits for its confirmation goes
//! with it.

use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Render, Window, prelude::*};
use services::Latest;
use ui::Handler;
use ui::patterns::control_center::{PowerAction, power_card};

use super::PowerActionsConfig;
use crate::config::ActiveConfig;

/// How long an action waits for its second press.
const CONFIRM_FOR: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct PowerSection {
    confirm: Option<PowerAction>,
    confirm_timer: Latest,
}

impl PowerSection {
    /// Whether this press runs `action`, or only asks for a second one.
    fn press(&mut self, action: PowerAction, cx: &mut Context<Self>) -> bool {
        let runs = !action.confirms() || self.confirm == Some(action);
        self.confirm = (!runs).then_some(action);
        cx.notify();

        let timer = cx.background_executor().timer(CONFIRM_FOR);
        let this = cx.weak_entity();
        crate::task::spawn_latest(cx, &self.confirm_timer, timer, move |(), cx| {
            this.update(cx, |this, cx| {
                this.confirm = None;
                cx.notify();
            })
            .ok();
        });
        runs
    }
}

impl Render for PowerSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let commands = &cx.config().control_center.power_actions;
        let this = cx.weak_entity();
        let handler = |action: PowerAction| {
            let command = command(commands, action).trim().to_string();
            let this = this.clone();
            (!command.is_empty()).then(|| -> Handler {
                Rc::new(move |_, cx| {
                    let runs = this.update(cx, |this, cx| this.press(action, cx));
                    if runs.unwrap_or(false) {
                        run_power_command(&command);
                    }
                })
            })
        };
        power_card(self.confirm, handler, cx)
    }
}

pub(crate) fn command(commands: &PowerActionsConfig, action: PowerAction) -> &str {
    match action {
        PowerAction::Lock => &commands.lock,
        PowerAction::Sleep => &commands.sleep,
        PowerAction::LogOut => &commands.logout,
        PowerAction::Reboot => &commands.reboot,
        PowerAction::PowerOff => &commands.poweroff,
    }
}

pub(crate) fn run_power_command(command: &str) {
    if let Err(err) = services::process::spawn("sh", &["-c", command]) {
        tracing::warn!("Failed to run power action '{command}': {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn ending_the_session_takes_two_presses_within_three_seconds(cx: &mut TestAppContext) {
        let section = cx.new(|_| PowerSection::default());
        let press = |cx: &mut TestAppContext, action| {
            section.update(cx, |section, cx| {
                let runs = section.press(action, cx);
                (runs, section.confirm)
            })
        };
        use PowerAction::*;

        for action in [Lock, Sleep] {
            assert_eq!(press(cx, action), (true, None));
        }
        for action in [LogOut, Reboot, PowerOff] {
            assert_eq!(press(cx, action), (false, Some(action)));
            assert_eq!(press(cx, action), (true, None));
        }

        assert_eq!(press(cx, Reboot), (false, Some(Reboot)));
        assert_eq!(press(cx, PowerOff), (false, Some(PowerOff)));

        cx.executor().advance_clock(CONFIRM_FOR / 2);
        assert_eq!(press(cx, Reboot), (false, Some(Reboot)));
        cx.executor().advance_clock(CONFIRM_FOR / 2);
        cx.run_until_parked();
        assert_eq!(
            section.read_with(cx, |section, _| section.confirm),
            Some(Reboot)
        );
        cx.executor().advance_clock(CONFIRM_FOR / 2);
        cx.run_until_parked();
        assert_eq!(section.read_with(cx, |section, _| section.confirm), None);
        assert_eq!(press(cx, Reboot), (false, Some(Reboot)));
    }
}
