//! The media panel: one card per player. The app fills it from MPRIS, the
//! stories from fixtures.

use gpui::{
    App, ImageSource, IntoElement, ObjectFit, ParentElement, RenderOnce, ScrollHandle,
    SharedString, Window, div, img, prelude::*,
};

use super::surface::{PanelFrame, artwork, card, on_click};
use crate::thumbnail::scaled;
use crate::traits::Handler;
use crate::{
    ActiveTheme, ButtonCommon, ButtonSize, Clickable, Color, EmptyState, Icon, IconButton,
    IconName, IconSize, Label, LabelCommon, PanelHeader, ProgressBar, Spacing, StyledExt, TextRole,
    Toggleable, dimension, format, h_flex, v_flex,
};

/// The media panel window: its width and the height its content fits under.
pub fn panel_size() -> gpui::Size<gpui::Pixels> {
    gpui::size(
        dimension(|s| s.media_width),
        dimension(|s| s.media_max_height),
    )
}

/// `volume` is 0 to 100.
fn volume_label(volume: f64) -> String {
    crate::format::percent(volume.clamp(0., 100.))
}

pub struct PlayerControls {
    pub on_previous: Handler,
    pub on_play_pause: Handler,
    pub on_next: Handler,
    pub on_volume_down: Handler,
    pub on_volume_up: Handler,
}

#[derive(IntoElement)]
pub struct MediaPlayer {
    pub id: SharedString,
    pub title: SharedString,
    pub artist: Option<SharedString>,
    pub source: SharedString,
    pub playing: bool,
    /// Shown after the source; `None` while playing, as the play-pause button says it.
    pub status: Option<SharedString>,
    pub cover: Option<ImageSource>,
    pub position_us: i64,
    pub duration_us: i64,
    pub volume: Option<f64>,
    /// `None` when the player cannot be controlled.
    pub controls: Option<PlayerControls>,
}

/// Unknown durations draw an empty track at 0:00.
fn track_progress(position_us: i64, duration_us: i64) -> impl IntoElement {
    let position = if duration_us > 0 {
        position_us.clamp(0, duration_us)
    } else {
        0
    };
    let time = |us| {
        Label::new(format::track_time(us))
            .size(TextRole::DataSm)
            .color(Color::Muted)
    };
    h_flex()
        .w_full()
        .gap(Spacing::Medium.pixels())
        .child(time(position))
        .child(
            div()
                .flex_1()
                .child(ProgressBar::new(position as f32, duration_us.max(1) as f32)),
        )
        .child(time(duration_us))
}

fn cover(source: Option<ImageSource>, cx: &App) -> impl IntoElement {
    let side = dimension(|s| s.artwork);
    let well = artwork(side)
        .h_flex()
        .justify_center()
        .bg(cx.theme().colors().elevated_surface_background);
    match source {
        Some(source) => {
            let source = scaled(source, gpui::size(side, side));
            well.child(img(source).size_full().object_fit(ObjectFit::Cover))
        }
        None => well.child(
            Icon::new(IconName::Music)
                .size(IconSize::Large)
                .color(Color::Muted),
        ),
    }
}

impl RenderOnce for MediaPlayer {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = |part: &str| SharedString::from(format!("media-{part}-{}", self.id));
        let source = match &self.status {
            Some(status) => format!("{} · {status}", self.source),
            None => self.source.to_string(),
        };
        let playing = self.playing;
        let volume = self.volume;

        let top = h_flex()
            .w_full()
            .gap(Spacing::Large.pixels())
            .child(cover(self.cover, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(Spacing::XXSmall.pixels())
                    .child(Label::new(self.title).size(TextRole::Title).truncate())
                    .children(self.artist.map(|artist| {
                        Label::new(artist)
                            .size(TextRole::Body)
                            .color(Color::Muted)
                            .truncate()
                    }))
                    .child(
                        Label::new(source)
                            .size(TextRole::Tag)
                            .color(Color::Muted)
                            .truncate(),
                    ),
            );

        let controls = self.controls.map(|controls| {
            let transport = |part: &str, name: &'static str, icon: IconName, handler: Handler| {
                IconButton::new(id(part), icon)
                    .aria_label(name)
                    .size(ButtonSize::Default)
                    .round()
                    .when_some(on_click(Some(handler)), Clickable::on_click)
            };
            let step = |part: &str, name: &'static str, icon: IconName, handler: Handler| {
                IconButton::new(id(part), icon)
                    .aria_label(name)
                    .size(ButtonSize::Compact)
                    .when_some(on_click(Some(handler)), Clickable::on_click)
            };
            h_flex()
                .w_full()
                .justify_between()
                .child(
                    h_flex()
                        .gap(Spacing::XSmall.pixels())
                        .child(transport(
                            "previous",
                            "Previous",
                            IconName::SkipBack,
                            controls.on_previous,
                        ))
                        .child(
                            transport(
                                "play-pause",
                                "Play",
                                if playing {
                                    IconName::Pause
                                } else {
                                    IconName::Play
                                },
                                controls.on_play_pause,
                            )
                            .toggle_state(playing),
                        )
                        .child(transport(
                            "next",
                            "Next",
                            IconName::SkipForward,
                            controls.on_next,
                        )),
                )
                .children(volume.map(|volume| {
                    h_flex()
                        .gap(Spacing::Medium.pixels())
                        .child(step(
                            "volume-down",
                            "Volume down",
                            IconName::Dash,
                            controls.on_volume_down,
                        ))
                        .child(Label::new(volume_label(volume)).size(TextRole::DataSm))
                        .child(step(
                            "volume-up",
                            "Volume up",
                            IconName::Plus,
                            controls.on_volume_up,
                        ))
                }))
        });

        card(cx)
            .child(top)
            .child(track_progress(self.position_us, self.duration_us))
            .children(controls)
    }
}

#[derive(IntoElement)]
pub struct MediaPanel {
    pub scroll: ScrollHandle,
    /// Drawn in order: the caller puts playing players first.
    pub players: Vec<MediaPlayer>,
}

impl RenderOnce for MediaPanel {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let empty = self.players.is_empty();
        PanelFrame::new(&self.scroll)
            .child(PanelHeader::new("Media Players"))
            .children(empty.then(|| EmptyState::new("No media players")))
            .children(self.players)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_label_rounds_and_clamps() {
        assert_eq!(volume_label(64.4), "64%");
        assert_eq!(volume_label(120.), "100%");
        assert_eq!(volume_label(-3.), "0%");
    }
}
