//! On-screen display: the pill that flashes up on a volume or brightness change.

use crate::theme::{border_width, dimension};
use gpui::{
    AnimationExt as _, AnyElement, App, Hsla, IntoElement, RenderOnce, Window, div, prelude::*, px,
};

use crate::{
    ActiveTheme, Color, Icon, IconName, IconSize, ProgressBar, ProgressTone, Radius, Spacing,
    StyledExt, TextRole, motion,
};

/// The glyph shown, the one it replaced, and how many swaps came before.
struct IconSwap {
    shown: (IconName, Color),
    previous: Option<(IconName, Color)>,
    swaps: usize,
}

/// Crossfades from the last glyph when the kind or the mute state changes.
fn crossfade(glyph: (IconName, Color), window: &mut Window, cx: &mut App) -> AnyElement {
    let state = window.use_keyed_state("osd-icon", cx, |_, _| IconSwap {
        shown: glyph,
        previous: None,
        swaps: 0,
    });
    let swap = state.update(cx, |swap, _| {
        if swap.shown != glyph {
            swap.previous = Some(swap.shown);
            swap.shown = glyph;
            swap.swaps += 1;
        }
        (swap.previous, swap.swaps)
    });
    let icon = |(name, color): (IconName, Color)| {
        div().child(Icon::new(name).size(IconSize::Large).color(color))
    };
    let fade = || motion::animation(motion::Transition::Fade, motion::fast(), motion::ease_out());
    match swap {
        (Some(previous), swaps) => div()
            .relative()
            .flex_none()
            .child(
                icon(glyph).with_animation(("osd-icon-in", swaps), fade(), |el, t| el.opacity(t)),
            )
            .child(icon(previous).absolute().top_0().left_0().with_animation(
                ("osd-icon-out", swaps),
                fade(),
                |el, t| el.opacity(1. - t),
            ))
            .into_any_element(),
        (None, _) => icon(glyph).flex_none().into_any_element(),
    }
}

/// A level readout: icon, track, percentage.
#[derive(IntoElement)]
#[must_use = "OsdIndicator does nothing unless rendered"]
pub struct OsdIndicator {
    icon: IconName,
    level: u8,
    muted: bool,
    vertical: bool,
    background: Option<Hsla>,
}

impl OsdIndicator {
    pub fn new(icon: IconName, level: u8) -> Self {
        Self {
            icon,
            level,
            muted: false,
            vertical: false,
            background: None,
        }
    }

    /// Surface fill in place of the theme's, e.g. at a configured opacity.
    pub fn background(mut self, background: Hsla) -> Self {
        self.background = Some(background);
        self
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }
}

/// The track tone and the icon colour for a level.
fn tones(level: u8, muted: bool) -> (ProgressTone, Color) {
    if muted {
        (ProgressTone::Error, Color::Error)
    } else if level > 100 {
        (ProgressTone::Warning, Color::Default)
    } else {
        (ProgressTone::Accent, Color::Default)
    }
}

impl RenderOnce for OsdIndicator {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (tone, icon_color) = tones(self.level, self.muted);
        let icon = crossfade((self.icon, icon_color), window, cx);
        let theme = cx.theme();
        let colors = theme.colors();
        let background = self.background.unwrap_or_else(|| theme.surface(None));
        let vertical = self.vertical;

        let value = div()
            .flex_none()
            .text_role(TextRole::DataMd)
            .text_color(colors.text)
            .child(format!("{}%", self.level));

        // Clamped so the tone above, not the bar's own overflow rule, decides the colour.
        let track = ProgressBar::new(f32::from(self.level.min(100)), 100.)
            .id("osd-level")
            .tone(tone)
            .thickness(dimension(|s| s.track_thickness));

        // Room for the widest value (`100%`), so the pill does not twitch.
        let value_width = dimension(|s| s.osd_value_width);
        let pill = div()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .gap(Spacing::Large.pixels())
            .bg(background)
            .border(border_width())
            .border_color(colors.border)
            .rounded(Radius::Full.pixels())
            .map(|el| {
                if vertical {
                    el.flex_col()
                        .py(Spacing::Large.pixels())
                        .child(value.w(value_width).text_center())
                        .child(div().flex_1().min_h(px(0.)).child(track.vertical()))
                        .child(icon)
                } else {
                    el.px(Spacing::Large.pixels())
                        .child(icon)
                        .child(div().flex_1().min_w(px(0.)).child(track))
                        .child(value.w(value_width).text_right())
                }
            });
        motion::enter(pill, "osd-enter")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muted_wins_over_the_overflow_tone() {
        assert_eq!(tones(64, false), (ProgressTone::Accent, Color::Default));
        assert_eq!(tones(125, false), (ProgressTone::Warning, Color::Default));
        assert_eq!(tones(64, true), (ProgressTone::Error, Color::Error));
        assert_eq!(tones(125, true), (ProgressTone::Error, Color::Error));
    }
}
