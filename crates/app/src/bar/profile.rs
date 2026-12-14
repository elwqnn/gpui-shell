//! A profile's bar keys on [`BarConfig`], and which profile the shell is in.
//! Widgets, placement and modules are never touched.

use ui::{BarLook, Profile, Tokens};

use super::config::BarConfig;

/// Set the `[bar]` keys `look` owns, through the mapping the stories use.
pub fn apply(look: &BarLook, bar: &mut BarConfig) {
    let mut spec = bar.spec();
    spec.apply(look);
    bar.style = spec.style;
    bar.show_border = spec.show_border;
    bar.widget_background = spec.widget_background;
    bar.widget_border = spec.widget_border;
    bar.widget_stretch = spec.widget_stretch;
}

/// Whether `bar` and `tokens` are exactly what applying `profile` gives.
pub fn matches(profile: &Profile, bar: &BarConfig, tokens: &Tokens) -> bool {
    bar.spec().matches(&profile.bar) && *tokens == (profile.tokens)()
}

/// The index in [`ui::profiles`] of the profile `bar` and `tokens` are in;
/// past the end when none.
pub fn current_index(bar: &BarConfig, tokens: &Tokens) -> usize {
    let all = ui::profiles();
    all.iter()
        .position(|p| matches(p, bar, tokens))
        .unwrap_or(all.len())
}

/// The profile `bar` and `tokens` are in, if any.
#[cfg(test)]
pub fn current(bar: &BarConfig, tokens: &Tokens) -> Option<&'static Profile> {
    ui::profiles().get(current_index(bar, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::config::BarStyle;
    use ui::motion::Transition;
    use ui::patterns::BarEdge;
    use ui::patterns::bar::BarSpec;

    fn applied(profile: &Profile, bar: &mut BarConfig) -> Tokens {
        apply(&profile.bar, bar);
        let mut theme = ui::Theme::default();
        theme.set_token_file((profile.tokens)().to_partial());
        theme.tokens().clone()
    }

    /// Each profile is recognised after it is applied, and no other claims it.
    #[test]
    fn profiles_round_trip_through_detection() {
        for profile in ui::profiles() {
            let mut bar = BarConfig::default();
            let tokens = applied(profile, &mut bar);
            let found = current(&bar, &tokens).map(|p| p.name);
            assert_eq!(found, Some(profile.name));
            // One token off is no profile at all.
            let mut nudged = tokens.clone();
            nudged.radius.scale += 0.5;
            assert_eq!(current(&bar, &nudged).map(|p| p.name), None);
        }
    }

    /// The shell and the workbench reach the same bar from the same profile.
    #[test]
    fn a_profile_gives_the_config_the_workbench_spec() {
        for profile in ui::profiles() {
            let mut bar = BarConfig::default();
            apply(&profile.bar, &mut bar);
            let mut spec = BarSpec::default();
            spec.apply(&profile.bar);
            assert_eq!(bar.spec(), spec, "{}", profile.name);
        }
    }

    /// Out of the box the shell is Floating, so the picker marks it and the
    /// stock config needs no keys for it.
    #[test]
    fn the_default_config_is_floating() {
        let found = current(&BarConfig::default(), &Tokens::default()).map(|p| p.name);
        assert_eq!(found, Some("Floating"));
    }

    /// Blocky is an attached flush bar with square corners and no end padding.
    #[test]
    fn blocky_is_the_old_blocky_look() {
        let blocky = ui::profiles().iter().find(|p| p.name == "Blocky").unwrap();
        let mut bar = BarConfig::default();
        let tokens = applied(blocky, &mut bar);
        assert_eq!(bar.style, BarStyle::Attached);
        assert!(bar.widget_stretch && !bar.show_border);
        assert!(!bar.widget_background && !bar.widget_border);
        assert_eq!(tokens.radius.scale, 0.0);
        assert_eq!(tokens.size.bar_padding, Some(0.0));
    }

    /// Calm leaves only hovers and fades moving.
    #[test]
    fn calm_moves_only_hovers_and_fades() {
        let calm = ui::profiles().iter().find(|p| p.name == "Calm").unwrap();
        let tokens = (calm.tokens)();
        for kind in Transition::ALL {
            let on = matches!(kind, Transition::Hover | Transition::Fade);
            assert_eq!(kind.on_in(&tokens), on, "{kind:?}");
        }
    }

    /// A bar the Rounded preset set up is Floating: islands ignore the chip keys.
    #[test]
    fn the_rounded_keys_are_floating() {
        let rounded: BarConfig = toml::from_str(concat!(
            "style = \"rounded\"\n",
            "show_border = true\n",
            "widget_background = false\n",
            "widget_border = false\n",
        ))
        .expect("parses");
        assert_eq!(rounded.style, BarStyle::Bubbles);
        let found = current(&rounded, &Tokens::default()).map(|p| p.name);
        assert_eq!(found, Some("Floating"));
    }

    /// An attached or floating bar written by hand keeps its chips.
    #[test]
    fn chip_styles_keep_their_chips() {
        let bar: BarConfig = toml::from_str("style = \"floating\"\n").expect("parses");
        assert!(bar.widget_background && bar.widget_border);
    }

    /// A profile never touches what the user placed in the bar.
    #[test]
    fn profiles_leave_widgets_alone() {
        for profile in ui::profiles() {
            let mut bar = BarConfig {
                start: vec!["Clock".into()],
                position: BarEdge::Left,
                ..Default::default()
            };
            apply(&profile.bar, &mut bar);
            assert_eq!(bar.start, vec!["Clock".into()]);
            assert_eq!(bar.position, BarEdge::Left);
        }
    }
}
