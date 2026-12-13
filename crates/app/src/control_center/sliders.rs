//! Volume and brightness, in one card.

use std::rc::Rc;

use gpui::{App, Div};
use services::{AudioCommand, BrightnessCommand, Percent};
use ui::IconName;
use ui::patterns::control_center::{LevelSlider, levels_card};

use crate::icons;
use crate::state::AppState;

pub fn levels(cx: &App) -> Div {
    let audio = AppState::audio(cx).get();
    let sink = AppState::audio(cx).clone();
    let (mute, set, down, up) = (sink.clone(), sink.clone(), sink.clone(), sink);
    let volume = LevelSlider {
        id: "volume".into(),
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
        on_decrease: Some(Rc::new(move |_, _| {
            down.dispatch(AudioCommand::AdjustSinkVolume(-5))
        })),
        on_increase: Some(Rc::new(move |_, _| {
            up.dispatch(AudioCommand::AdjustSinkVolume(5))
        })),
    };

    let brightness = AppState::brightness(cx).get();
    let backlight = AppState::brightness(cx).clone();
    let (set, down, up) = (backlight.clone(), backlight.clone(), backlight);
    let screen = (brightness.max != 0).then(|| {
        let percent = brightness.percentage().round();
        LevelSlider {
            id: "brightness".into(),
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
            on_decrease: Some(Rc::new(move |_, _| {
                down.dispatch(BrightnessCommand::Decrease(5))
            })),
            on_increase: Some(Rc::new(move |_, _| {
                up.dispatch(BrightnessCommand::Increase(5))
            })),
        }
    });

    levels_card([Some(volume), screen].into_iter().flatten(), cx)
}
