//! Applying a [`Profile`] from the editor and drawing it: the `[bar]` keys
//! become pending edits like any other change (Save writes them), the full
//! token set is written to `theme.toml` at once, like a scheme switch.

use gpui::App;
use toml_edit::Value;
use ui::patterns::BarCorners;
use ui::{ActiveTheme, Profile, Token, Tokens};

use super::schema::{ConfigPath, to_value};
use crate::bar::config::BarConfig;
use crate::bar::look;
use crate::config::{ActiveConfig, legacy};
use crate::launcher::modules::theme::apply_theme;

/// Apply `profile`: every `[bar]` key it owns as its own pending edit, the
/// deprecated size keys removed so they stop folding over the tokens, then
/// its tokens.
pub fn apply_profile(profile: &Profile, path: &ConfigPath<BarConfig>, cx: &mut App) {
    let mut bar = path.read(cx).clone();
    look::apply(&profile.bar, &mut bar);
    (bar.padding, bar.size, bar.segments) = (None, None, Default::default());

    let mut set: Vec<(&str, Value)> = vec![
        ("style", to_value(&bar.style)),
        ("show_border", to_value(&bar.show_border)),
        ("widget_stretch", to_value(&bar.widget_stretch)),
    ];
    if profile.bar.chips.is_some() {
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

    // The live theme keeps its scheme; fold without the removed keys so they
    // stop overriding the profile's tokens now.
    let mut theme = cx.theme().clone();
    theme.set_token_file((profile.tokens)().fill());
    let mut config = cx.config().clone();
    config.bar = bar;
    theme.set_token_fallback(legacy::fold(&config, &theme).0);
    apply_theme(theme, cx);
}

/// The miniature bar's corners for `tokens`.
pub fn corners(tokens: &Tokens) -> BarCorners {
    let radius = tokens.radius.bar_floating * tokens.radius.scale;
    if radius == 0. {
        BarCorners::Square
    } else if radius < Tokens::default().radius.bar_floating {
        BarCorners::Round
    } else {
        BarCorners::Pill
    }
}
