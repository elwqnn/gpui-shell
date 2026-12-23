//! Audio section: the outputs and the inputs, with the default one marked.

use gpui::{App, Div};
use services::{AudioCommand, AudioData, AudioDevice};
use ui::patterns::control_center::{AudioRow, audio_card};
use ui::{Handler, IconName};

use crate::state::{AppState, Command};
use crate::status::identity::{self, Kind};

pub fn section(audio: &AudioData, cx: &App) -> Div {
    let service = AppState::audio(cx);
    audio_card(
        rows(
            &audio.sinks,
            audio.default_sink.as_deref(),
            IconName::Volume,
            |name| service.command(AudioCommand::SetDefaultSink(name)),
        ),
        rows(
            &audio.sources,
            audio.default_source.as_deref(),
            IconName::Mic,
            |name| service.command(AudioCommand::SetDefaultSource(name)),
        ),
        cx,
    )
}

/// The default device is active; a click on another one selects it.
fn rows(
    devices: &[AudioDevice],
    default: Option<&str>,
    fallback: IconName,
    select: impl Fn(String) -> Handler,
) -> Vec<AudioRow> {
    devices
        .iter()
        .map(|device| {
            let active = default == Some(device.name.as_str());
            AudioRow {
                id: format!("audio-{}", device.name).into(),
                name: device.description.clone().into(),
                icon: icon(device, fallback),
                active,
                on_click: (!active).then(|| select(device.name.clone())),
            }
        })
        .collect()
}

/// Only headphones count: a sound card is often an "Audio Controller", and
/// "microphone" holds "phone".
fn icon(device: &AudioDevice, fallback: IconName) -> IconName {
    let keys = [device.description.as_str(), device.name.as_str()];
    match identity::icon(&[Kind::Device], &keys, fallback) {
        IconName::Headphones => IconName::Headphones,
        _ => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    fn device(name: &str, description: &str) -> AudioDevice {
        AudioDevice {
            name: name.into(),
            description: description.into(),
        }
    }

    #[test]
    fn only_the_default_device_is_active() {
        let devices = [device("a", "Speakers"), device("b", "Headset")];
        let active = |default| -> Vec<(bool, bool)> {
            rows(&devices, default, IconName::Volume, |_| Rc::new(|_, _| {}))
                .iter()
                .map(|row| (row.active, row.on_click.is_some()))
                .collect()
        };
        assert_eq!(active(Some("b")), [(false, true), (true, false)]);
        assert_eq!(active(Some("b.monitor")), [(false, true), (false, true)]);
        assert_eq!(active(None), [(false, true), (false, true)]);
    }

    #[test]
    fn a_sound_card_and_a_microphone_keep_the_icon_of_their_group() {
        let card = device("alsa_output.pci", "HD Audio Controller Analog Stereo");
        assert_eq!(icon(&card, IconName::Volume), IconName::Volume);
        let mic = device("alsa_input.pci", "Internal Microphone");
        assert_eq!(icon(&mic, IconName::Mic), IconName::Mic);
        let headset = device("bluez_output.1", "Studio Headphones");
        assert_eq!(icon(&headset, IconName::Volume), IconName::Headphones);
    }
}
