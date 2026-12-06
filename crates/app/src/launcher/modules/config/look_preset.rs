//! Applying a bar [`Look`] from the editor and drawing it: the `[bar]` keys
//! become pending edits like any other change (Save writes them), the
//! theme's tokens are written to `theme.toml` at once, like a scheme
//! switch.

use gpui::App;
use toml_edit::Value;
use ui::ActiveTheme;
use ui::patterns::BarCorners;

use super::schema::{ConfigPath, to_value};
use crate::bar::config::BarConfig;
use crate::bar::look::Look;
use crate::config::{ActiveConfig, legacy};
use crate::launcher::modules::theme::apply_theme;

/// Apply `look`: every `[bar]` key it owns as its own pending edit, the
/// deprecated size keys removed so they stop folding over the tokens, then
/// the theme tokens it owns.
pub fn apply_look(look: Look, path: &ConfigPath<BarConfig>, cx: &mut App) {
    let mut bar = path.read(cx).clone();
    look.apply(&mut bar);
    (bar.padding, bar.size, bar.segments) = (None, None, Default::default());

    let mut set: Vec<(&str, Value)> = vec![
        ("style", to_value(&bar.style)),
        ("show_border", to_value(&bar.show_border)),
        ("widget_stretch", to_value(&bar.widget_stretch)),
    ];
    if look == Look::Blocky {
        set.push(("widget_background", to_value(&bar.widget_background)));
        set.push(("widget_border", to_value(&bar.widget_border)));
    }
    for (key, value) in set {
        path.set_raw(path.keys_for(key), value, bar.clone(), cx);
    }
    for key in [
        "padding",
        "size",
        "segments.gap",
        "segments.inset",
        "segments.padding",
    ] {
        path.remove_raw(path.keys_for(key), bar.clone(), cx);
    }

    // Fold without the removed keys, so they stop overriding the look's tokens now.
    let mut config = cx.config().clone();
    config.bar = bar;
    let mut theme = cx.theme().clone();
    theme.set_token_fallback(legacy::fold(&config, &theme).0);
    look.apply_tokens(&mut theme);
    apply_theme(theme, cx);
}

pub fn corners(look: Look) -> BarCorners {
    match look {
        Look::Blocky => BarCorners::Square,
        Look::Floating => BarCorners::Pill,
    }
}
