use gpui::App;
use services::NotificationCommand;
use strum::IntoEnumIterator;

use crate::args::Args;
use crate::control_center::ControlCenter;
use crate::state::AppState;
use crate::windows::{PanelId, ShellWindows};
use crate::{launcher, notification, osd};

const LAUNCHER_PREFIX: &str = "ipc:launcher:";
const TOGGLE_PREFIX: &str = "ipc:toggle:";

/// What `gpuishell --toggle <name>` opens or closes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr, strum::EnumIter,
)]
#[strum(serialize_all = "kebab-case")]
pub enum Toggle {
    ControlCenter,
    NotificationCenter,
    OsdVolume,
    OsdBrightness,
}

impl Toggle {
    /// Every name, for the CLI's error.
    pub fn names() -> String {
        Self::iter()
            .map(<&str>::from)
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn run(self, cx: &mut App) {
        match self {
            Self::ControlCenter => ShellWindows::toggle_panel_at_end(
                cx,
                PanelId::ControlCenter,
                ui::patterns::control_center::panel_size,
                ControlCenter::new,
            ),
            Self::NotificationCenter => {
                AppState::notification(cx).dispatch(NotificationCommand::MarkAllRead);
                notification::widget::toggle_center(cx);
            }
            Self::OsdVolume => osd::show_volume(cx),
            Self::OsdBrightness => osd::show_brightness(cx),
        }
    }
}

#[derive(Debug, Clone)]
pub struct IpcMessage {
    pub id: u64,
    pub command: IpcCommand,
}

#[derive(Debug, Clone)]
pub enum IpcCommand {
    LauncherToggle { input: Option<String> },
    Toggle(Toggle),
}

pub fn command_for_secondary(args: &Args) -> IpcCommand {
    match args.toggle {
        Some(toggle) => IpcCommand::Toggle(toggle),
        None => IpcCommand::LauncherToggle {
            input: args.input.clone(),
        },
    }
}

pub fn encode_command(command: &IpcCommand) -> String {
    match command {
        IpcCommand::LauncherToggle { input } => {
            format!("{}{}", LAUNCHER_PREFIX, input.as_deref().unwrap_or(""))
        }
        IpcCommand::Toggle(toggle) => format!("{TOGGLE_PREFIX}{}", <&str>::from(toggle)),
    }
}

pub fn decode_command(payload: &str) -> IpcCommand {
    if let Some(toggle) = payload
        .strip_prefix(TOGGLE_PREFIX)
        .and_then(|name| name.parse().ok())
    {
        return IpcCommand::Toggle(toggle);
    }
    if let Some(rest) = payload.strip_prefix(LAUNCHER_PREFIX) {
        return IpcCommand::LauncherToggle {
            input: if rest.is_empty() {
                None
            } else {
                Some(rest.to_string())
            },
        };
    }

    IpcCommand::LauncherToggle {
        input: if payload.is_empty() {
            None
        } else {
            Some(payload.to_string())
        },
    }
}

pub(super) fn handle_message(message: IpcMessage, cx: &mut App) {
    match message.command {
        IpcCommand::LauncherToggle { input } => {
            tracing::info!(
                "Processing launcher request: id={}, input={:?}",
                message.id,
                input
            );
            launcher::toggle(input, cx);
        }
        IpcCommand::Toggle(toggle) => {
            tracing::info!("Processing toggle request: id={}, {toggle:?}", message.id);
            toggle.run(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_toggle_survives_the_socket() {
        for toggle in Toggle::iter() {
            let payload = encode_command(&IpcCommand::Toggle(toggle));
            assert!(matches!(decode_command(&payload), IpcCommand::Toggle(t) if t == toggle));
        }
        assert_eq!("osd-volume".parse(), Ok(Toggle::OsdVolume));
    }
}
