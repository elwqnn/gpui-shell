//! On-screen display: the pill that flashes up on a volume or brightness change.

use gpui::{App, Hsla, IntoElement, RenderOnce, Window, div, prelude::*, px};

use crate::{
    ActiveTheme, Color, Icon, IconName, IconSize, ProgressBar, ProgressTone, Radius, Spacing,
    StyledExt, TextRole,
};

/// Room for the widest value (`100%`), so the pill does not twitch between
/// 9% and 100%.
const VALUE_WIDTH: f32 = 36.;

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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = theme.colors();
        let background = self.background.unwrap_or_else(|| theme.surface(None));
        let (tone, icon_color) = tones(self.level, self.muted);
        let vertical = self.vertical;

        let icon = Icon::new(self.icon)
            .size(IconSize::design(18.))
            .color(icon_color);

        let value = div()
            .flex_none()
            .text_role(TextRole::DataMd)
            .text_color(colors.text)
            .child(format!("{}%", self.level));

        // Clamped so the tone above, not the bar's own overflow rule, decides the colour.
        let track = ProgressBar::new(f32::from(self.level.min(100)), 100.)
            .id("osd-level")
            .tone(tone)
            .thickness(Spacing::XSmall.pixels());

        div()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .gap(Spacing::Large.pixels())
            .bg(background)
            .border_1()
            .border_color(colors.border)
            .rounded(Radius::Full.pixels())
            .map(|el| {
                if vertical {
                    el.flex_col()
                        .py(Spacing::Large.pixels())
                        .child(value.w(px(40.)).text_center())
                        .child(div().flex_1().min_h(px(0.)).child(track.vertical()))
                        .child(icon)
                } else {
                    el.px(Spacing::Large.pixels())
                        .child(icon)
                        .child(div().flex_1().min_w(px(0.)).child(track))
                        .child(value.w(px(VALUE_WIDTH)).text_right())
                }
            })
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
