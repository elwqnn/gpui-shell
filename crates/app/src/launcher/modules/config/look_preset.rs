//! Applying a bar [`Look`] from the editor and drawing it: the `[bar]` keys
//! become pending edits like any other change (Save writes them), the
//! theme's radius scale is written to `theme.toml` at once, like a scheme
//! switch.

use gpui::App;
use toml_edit::Value;
use ui::ActiveTheme;
use ui::patterns::BarCorners;

use super::schema::{ConfigPath, to_value};
use crate::bar::config::BarConfig;
use crate::bar::look::Look;
use crate::launcher::modules::theme::apply_theme;

/// Apply `look`: every `[bar]` key it owns as its own pending edit (unset
/// ones removed, so defaults apply again), then the theme's radius scale.
pub fn apply_look(look: Look, path: &ConfigPath<BarConfig>, cx: &mut App) {
    let mut bar = path.read(cx).clone();
    look.apply(&mut bar);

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
    match bar.padding {
        Some(padding) => path.set_raw(
            path.keys_for("padding"),
            to_value(&padding),
            bar.clone(),
            cx,
        ),
        None => path.remove_raw(path.keys_for("padding"), bar.clone(), cx),
    }
    for key in ["segments.gap", "segments.inset", "segments.padding"] {
        path.remove_raw(path.keys_for(key), bar.clone(), cx);
    }
    // The islands are drawn at the default size.
    if look == Look::Floating {
        path.remove_raw(path.keys_for("size"), bar.clone(), cx);
    }

    let mut theme = cx.theme().clone();
    theme.set_radius_scale(look.radius_scale());
    apply_theme(theme, cx);
}

pub fn corners(look: Look) -> BarCorners {
    match look {
        Look::Blocky => BarCorners::Square,
        Look::Floating => BarCorners::Pill,
    }
}
