//! WCAG contrast over the fills text and icons sit on.

use gpui::{Hsla, Rgba};

use super::colors::ThemeColors;
use super::tokens::StateTokens;

fn linear(c: f32) -> f32 {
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

/// Every text or icon colour under its minimum on a state background.
/// Placeholder and disabled colours, and accent text on element hover, are
/// exempt.
pub fn contrast_violations(colors: &ThemeColors, state: &StateTokens) -> Vec<String> {
    let pairs = [
        ("text", colors.text, state.min_text_contrast),
        ("text_muted", colors.text_muted, state.min_text_contrast),
        ("text_accent", colors.text_accent, state.min_text_contrast),
        ("icon", colors.icon, state.min_icon_contrast),
        ("icon_muted", colors.icon_muted, state.min_icon_contrast),
        ("icon_accent", colors.icon_accent, state.min_icon_contrast),
    ];
    let backgrounds = state_backgrounds(colors);
    let mut out = Vec::new();
    for (name, fg, min) in pairs {
        for (on, bg) in &backgrounds {
            // Filled hover rows and buttons carry accent icons, never accent text.
            if name == "text_accent" && *on == "element hover" {
                continue;
            }
            let ratio = contrast_ratio(fg, *bg);
            if ratio < min {
                out.push(format!("{name} on {on}: {ratio:.2} < {min}"));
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
