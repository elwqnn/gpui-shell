//! WCAG contrast over the fills text and icons sit on.

use gpui::{Hsla, Rgba};

use super::colors::ThemeColors;
use super::tokens::StateTokens;

pub(super) fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(color: Hsla) -> f32 {
    let c = Rgba::from(color);
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// The WCAG ratio of two opaque colours, 1 to 21.
pub fn contrast_ratio(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `top` drawn over `bottom`.
pub fn composite(top: Hsla, bottom: Hsla) -> Hsla {
    let (t, b) = (Rgba::from(top), Rgba::from(bottom));
    let a = t.a + b.a * (1. - t.a);
    if a == 0. {
        return bottom;
    }
    let mix = |t_c: f32, b_c: f32| (t_c * t.a + b_c * b.a * (1. - t.a)) / a;
    Rgba {
        r: mix(t.r, b.r),
        g: mix(t.g, b.g),
        b: mix(t.b, b.b),
        a,
    }
    .into()
}

/// The fills text and icons sit on at rest, hovered and selected, each
/// translucent one composited over the background and over the surface.
pub fn state_backgrounds(colors: &ThemeColors) -> Vec<(&'static str, Hsla)> {
    let (bg, surface) = (colors.background, colors.surface_background);
    let mut out = vec![("background", bg), ("surface", surface)];
    for (name, fill) in [
        ("ghost hover", colors.ghost_element_hover),
        ("ghost selected", colors.ghost_element_selected),
        ("selected", colors.element_selected),
    ] {
        out.push((name, composite(fill, bg)));
        out.push((name, composite(fill, surface)));
    }
    out.push(("element hover", composite(colors.element_hover, bg)));
    out
}

/// A text or icon colour that must reach its minimum on every state background.
#[derive(Clone, Copy)]
pub struct ContrastPair {
    pub name: &'static str,
    /// The colour as a place, so muted ones can be lifted in place.
    pub fg: fn(&mut ThemeColors) -> &mut Hsla,
    pub min: fn(&StateTokens) -> f32,
    /// The full colour a muted one is lifted toward under `lift_muted`.
    pub full: Option<fn(&ThemeColors) -> Hsla>,
}

impl ContrastPair {
    pub fn color(&self, colors: &ThemeColors) -> Hsla {
        *(self.fg)(&mut colors.clone())
    }
}

/// Placeholder and disabled colours are exempt.
pub const CONTRAST_PAIRS: [ContrastPair; 6] = {
    let text = |s: &StateTokens| s.min_text_contrast;
    let icon = |s: &StateTokens| s.min_icon_contrast;
    [
        ContrastPair {
            name: "text",
            fg: |c| &mut c.text,
            min: text,
            full: None,
        },
        ContrastPair {
            name: "text_muted",
            fg: |c| &mut c.text_muted,
            min: text,
            full: Some(|c| c.text),
        },
        ContrastPair {
            name: "text_accent",
            fg: |c| &mut c.text_accent,
            min: text,
            full: None,
        },
        ContrastPair {
            name: "icon",
            fg: |c| &mut c.icon,
            min: icon,
            full: None,
        },
        ContrastPair {
            name: "icon_muted",
            fg: |c| &mut c.icon_muted,
            min: icon,
            full: Some(|c| c.icon),
        },
        ContrastPair {
            name: "icon_accent",
            fg: |c| &mut c.icon_accent,
            min: icon,
            full: None,
        },
    ]
};

/// Every [`CONTRAST_PAIRS`] colour under its minimum on a state background.
pub fn contrast_violations(colors: &ThemeColors, state: &StateTokens) -> Vec<String> {
    let backgrounds = state_backgrounds(colors);
    let mut out = Vec::new();
    for pair in &CONTRAST_PAIRS {
        let (fg, min) = (pair.color(colors), (pair.min)(state));
        for (on, bg) in &backgrounds {
            let ratio = contrast_ratio(fg, *bg);
            if ratio < min {
                out.push(format!("{} on {on}: {ratio:.2} < {min}", pair.name));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{black, white};

    #[test]
    fn black_on_white_is_21() {
        assert!((contrast_ratio(black(), white()) - 21.).abs() < 0.01);
    }

    #[test]
    fn a_half_white_over_black_is_mid_grey() {
        let grey = Rgba::from(composite(white().alpha(0.5), black()));
        assert!((grey.r - 0.5).abs() < 1e-4 && grey.a == 1.);
    }
}
