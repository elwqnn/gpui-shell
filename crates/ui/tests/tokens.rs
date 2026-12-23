//! The `[tokens]` file form, the contrast floor over the built-in schemes and
//! the motion budget. None of these touch the global token store.

use ui::motion::Transition;
use ui::{
    StateTokens, StoredTheme, Theme, Token, Tokens, TokensPartial, builtin_schemes, contrast_ratio,
    contrast_violations, profiles, state_backgrounds,
};

fn parse(toml: &str) -> StoredTheme {
    toml::from_str(toml).unwrap()
}

#[test]
fn a_partial_tokens_table_round_trips() {
    let stored = parse(
        "name = \"Mine\"\n\
         [tokens.grid]\nunit = 5.0\n\
         [tokens.roles.body]\nweight = \"bold\"\n\
         [tokens.state]\ntext_muted = \"base05\"\n\
         [tokens.motion.transitions]\nbounce = false\n",
    );
    assert_eq!(stored.tokens.grid.unit, Some(5.0));
    let encoded = toml::to_string_pretty(&stored).unwrap();
    let decoded: StoredTheme = toml::from_str(&encoded).unwrap();
    assert_eq!(decoded.tokens, stored.tokens);

    let (tokens, clamped) = Tokens::resolve(&decoded.tokens);
    assert!(clamped.is_empty());
    assert_eq!(tokens.grid.unit, 5.0);
    assert_eq!(tokens.roles.body.weight, ui::Weight::Bold);
    assert_eq!(tokens.state.text_muted, ui::Slot::Base05);
    assert!(!tokens.motion.transitions.bounce);
    assert_eq!(tokens.spacing, Tokens::default().spacing);
}

#[test]
fn changed_values_round_trip_through_their_partial() {
    let mut tokens = Tokens::default();
    tokens.radius.large = 3.0;
    tokens.surface.dock = Some(0.5);
    tokens.motion.bouncy.bounce = 0.1;
    let encoded = toml::to_string_pretty(&tokens.to_partial()).unwrap();
    let decoded: TokensPartial = toml::from_str(&encoded).unwrap();
    assert_eq!(Tokens::resolve(&decoded), (tokens, Vec::new()));
}

#[test]
fn the_full_default_set_round_trips_and_never_clamps() {
    let full = Tokens::default().fill();
    let encoded = toml::to_string_pretty(&full).unwrap();
    let decoded: TokensPartial = toml::from_str(&encoded).unwrap();
    assert_eq!(Tokens::resolve(&decoded), (Tokens::default(), Vec::new()));
}

#[test]
fn an_unknown_key_fails_the_parse() {
    for toml in [
        "[tokens]\ngrid_unit = 4.0\n",
        "[tokens.grid]\nunits = 4.0\n",
        "[tokens.motion.snappy]\nsettle = 100.0\n",
    ] {
        assert!(toml::from_str::<StoredTheme>(toml).is_err(), "{toml}");
    }
}

#[test]
fn an_empty_tokens_table_gives_the_defaults() {
    let stored = parse("[tokens]\n");
    assert_eq!(stored.tokens, TokensPartial::default());
    assert_eq!(Tokens::resolve(&stored.token_file()).0, Tokens::default());
    assert_eq!(stored.into_theme().tokens(), &Tokens::default());
}

#[test]
fn the_old_top_level_keys_are_honoured() {
    let theme = parse("font_size = 15.0\nradius_scale = 0.5\nopacity = 0.8\n").into_theme();
    assert_eq!(theme.font_size(), gpui::px(15.0));
    assert_eq!(theme.radius_scale(), 0.5);
    assert_eq!(theme.opacity(), 0.8);

    // The `[tokens]` spelling wins, and a save writes only that one.
    let stored = parse("font_size = 15.0\n[tokens.text]\nbase_size = 14.0\n");
    let theme = stored.into_theme();
    assert_eq!(theme.font_size(), gpui::px(14.0));
    let encoded = toml::to_string_pretty(&StoredTheme::from_theme(&theme)).unwrap();
    assert!(!encoded.contains("font_size"), "{encoded}");
    assert!(encoded.contains("base_size = 14"), "{encoded}");
}

