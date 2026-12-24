use gpui::App;
use services::NotificationCommand;
use strum::IntoEnumIterator;

use crate::args::Args;
use crate::launcher::modules::capture::{self, Job};
use crate::state::AppState;
use crate::{bar, launcher, notification, osd};

const LAUNCHER_PREFIX: &str = "ipc:launcher:";
const TOGGLE_PREFIX: &str = "ipc:toggle:";

/// What `gpuishell --toggle <name>` opens, closes, starts or cancels.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr, strum::EnumIter,
)]
#[strum(serialize_all = "kebab-case")]
pub enum Toggle {
    Calendar,
    ControlCenter,
    NotificationCenter,
    OsdVolume,
    OsdBrightness,
    Screenshot,
    ScanQr,
    ReadText,
    PickColor,
    RecordRegion,
    RecordScreen,
}

impl Toggle {
    /// Every name, for the CLI's error.
    pub fn names() -> String {
        Self::iter()
            .map(<&str>::from)
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(crate) fn run(self, cx: &mut App) {
        match self {
            Self::Calendar => bar::modules::clock::toggle_panel(cx),
            Self::ControlCenter => bar::modules::settings::toggle_panel(cx),
            Self::NotificationCenter => {
                AppState::notification(cx).dispatch(NotificationCommand::MarkAllRead);
                notification::widget::toggle_center(cx);
            }
            Self::OsdVolume => osd::show_volume(cx),
            Self::OsdBrightness => osd::show_brightness(cx),
            Self::Screenshot => capture::toggle(Job::Screenshot, cx),
            Self::ScanQr => capture::toggle(Job::ScanQr, cx),
            Self::ReadText => capture::toggle(Job::Text, cx),
            Self::PickColor => capture::toggle(Job::Colour, cx),
            Self::RecordRegion => capture::toggle(Job::RecordRegion { sound: true }, cx),
            Self::RecordScreen => capture::toggle(Job::RecordScreen { sound: true }, cx),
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
