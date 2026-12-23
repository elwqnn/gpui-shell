use gpui::{
    App, Hsla, ImageSource, IntoElement, ObjectFit, Pixels, RenderOnce, SharedString, StyledImage,
    Window, img, prelude::*, px, size,
};

use super::{CardButton, CardFace, dot, edge_radius, glyph, line, plate, plate_side};
use crate::thumbnail::scaled;
use crate::{ActiveTheme, IconName, Spacing, TextRole, h_flex, v_flex};

const TARGET: Pixels = px(100.);
const RING: Pixels = px(72.);
const COVER: Pixels = px(111.);
const DOT: Pixels = px(5.);
const DOTS: usize = 20;
const DOTS_COMPACT: usize = 12;
const ROW_GAP: Pixels = px(12.);
const ROW_GAP_EMPTY: Pixels = px(15.);
const PAUSE: Pixels = px(22.);
const CONTROL: Pixels = px(16.);
/// The icon in a control.
const ICON: Pixels = px(10.);
/// The room of a press beside its icon.
const PRESS_X: Pixels = px(8.);

pub struct NowPlayingTrack {
    pub cover: Option<ImageSource>,
    pub playing: bool,
    /// From 0 to 1.
    pub played: f32,
    /// `2:41 / 6:21`.
    pub time: SharedString,
}

/// The track of a player, and its controls.
#[derive(IntoElement)]
#[must_use = "NowPlayingCard does nothing unless rendered"]
pub struct NowPlayingCard {
    pub face: CardFace,
    pub title: SharedString,
    pub detail: SharedString,
    /// `None` when there is no player.
    pub track: Option<NowPlayingTrack>,
    /// Previous, toggle and next for a track, else one to start the player.
    pub buttons: Vec<CardButton>,
}

/// How many of `dots` a track has passed, for a `share` from 0 to 1.
fn passed(share: f32, dots: usize) -> usize {
    (share.clamp(0., 1.) * dots as f32).round() as usize
}

impl RenderOnce for NowPlayingCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, palette) = (*cx.theme().colors(), &cx.theme().palette);
        let track = self.track.as_ref();
        let (ground, title, to_come, gap, controls) = match track {
            Some(_) => (palette.base09, colors.text, palette.base02, ROW_GAP, PAUSE),
            None => (
                palette.base01,
                colors.text_muted,
                palette.base01,
                ROW_GAP_EMPTY,
                CONTROL,
            ),
        };
        let cover = track.and_then(|track| track.cover.clone());
        // The square of the cover stays when compact.
        let plate = plate(CardFace::default(), ground).map(|el| match (cover, track) {
            (Some(cover), _) => el.child(
                img(scaled(cover, size(COVER, COVER)))
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded_l(edge_radius()),
            ),
            (None, Some(_)) => el.child(glyph(IconName::GlyphTarget, TARGET, palette.base0f)),
            (None, None) => el.child(glyph(IconName::GlyphRing, RING, palette.base02)),
        });
        let dots = if self.face.compact {
            DOTS_COMPACT
        } else {
            DOTS
        };
        let passed = track.map_or(0, |track| passed(track.played, dots));
        let icons: &[(IconName, Pixels, Hsla)] = match track {
            Some(track) => &[
                (IconName::SkipBack, ICON, colors.text),
                match track.playing {
                    true => (IconName::GlyphPills, PAUSE, colors.accent),
                    false => (IconName::Play, PAUSE, colors.accent),
                },
                (IconName::SkipForward, ICON, colors.text),
            ],
            None => &[(IconName::Play, ICON, colors.text)],
        };
        let buttons = self.buttons.into_iter().zip(icons);
        let time = track.filter(|_| !self.face.compact);

        h_flex()
            .size_full()
            .child(plate.debug_selector(|| "now-playing-plate".into()))
            .child(
                plate_side(self.face)
                    .debug_selector(|| "now-playing-track".into())
                    .gap(gap)
                    .child(
                        v_flex()
                            .debug_selector(|| "now-playing-text".into())
                            // The narrowest card is short of room for its title.
                            .when(track.is_none() && self.face.compact, |el| {
                                el.mr(-Spacing::Medium.pixels())
                            })
                            .child(line(self.title, TextRole::Title, title))
                            .child(line(self.detail, TextRole::Tag, colors.text_muted)),
                    )
                    .child(h_flex().justify_between().children((0..dots).map(|ix| {
                        let color = if ix < passed { colors.accent } else { to_come };
                        dot(DOT, color)
                    })))
                    .child(
                        h_flex()
                            .debug_selector(|| "now-playing-controls".into())
                            .h(controls)
                            .justify_between()
                            .child(h_flex().ml(-PRESS_X).children(buttons.map(
                                |(button, &(icon, side, color))| {
                                    button
                                        .flex_none()
                                        .px(PRESS_X)
                                        .rounded(crate::Radius::Small.pixels())
                                        .child(
                                            h_flex()
                                                .min_w(CONTROL)
                                                .h(controls)
                                                .justify_center()
                                                .child(glyph(icon, side, color)),
                                        )
                                },
                            )))
                            .children(time.map(|track| {
                                line(track.time.clone(), TextRole::ValueXs, colors.text_muted)
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dot_fills_at_its_middle_and_the_share_has_limits() {
        for (share, dots) in [(0., 0), (0.42, 8), (0.99, 20), (1.5, 20), (-1., 0)] {
            assert_eq!(passed(share, DOTS), dots, "{share}");
        }
        assert_eq!(passed(f32::NAN, DOTS), 0);
    }
}
