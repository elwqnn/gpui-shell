//! Applying a [`Profile`] from the editor and drawing it: its tokens that
//! differ from the defaults are written to `theme.toml` at once, like a
//! scheme switch, and only then do the `[bar]` keys become pending edits
//! like any other change (Save writes them).

use gpui::App;
use toml_edit::Value;
use ui::patterns::{BarCorners, BarSpec};
use ui::{ActiveTheme, Profile, Theme, Tokens};

use super::schema::{ConfigPath, to_value};
use crate::bar::profile;
use crate::config::{ActiveConfig, Config, legacy};
use crate::launcher::modules::theme::apply_theme;

/// `config` and `theme` with `profile` applied, and the moved keys that
/// were set and so must be removed from `config.toml`: each would fold over
/// a token the profile leaves at its default, so that token is written too.
fn applied(
    profile: &Profile,
    config: &Config,
    theme: &Theme,
) -> (Config, Theme, Vec<&'static str>) {
    let mut config = config.clone();
    profile::apply(&profile.bar, &mut config.bar);
    let tokens = (profile.tokens)();
    let mut file = tokens.to_partial();
    legacy::pin(&config.legacy, &tokens, &mut file);
    let removed = std::mem::take(&mut config.legacy).into_keys().collect();
    let mut theme = theme.clone();
    theme.set_token_file(file);
    theme.set_token_fallback(legacy::fold(&config, &theme).0);
    (config, theme, removed)
}

/// Apply `profile`: its tokens, then, once `theme.toml` is written, every
/// `[bar]` key it owns and every legacy key it shadows as pending edits.
pub fn apply_profile(profile: &Profile, cx: &mut App) {
    let (config, theme, removed) = applied(profile, cx.config(), cx.theme());
    if !apply_theme(theme, cx) {
        return;
    }
    let bar = &config.bar;
    let mut set: Vec<(&str, Value)> = vec![
        ("style", to_value(&bar.style)),
        ("show_border", to_value(&bar.show_border)),
        ("widget_stretch", to_value(&bar.widget_stretch)),
    ];
    if profile.bar.chips.is_some() {
        set.push(("widget_background", to_value(&bar.widget_background)));
        set.push(("widget_border", to_value(&bar.widget_border)));
    }
    let root = ConfigPath::<Config>::root();
    for (key, value) in set {
        root.set_raw(vec!["bar", key], value, config.clone(), cx);
    }
    for key in removed {
        root.remove_raw(key.split('.').collect(), config.clone(), cx);
    }
}

/// The miniature bar's corners: those `spec` draws under `tokens`.
pub fn corners(spec: &BarSpec, tokens: &Tokens) -> BarCorners {
    let radius = spec.radius_in(tokens);
    if radius <= 0. {
        BarCorners::Square
    } else if radius >= BarSpec::size_in(tokens) / 2. {
        BarCorners::Pill
    } else {
        BarCorners::Round
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A moved key would fold over a token the profile leaves at its
    /// default; applying removes every one, so the picker marks the profile
    /// at once, and pins its token, so a discard that brings it back does not
    /// unmark it.
    #[test]
    fn a_profile_clears_the_moved_keys() {
        let old = Config::parse("[bar]\nsize = 5\n[dock]\nicon_size = 40\n").expect("parses");
        let mut theme = Theme::default();
        legacy::apply(&old, &mut theme);
        for p in ui::profiles() {
            let (config, mut theme, removed) = applied(p, &old, &theme);
            assert_eq!(removed, ["bar.size", "dock.icon_size"]);
            let found = profile::current(&config.bar, theme.tokens()).map(|p| p.name);
            assert_eq!(found, Some(p.name));

            legacy::apply(&old, &mut theme);
            let found = profile::current(&config.bar, theme.tokens()).map(|p| p.name);
            assert_eq!(found, Some(p.name), "after a discard");
        }
    }

    /// Each profile's preview has the corners the shell draws under its
    /// tokens (`BarSpec::radius_in`, which the ctx tests tie to the drawn
    /// radius): islands as round as the surface radius, Blocky square.
    #[test]
    fn previews_follow_the_shell_radius() {
        let expected = [
            ("Floating", BarCorners::Pill),
            ("Blocky", BarCorners::Square),
            ("Compact", BarCorners::Pill),
            ("Comfortable", BarCorners::Pill),
            ("Sharp", BarCorners::Round),
            ("Calm", BarCorners::Pill),
        ];
        assert_eq!(ui::profiles().len(), expected.len());
        for (p, expected) in ui::profiles().iter().zip(expected) {
            let mut spec = BarSpec::default();
            spec.apply(&p.bar);
            assert_eq!((p.name, corners(&spec, &(p.tokens)())), expected);
        }
    }
}
