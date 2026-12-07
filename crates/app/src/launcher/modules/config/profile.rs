//! Applying a [`Profile`] from the editor and drawing it: the full token set
//! is written to `theme.toml` at once, like a scheme switch, and only then do
//! the `[bar]` keys become pending edits like any other change (Save writes
//! them).

use gpui::App;
use toml_edit::Value;
use ui::patterns::{BarCorners, BarSpec};
use ui::{ActiveTheme, Profile, Theme, Token, Tokens};

use super::schema::{ConfigPath, to_value};
use crate::bar::profile;
use crate::config::{ActiveConfig, Config, legacy};
use crate::launcher::modules::theme::apply_theme;

/// The deprecated keys that fold into a token a full token file leaves
/// open, so they would still override the profile.
fn legacy_keys(c: &mut Config) -> [(&'static str, &mut Option<f32>); 12] {
    [
        ("bar.padding", &mut c.bar.padding),
        ("bar.size", &mut c.bar.size),
        ("bar.segments.gap", &mut c.bar.segments.gap),
        ("bar.segments.inset", &mut c.bar.segments.inset),
        ("bar.segments.padding", &mut c.bar.segments.padding),
        ("bar.opacity", &mut c.bar.opacity),
        ("dock.opacity", &mut c.dock.opacity),
        ("launcher.opacity", &mut c.launcher.opacity),
        ("notification.opacity", &mut c.notification.opacity),
        ("osd.opacity", &mut c.osd.opacity),
        ("panels.opacity", &mut c.panels.opacity),
        ("frame.opacity", &mut c.frame.opacity),
    ]
}

/// `config` and `theme` with `profile` applied, and the legacy keys that
/// were set and so must be removed from `config.toml`.
fn applied(
    profile: &Profile,
    config: &Config,
    theme: &Theme,
) -> (Config, Theme, Vec<&'static str>) {
    let mut config = config.clone();
    profile::apply(&profile.bar, &mut config.bar);
    let removed = legacy_keys(&mut config)
        .into_iter()
        .filter_map(|(key, value)| value.take().map(|_| key))
        .collect();
    let mut theme = theme.clone();
    theme.set_token_file((profile.tokens)().fill());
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

    /// A legacy opacity key would fold over the profile's open surface
    /// token; applying removes it, so the picker marks the profile at once.
    #[test]
    fn a_profile_clears_legacy_opacity() {
        let config: Config = toml::from_str("[bar]\nopacity = 0.8\n").expect("parses");
        let mut theme = Theme::default();
        legacy::apply(&config, &mut theme);
        for p in ui::profiles() {
            let (config, theme, removed) = applied(p, &config, &theme);
            assert_eq!(removed, ["bar.opacity"]);
            let found = profile::current(&config.bar, theme.tokens()).map(|p| p.name);
            assert_eq!(found, Some(p.name));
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
