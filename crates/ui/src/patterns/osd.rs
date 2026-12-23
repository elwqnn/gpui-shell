//! On-screen display: the pill that flashes up on a volume or brightness change.

use super::surface::SurfaceChrome;
use crate::theme::dimension;
use gpui::{
    AnimationExt as _, AnyElement, App, Hsla, IntoElement, Pixels, RenderOnce, Size, Window, div,
    prelude::*, px,
};

use crate::{
    ActiveTheme, Color, Icon, IconName, IconSize, Level, ProgressBar, Radius, Spacing, StyledExt,
    Surface, TextRole, Theme, motion,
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

/// The gap between the OSD window's edge and its pill.
pub fn inset() -> Pixels {
    Spacing::Medium.pixels()
}

/// The OSD window: the pill and its [`inset`] all round.
pub fn window_size(vertical: bool) -> Size<Pixels> {
    let long = dimension(|s| s.osd_length).max(px(1.));
    let short = dimension(|s| s.osd_breadth).max(px(1.));
    if vertical {
        Size::new(short, long)
    } else {
        Size::new(long, short)
    }
}

/// A level readout: icon, track, percentage. Fills a [`window_size`] window.
#[derive(IntoElement)]
#[must_use = "OsdIndicator does nothing unless rendered"]
pub struct OsdIndicator {
    icon: IconName,
    level: u8,
    muted: bool,
    vertical: bool,
    leaving: bool,
}

impl OsdIndicator {
    pub fn new(icon: IconName, level: u8) -> Self {
        Self {
            icon,
            level,
            muted: false,
            vertical: false,
            leaving: false,
        }
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Fade out, or back in from wherever the fade is.
    pub fn leaving(mut self, leaving: bool) -> Self {
        self.leaving = leaving;
        self
    }
}

/// The track level and the icon colour for a reading.
fn tones(level: u8, muted: bool) -> (Level, Color) {
    if muted {
        // Not error red: it misses 3:1 on the fill in several schemes.
        (Level::Muted, Color::Muted)
    } else {
        let tone = if level > 100 {
            Level::Warning
        } else {
            Level::Accent
        };
        (tone, Color::Default)
    }
}

/// The OSD pill's fill, border and corner.
pub fn pill_chrome<S: Styled>(pill: S, cx: &App) -> S {
    let theme = cx.theme();
    let background = theme.surface_for(Surface::Osd);
    // Floored, not honoured: the OSD is transient status with nothing else to read it by.
    let background = Hsla {
        a: background.a.max(Theme::OSD_MIN_OPACITY),
        ..background
    };
    SurfaceChrome::shell(Surface::Osd, cx)
        .fill(background)
        .corner(Radius::Full.pixels())
        .paint(pill)
}

impl RenderOnce for OsdIndicator {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (tone, icon_color) = tones(self.level, self.muted);
        let icon = crossfade((self.icon, icon_color), window, cx);
        let colors = cx.theme().colors();
        let vertical = self.vertical;

        let value = div()
            .flex_none()
            .text_role(TextRole::DataMd)
            .text_color(colors.text)
            .child(crate::format::percent(self.level));

        // Clamped so the tone above, not the bar's own overflow rule, decides the colour.
        let track = ProgressBar::new(f32::from(self.level.min(100)), 100.)
            .id("osd-level")
            .level(tone)
            .thickness(dimension(|s| s.track_thickness));

        // Room for the widest value (`100%`), so the pill does not twitch.
        let value_width = dimension(|s| s.osd_value_width);
        let pill = div()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .gap(Spacing::Large.pixels())
            .map(|el| pill_chrome(el, cx))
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
        let pill = motion::enter(pill, "osd-enter", motion::Enter::Lift);
        let shown = motion::spring_to(motion::Transition::Fade, motion::snappy(), !self.leaving);
        div()
            .size_full()
            .p(inset())
            .child(pill)
            .with_spring("osd-leave", shown, |el, shown| {
                el.opacity(shown.0.clamp(0., 1.))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{CONTRAST_PAIRS, StateTokens, builtin_schemes, composite, contrast_ratio};
    use gpui::{black, white};

    /// The least alpha from which every higher one keeps every colour the
    /// OSD draws (label, icons, each gauge tone) at its minimum over white and black.
    fn least_legible_alpha(colors: &crate::ThemeColors, state: &StateTokens) -> Option<f32> {
        let mut pairs: Vec<_> = CONTRAST_PAIRS
            .iter()
            .map(|pair| {
                // The OSD draws text_muted only as an icon, so the icon floor holds.
                let min = if pair.name == "text_muted" {
                    state.min_icon_contrast
                } else {
                    (pair.min)(state)
                };
                (pair.color(colors), min)
            })
            .collect();
        pairs.extend([
            (colors.accent, state.min_icon_contrast),
            (colors.level(Level::Warning).fg, state.min_icon_contrast),
        ]);
        let legible = |alpha: f32| {
            [white(), black()].into_iter().all(|backdrop| {
                let fill = composite(colors.surface_background.opacity(alpha), backdrop);
                pairs
                    .iter()
                    .all(|(fg, min)| contrast_ratio(*fg, fill) >= *min)
            })
        };
        (0..=100u8)
            .rev()
            .map(|step| f32::from(step) / 100.)
            .take_while(|alpha| legible(*alpha))
            .last()
    }

    #[test]
    fn the_fill_floor_keeps_every_scheme_legible() {
        let state = StateTokens::default();
        for scheme in builtin_schemes() {
            let colors = scheme.palette.into_colors_with(&state, false);
            let least = least_legible_alpha(&colors, &state);
            assert!(
                least.is_some_and(|least| least <= Theme::OSD_MIN_OPACITY),
                "{}: legible from {least:?}, floor {}",
                scheme.name,
                Theme::OSD_MIN_OPACITY
            );
        }
    }

    #[test]
    fn the_window_keeps_the_shell_defaults() {
        assert_eq!(window_size(false), Size::new(px(280.), px(56.)));
        assert_eq!(window_size(true), Size::new(px(56.), px(280.)));
        assert_eq!(inset(), px(8.));
    }

    #[test]
    fn muted_wins_over_the_overflow_tone() {
        assert_eq!(tones(64, false), (Level::Accent, Color::Default));
        assert_eq!(tones(125, false), (Level::Warning, Color::Default));
        assert_eq!(tones(64, true), (Level::Muted, Color::Muted));
        assert_eq!(tones(125, true), (Level::Muted, Color::Muted));
    }
}
