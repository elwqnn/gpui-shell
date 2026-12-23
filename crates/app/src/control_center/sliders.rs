//! Volume and brightness, in one card. The volume opens the audio devices.

use std::rc::Rc;

use gpui::{App, Div};
use services::{AudioCommand, AudioData, BrightnessCommand, BrightnessData, Percent};
use ui::IconName;
use ui::patterns::control_center::{LevelSlider, levels_card};

use super::quick_toggles::{ExpandedSection, ToggleSection};
use crate::state::AppState;
use crate::status::icons;

pub fn levels(
    expanded: ExpandedSection,
    toggle: ToggleSection,
    audio: &AudioData,
    brightness: &BrightnessData,
    cx: &App,
) -> Div {
    let sink = AppState::audio(cx).clone();
    let (mute, set, step) = (sink.clone(), sink.clone(), sink);
    let volume = LevelSlider {
        id: "volume".into(),
        name: "Volume".into(),
        icon: icons::volume_icon(audio.sink_volume.round(), audio.sink_muted),
        value: audio.sink_volume.round(),
        muted: audio.sink_muted,
        tooltip: if audio.sink_muted { "Unmute" } else { "Mute" }.into(),
        on_icon: Some(Rc::new(move |_, _| {
            mute.dispatch(AudioCommand::ToggleSinkMute)
        })),
        on_change: Some(Rc::new(move |value, _, _| {
            set.dispatch(AudioCommand::SetSinkVolume(Percent::new(
                value.floor().into(),
            )))
        })),
        on_step: Some(Rc::new(move |delta, _, _| {
            step.dispatch(AudioCommand::AdjustSinkVolume(delta as i8))
        })),
        expanded: Some(expanded == ExpandedSection::Audio),
        on_expand: Some(Rc::new(move |_, cx| toggle(ExpandedSection::Audio, cx))),
    };

    let backlight = AppState::brightness(cx).clone();
    let (set, step) = (backlight.clone(), backlight);
    let screen = (brightness.max != 0).then(|| {
        let percent = brightness.percentage().round();
        LevelSlider {
            id: "brightness".into(),
            name: "Brightness".into(),
            icon: IconName::Sun,
            value: percent,
            muted: false,
            tooltip: "Brightness".into(),
            on_icon: None,
            on_change: Some(Rc::new(move |value, _, _| {
                set.dispatch(BrightnessCommand::SetPercent(Percent::new(
                    value.floor().into(),
                )))
            })),
            on_step: Some(Rc::new(move |delta, _, _| {
                let by = delta.abs() as u8;
                step.dispatch(if delta < 0. {
                    BrightnessCommand::Decrease(by)
                } else {
                    BrightnessCommand::Increase(by)
                })
            })),
            expanded: None,
            on_expand: None,
        }
    });

    levels_card([Some(volume), screen].into_iter().flatten(), cx)
}
