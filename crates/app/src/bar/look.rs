//! Presets for the bar's overall look: one choice that sets the handful of
//! `[bar]` keys and the theme tokens that together make the shell blocky or
//! floating. Widgets and their order are left alone.

use ui::{Theme, Tokens, TokensPartial};

use super::config::{BarConfig, BarStyle};

type Slot = fn(&mut TokensPartial) -> &mut Option<f32>;

/// The bar tokens every look resets to their defaults.
const SEGMENT_TOKENS: [Slot; 3] = [
    |t| &mut t.size.bar_island_gap,
    |t| &mut t.size.bar_island_margin,
    |t| &mut t.size.bar_segment_padding,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Square corners everywhere; an attached bar whose chips and
    /// workspace cells sit flush and full height.
    Blocky,
    /// The stock look: floating islands, one per entry, chips bare inside.
    /// It takes the place of the Rounded look, whose keys it shares.
    Floating,
}

impl Look {
    pub const ALL: [Look; 2] = [Look::Blocky, Look::Floating];

    pub fn label(self) -> &'static str {
        match self {
            Look::Blocky => "Blocky",
            Look::Floating => "Floating",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Look::Blocky => "Square corners, attached bar, flush full-height segments",
            Look::Floating => "Floating islands, one per entry, the stock look",
        }
    }

    /// The theme's `radius_scale` that goes with the look.
    pub fn radius_scale(self) -> f32 {
        match self {
            Look::Blocky => 0.0,
            Look::Floating => 1.0,
        }
    }

    /// The `bar_padding` token of the look: none on a Blocky bar's ends.
    pub fn padding(self) -> Option<f32> {
        match self {
            Look::Blocky => Some(0.0),
            Look::Floating => None,
        }
    }

    /// Set the `[bar]` keys the look owns. Everything else - widgets,
    /// position, modules - stays as it is.
    pub fn apply(self, bar: &mut BarConfig) {
        match self {
            Look::Blocky => {
                bar.style = BarStyle::Attached;
                bar.show_border = false;
                bar.widget_background = false;
                bar.widget_border = false;
                bar.widget_stretch = true;
            }
            // Islands draw no chips, so the chip keys stay as they are.
            Look::Floating => {
                bar.style = BarStyle::Bubbles;
                bar.show_border = true;
                bar.widget_stretch = false;
            }
        }
    }

    /// Set the theme tokens the look owns: the radius scale, the bar's end
    /// padding and its segment spacing; Floating also draws the islands at
    /// the default size, while a Blocky bar keeps its own.
    pub fn apply_tokens(self, theme: &mut Theme) {
        theme.set_radius_scale(self.radius_scale());
        theme.set_token(|t| &mut t.size.bar_padding, self.padding());
        for slot in SEGMENT_TOKENS {
            theme.set_token(slot, None);
        }
        if self == Look::Floating {
            theme.set_token(|t| &mut t.size.bar_thickness, None);
        }
    }

    /// Whether `bar` and `tokens` are exactly what [`apply`](Self::apply)
    /// and [`apply_tokens`](Self::apply_tokens) would produce, so the
    /// editor can mark the current look.
    pub fn matches(self, bar: &BarConfig, tokens: &Tokens) -> bool {
        let mut expected = bar.clone();
        self.apply(&mut expected);
        let stock = Tokens::default();
        let (size, base) = (&tokens.size, &stock.size);
        expected == *bar
            && (tokens.radius.scale - self.radius_scale()).abs() < f32::EPSILON
            && size.bar_padding == self.padding()
            && (
                size.bar_island_gap,
                size.bar_island_margin,
                size.bar_segment_padding,
            ) == (
                base.bar_island_gap,
                base.bar_island_margin,
                base.bar_segment_padding,
            )
            && (self == Look::Blocky || size.bar_thickness == base.bar_thickness)
    }

    /// The look `bar` and the theme are in, if any.
    pub fn current(bar: &BarConfig, tokens: &Tokens) -> Option<Look> {
        Self::ALL.into_iter().find(|look| look.matches(bar, tokens))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looked(look: Look, bar: &mut BarConfig, theme: &mut Theme) {
        look.apply(bar);
        look.apply_tokens(theme);
    }

    /// Each preset is recognisable after it is applied, and no other preset
    /// claims it.
    #[test]
    fn presets_round_trip_through_detection() {
        for look in Look::ALL {
            let (mut bar, mut theme) = (BarConfig::default(), Theme::default());
            looked(look, &mut bar, &mut theme);
            assert_eq!(Look::current(&bar, theme.tokens()), Some(look));
            // The scale is part of the look: blocky at scale 1 is not blocky.
            theme.set_radius_scale(look.radius_scale() + 0.5);
            assert_eq!(Look::current(&bar, theme.tokens()), None);
        }
    }

    /// Blocky is an attached flush bar with no end padding; Floating gives
    /// the islands at their default size.
    #[test]
    fn presets_are_the_reference_configs() {
        let (mut blocky, mut theme) = (BarConfig::default(), Theme::default());
        looked(Look::Blocky, &mut blocky, &mut theme);
        assert_eq!(blocky.style, BarStyle::Attached);
        assert!(blocky.widget_stretch && !blocky.show_border && !blocky.widget_border);
        assert_eq!(theme.tokens().size.bar_padding, Some(0.0));
        assert_eq!(theme.token_file().size.bar_padding, Some(0.0));

        let mut floating = BarConfig::default();
        let mut file = TokensPartial::default();
        file.size.bar_thickness = Some(8.0);
        file.size.bar_island_gap = Some(4.0);
        theme.set_token_file(file);
        looked(Look::Floating, &mut floating, &mut theme);
        assert_eq!(floating.style, BarStyle::Bubbles);
        assert_eq!(
            theme.tokens().size.bar_thickness,
            Tokens::default().size.bar_thickness
        );
        assert_eq!(
            theme.tokens().size.bar_island_gap,
            Tokens::default().size.bar_island_gap
        );
        assert!(floating.widget_background && floating.widget_border);
        assert!(!floating.widget_stretch);
        assert_eq!(theme.tokens().size.bar_padding, None);
    }

    /// A Floating bar resized in the theme is no longer the Floating look;
    /// a Blocky one keeps its look at any size.
    #[test]
    fn only_floating_owns_the_size() {
        for look in Look::ALL {
            let (mut bar, mut theme) = (BarConfig::default(), Theme::default());
            looked(look, &mut bar, &mut theme);
            theme.set_token(|t| &mut t.size.bar_thickness, Some(10.0));
            let kept = Look::current(&bar, theme.tokens()) == Some(look);
            assert_eq!(kept, look == Look::Blocky, "{look:?}");
        }
    }

    /// Out of the box the shell is in the floating look, so the chooser
    /// marks it and the stock config needs no `[bar]` keys for it.
    #[test]
    fn the_default_config_is_the_floating_look() {
        let bar = BarConfig::default();
        assert_eq!(bar.style, BarStyle::Bubbles);
        assert_eq!(
            Look::current(&bar, Theme::default().tokens()),
            Some(Look::Floating)
        );
    }

    /// An attached or floating bar written by hand keeps its chips.
    #[test]
    fn chip_styles_keep_their_chips() {
        let bar: BarConfig = toml::from_str("style = \"floating\"\n").expect("parses");
        assert!(bar.widget_background && bar.widget_border);
    }

    /// A bar the Rounded preset set up is now the Floating look.
    #[test]
    fn the_rounded_keys_are_the_floating_look() {
        let tokens = Theme::default().tokens().clone();
        let rounded: BarConfig = toml::from_str(concat!(
            "style = \"bubbles\"\n",
            "show_border = true\n",
            "widget_background = false\n",
            "widget_border = false\n",
            "widget_stretch = false\n",
        ))
        .expect("parses");
        assert_eq!(Look::current(&rounded, &tokens), Some(Look::Floating));

        let named: BarConfig = toml::from_str("style = \"rounded\"\n").expect("parses");
        assert_eq!(named.style, BarStyle::Bubbles);
        assert_eq!(Look::current(&named, &tokens), Some(Look::Floating));
    }

    /// A preset never touches what the user placed in the bar.
    #[test]
    fn presets_leave_widgets_alone() {
        let mut bar = BarConfig {
            start: vec!["Clock".into()],
            ..Default::default()
        };
        let mut theme = Theme::default();
        theme.set_token(|t| &mut t.size.bar_thickness, Some(10.0));
        looked(Look::Blocky, &mut bar, &mut theme);
        assert_eq!(bar.start, vec!["Clock".into()]);
        assert_eq!(theme.tokens().size.bar_thickness, 10.0);
    }
}