#[test]
fn clamping_reports_its_keys() {
    let stored = parse(
        "opacity = 3.0\n\
         [tokens.grid]\nunit = 0.0\n\
         [tokens.motion.snappy]\nsettle_ms = -5.0\n\
         [tokens.surface]\ndock = -1.0\n",
    );
    let clamped = stored.clamped();
    let keys: Vec<&str> = clamped.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "tokens.grid.unit",
            "tokens.surface.opacity",
            "tokens.surface.dock",
            "tokens.motion.snappy.settle_ms",
        ]
    );
    assert_eq!(clamped[0].used, 1.0);
    assert_eq!(
        clamped[0].to_string(),
        "tokens.grid.unit = 0 is out of range, using 1"
    );

    let theme = stored.into_theme();
    assert_eq!(theme.tokens().grid.unit, 1.0);
    assert_eq!(theme.opacity(), 1.0);
    assert_eq!(theme.tokens().surface.dock, Some(0.0));
}

#[test]
fn a_plain_theme_serializes_without_a_tokens_table() {
    let encoded = toml::to_string_pretty(&StoredTheme::from_theme(&Theme::default())).unwrap();
    assert!(!encoded.contains("tokens"), "{encoded}");
}

#[test]
fn every_profile_dimension_is_on_the_half_unit_grid() {
    for profile in profiles() {
        on_the_half_unit_grid(profile.name, &(profile.tokens)());
    }
}

fn on_the_half_unit_grid(name: &str, t: &Tokens) {
    let s = &t.spacing;
    let r = &t.radius;
    let i = &t.icon;
    let units = [
        s.xxsmall,
        s.xsmall,
        s.medium,
        s.large,
        s.xlarge,
        s.xxlarge,
        s.xxxlarge,
        r.xsmall,
        r.small,
        r.large,
        r.xlarge,
        r.xxlarge,
        r.nested_floor,
        i.xsmall,
        i.medium,
        i.large,
        i.xlarge,
        i.xxlarge,
    ];
    for value in units {
        assert_eq!((value * 2.).fract(), 0., "{name}: {value}");
    }
    // Same for the named sizes, through their file form.
    let size = toml::Table::try_from(t.size.fill()).unwrap();
    for (key, value) in size {
        let value = value.as_float().unwrap();
        assert_eq!((value * 2.).fract(), 0., "{name}: size.{key} = {value}");
    }
}

/// Text at rest, hovered and selected reaches the text minimum and icons
/// the icon minimum, on every built-in scheme. Checked: `text`,
/// `text_muted`, `text_accent`, `icon`, `icon_muted`, `icon_accent` over
/// the background, the surface, ghost hover, ghost selected and selected
/// (each composited over both) and element hover. Placeholder and disabled
/// colours are exempt.
#[test]
fn every_scheme_meets_the_contrast_minimums() {
    let failures: Vec<String> = profiles()
        .iter()
        .flat_map(|profile| {
            let state = (profile.tokens)().state;
            builtin_schemes().into_iter().flat_map(move |scheme| {
                let colors = scheme.palette.into_colors_with(&state, false);
                contrast_violations(&colors, &state)
                    .into_iter()
                    .map(move |v| format!("{} / {}: {v}", profile.name, scheme.name))
            })
        })
        .collect();
    assert_eq!(builtin_schemes().len(), 7);
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
}

/// A status colour is an icon or a word on any row: under `high_contrast` it
/// reaches the text minimum at rest and the icon minimum on every state
/// background.
#[test]
fn high_contrast_makes_every_status_colour_legible() {
    let state = StateTokens::default();
    for scheme in builtin_schemes() {
        let official = scheme.palette.into_colors().status;
        assert_eq!(official.error, scheme.palette.base08);
        assert_eq!(official.success, scheme.palette.base0b);
        let colors = scheme.palette.into_colors_with(&state, true);
        let status = &colors.status;
        for (name, fg) in [
            ("info", status.info),
            ("success", status.success),
            ("warning", status.warning),
            ("error", status.error),
            ("hint", status.hint),
        ] {
            for (on, bg) in state_backgrounds(&colors) {
                let ratio = contrast_ratio(fg, bg);
                let min = match on {
                    "background" | "surface" => state.min_text_contrast,
                    _ => state.min_icon_contrast,
                };
                assert!(ratio >= min, "{} / {name} on {on}: {ratio:.2}", scheme.name);
            }
        }
    }
}

#[test]
fn every_profile_motion_stays_within_its_budget() {
    assert_eq!((profiles()[0].tokens)(), Tokens::default());
    for profile in profiles() {
        let violations = ui::motion::budget_violations(&(profile.tokens)());
        assert!(
            violations.is_empty(),
            "{}:\n  {}",
            profile.name,
            violations.join("\n  ")
        );
    }
}

/// What a profile writes is inside every clamp range and reads back as is.
#[test]
fn every_profile_resolves_without_clamps() {
    for profile in profiles() {
        let tokens = (profile.tokens)();
        let encoded = toml::to_string_pretty(&tokens.fill()).unwrap();
        let decoded: TokensPartial = toml::from_str(&encoded).unwrap();
        assert_eq!(
            Tokens::resolve(&decoded),
            (tokens, Vec::new()),
            "{}",
            profile.name
        );
    }
}

