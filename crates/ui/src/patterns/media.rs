//! The media panel: one card per player. The app fills it from MPRIS, the
//! stories from fixtures.

use gpui::{
    App, ImageSource, IntoElement, ObjectFit, ParentElement, RenderOnce, ScrollHandle,
    SharedString, Window, div, img, prelude::*,
};

use super::launcher::Handler;
use super::surface::{PanelFrame, card, on_click};
use crate::{
    ActiveTheme, ButtonCommon, ButtonSize, Clickable, Color, EmptyState, Icon, IconButton,
    IconName, IconSize, Label, LabelCommon, PanelHeader, ProgressBar, Radius, Spacing, TextRole,
    Toggleable, dimension, format_track_time, h_flex, v_flex,
};

/// `size.media_width` in px.
pub fn panel_width() -> f32 {
    dimension(|s| s.media_width).as_f32()
}

/// `size.media_max_height` in px.
pub fn panel_max_height() -> f32 {
    dimension(|s| s.media_max_height).as_f32()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlayerStatus {
    Playing,
    Paused,
    Stopped,
}

impl PlayerStatus {
    /// The active play-pause button already says "Playing".
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Playing => None,
            Self::Paused => Some("Paused"),
            Self::Stopped => Some("Stopped"),
        }
    }
}

/// `volume` is 0 to 100.
fn volume_label(volume: f64) -> String {
    format!("{:.0}%", volume.clamp(0., 100.))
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
    pub status: PlayerStatus,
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
        Label::new(format_track_time(us))
            .role(TextRole::DataSm)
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
    let well = h_flex()
        .flex_none()
        .size(dimension(|s| s.media_cover))
        .justify_center()
        .rounded(Radius::Large.pixels())
        .overflow_hidden()
        .bg(cx.theme().colors().elevated_surface_background);
    match source {
        Some(source) => well.child(img(source).size_full().object_fit(ObjectFit::Cover)),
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
        let source = match self.status.label() {
            Some(status) => format!("{} · {status}", self.source),
            None => self.source.to_string(),
        };
        let playing = self.status == PlayerStatus::Playing;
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
                    .child(Label::new(self.title).role(TextRole::Title).truncate())
                    .children(self.artist.map(|artist| {
                        Label::new(artist)
                            .role(TextRole::Body)
                            .color(Color::Muted)
                            .truncate()
                    }))
                    .child(
                        Label::new(source)
                            .role(TextRole::Tag)
                            .color(Color::Muted)
                            .truncate(),
                    ),
            );

        let controls = self.controls.map(|controls| {
            let transport = |part: &str, icon: IconName, handler: Handler| {
                IconButton::new(id(part), icon)
                    .size(ButtonSize::Default)
                    .round()
                    .when_some(on_click(Some(handler)), Clickable::on_click)
            };
            let step = |part: &str, icon: IconName, handler: Handler| {
                IconButton::new(id(part), icon)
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
                            IconName::SkipBack,
                            controls.on_previous,
                        ))
                        .child(
                            transport(
                                "play-pause",
                                if playing {
                                    IconName::Pause
                                } else {
                                    IconName::Play
                                },
                                controls.on_play_pause,
                            )
                            .toggle_state(playing),
                        )
                        .child(transport("next", IconName::SkipForward, controls.on_next)),
                )
                .children(volume.map(|volume| {
                    h_flex()
                        .gap(Spacing::Medium.pixels())
                        .child(step("volume-down", IconName::Dash, controls.on_volume_down))
                        .child(Label::new(volume_label(volume)).role(TextRole::DataSm))
                        .child(step("volume-up", IconName::Plus, controls.on_volume_up))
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
    pub opacity: Option<f32>,
    pub players: Vec<MediaPlayer>,
}

impl RenderOnce for MediaPanel {
    fn render(mut self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.players.sort_by_key(|player| player.status);
        let empty = self.players.is_empty();
        PanelFrame::new(&self.scroll)
            .opacity(self.opacity)
            .child(PanelHeader::new("Media Players"))
            .children(empty.then(|| EmptyState::new("No media players")))
            .children(self.players)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_sorts_before_paused_before_stopped() {
        assert!(PlayerStatus::Playing < PlayerStatus::Paused);
        assert!(PlayerStatus::Paused < PlayerStatus::Stopped);
    }

    #[test]
    fn volume_label_rounds_and_clamps() {
        assert_eq!(volume_label(64.4), "64%");
        assert_eq!(volume_label(120.), "100%");
        assert_eq!(volume_label(-3.), "0%");
    }
}