/// `animations = false` snaps every transition, whatever a profile's
/// switches say; on, each runs as its switch does.
#[test]
fn animations_off_snaps_every_profile() {
    for profile in profiles() {
        let mut theme = Theme::default();
        theme.set_token_file((profile.tokens)().fill());
        for kind in Transition::ALL {
            let on = kind.on_in(theme.tokens());
            assert_eq!(kind.runs_with(theme.tokens(), theme.animations), on);
            theme.animations = false;
            assert!(
                !kind.runs_with(theme.tokens(), theme.animations),
                "{} {kind:?}",
                profile.name
            );
            theme.animations = true;
        }
    }
}

#[test]
fn the_budget_catches_a_slow_or_bouncy_spring_and_a_long_cascade() {
    let mut tokens = Tokens::default();
    tokens.motion.smooth.settle_ms = 400.;
    tokens.motion.bouncy.bounce = 0.3;
    tokens.motion.stagger_ms = 40.;
    let violations = ui::motion::budget_violations(&tokens);
    assert_eq!(violations.len(), 3, "{violations:#?}");
}

/// Steps the real spring from rest in 1 ms frames, one frame past
/// `settle_ms` for the half-ms settle-time search.
#[test]
fn a_spring_settles_when_its_tokens_say() {
    for (settle_ms, bounce) in [(190., 0.), (280., 0.), (300., 0.12)] {
        let config = ui::motion::spring_config(&ui::SpringTokens { settle_ms, bounce });
        let mut state = gpui::SpringState::default();
        let mut peak: f32 = 0.;
        for frame in 1..=settle_ms as usize + 1 {
            state = config.step(state, 1., 0.001);
            peak = peak.max(state.position);
            let settled = config.is_settled(state, 1., ui::motion::SETTLE_EPSILON);
            if bounce == 0. && frame == settle_ms as usize / 2 {
                assert!(!settled, "{settle_ms}: settled by {frame} ms");
            }
        }
        assert!(
            config.is_settled(state, 1., ui::motion::SETTLE_EPSILON),
            "{settle_ms}: {state:?}"
        );
        assert!(
            ((peak - 1.).max(0.) - bounce).abs() < 2e-3,
            "{settle_ms}: peak {peak}"
        );
    }
}

/// The workbench export parses back as a theme file and resolves to the
/// values it was written from, for the defaults and for every key moved.
#[test]
fn the_exported_toml_round_trips() {
    let mut changed = Tokens::default();
    changed.visit(|_, range, leaf| {
        use strum::IntoEnumIterator;
        use ui::{Leaf, Slot, Weight};
        let nudge = |v: f32| match range {
            Some((min, max)) if v + 0.3 > max => (v - 0.3).max(min),
            _ => v + 0.3,
        };
        Some(match leaf {
            Leaf::Number(v) => Leaf::Number(nudge(v)),
            Leaf::Optional(v) => Leaf::Optional(Some(nudge(v.unwrap_or(0.2)))),
            Leaf::Bool(b) => Leaf::Bool(!b),
            Leaf::Slot(s) => Leaf::Slot(Slot::iter().find(|&o| o != s).unwrap()),
            Leaf::Weight(w) => Leaf::Weight(Weight::iter().find(|&o| o != w).unwrap()),
        })
    });
    let mut leaves = Vec::new();
    Tokens::default().visit(|_, _, leaf| {
        leaves.push(leaf);
        None
    });
    let mut i = 0;
    changed.clone().visit(|key, _, leaf| {
        assert_ne!(leaf, leaves[i], "{key} did not move");
        i += 1;
        None
    });
    for tokens in [Tokens::default(), changed] {
        let stored: StoredTheme = toml::from_str(&tokens.to_toml()).unwrap();
        let (resolved, clamped) = Tokens::resolve(&stored.tokens);
        assert!(clamped.is_empty(), "{clamped:?}");
        assert_eq!(resolved, tokens);
    }
}

#[test]
fn slots_and_weights_parse_in_any_case() {
    assert_eq!("BASE0d".parse::<ui::Slot>().ok(), Some(ui::Slot::Base0d));
    assert_eq!(
        "Semibold".parse::<ui::Weight>().ok(),
        Some(ui::Weight::Semibold)
    );
    assert!("base10".parse::<ui::Slot>().is_err());
}

#[test]
fn every_token_has_an_editor_step() {
    Tokens::default().visit(|key, _, _| {
        assert!(Tokens::step(key) > 0., "{key}");
        None
    });
}
