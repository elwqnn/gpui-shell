//! Presets for the bar's overall look: one choice that sets the handful of
//! `[bar]` keys and the theme's `radius_scale` that together make the
//! shell blocky or floating. Widgets and their order are left alone.

use super::config::{BarConfig, BarStyle};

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

    /// Set the `[bar]` keys the look owns. Everything else - widgets,
    /// position, modules, and the size of a Blocky bar - stays as it is.
    pub fn apply(self, bar: &mut BarConfig) {
        match self {
            Look::Blocky => {
                bar.style = BarStyle::Attached;
                bar.show_border = false;
                bar.widget_background = false;
                bar.widget_border = false;
                bar.widget_stretch = true;
                bar.padding = Some(0.0);
            }
            // Islands draw no chips, so the chip keys stay as they are.
            Look::Floating => {
                bar.style = BarStyle::Bubbles;
                bar.show_border = true;
                bar.widget_stretch = false;
                bar.padding = None;
                bar.size = f32::from(ui::patterns::BarCtx::island());
            }
        }
        bar.segments = Default::default();
    }

    /// Whether `bar` and `radius_scale` are exactly what [`apply`](Self::apply)
    /// would produce, so the editor can mark the current look.
    pub fn matches(self, bar: &BarConfig, radius_scale: f32) -> bool {
        let mut expected = bar.clone();
        self.apply(&mut expected);
        expected == *bar && (radius_scale - self.radius_scale()).abs() < f32::EPSILON
    }

    /// The look `bar` and the theme are in, if any.
    pub fn current(bar: &BarConfig, radius_scale: f32) -> Option<Look> {
        Self::ALL
            .into_iter()
            .find(|look| look.matches(bar, radius_scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each preset is recognisable after it is applied, and no other preset
    /// claims it.
    #[test]
    fn presets_round_trip_through_detection() {
        for look in Look::ALL {
            let mut bar = BarConfig::default();
            look.apply(&mut bar);
            assert_eq!(Look::current(&bar, look.radius_scale()), Some(look));
            // The scale is part of the look: blocky at scale 1 is not blocky.
            assert_eq!(Look::current(&bar, look.radius_scale() + 0.5), None);
        }
    }

    /// Blocky is an attached flush bar; Floating gives the islands.
    #[test]
    fn presets_are_the_reference_configs() {
        let mut blocky = BarConfig::default();
        Look::Blocky.apply(&mut blocky);
        assert_eq!(blocky.style, BarStyle::Attached);
        assert!(blocky.widget_stretch && !blocky.show_border && !blocky.widget_border);
        assert_eq!(blocky.padding, Some(0.0));

        let mut floating = BarConfig {
            size: 32.0,
            ..Default::default()
        };
        Look::Floating.apply(&mut floating);
        assert_eq!(floating.style, BarStyle::Bubbles);
        assert_eq!(floating.size, 36.0);
        assert!(floating.widget_background && floating.widget_border);
        assert!(!floating.widget_stretch);
        assert_eq!(floating.padding, None);
    }

    /// Out of the box the shell is in the floating look, so the chooser
    /// marks it and the stock config needs no `[bar]` keys for it.
    #[test]
    fn the_default_config_is_the_floating_look() {
        let bar = BarConfig::default();
        assert_eq!(bar.style, BarStyle::Bubbles);
        assert_eq!(
            Look::current(&bar, ui::Theme::DEFAULT_RADIUS_SCALE),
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
        let rounded: BarConfig = toml::from_str(concat!(
            "style = \"bubbles\"\n",
            "show_border = true\n",
            "widget_background = false\n",
            "widget_border = false\n",
            "widget_stretch = false\n",
        ))
        .expect("parses");
        assert_eq!(Look::current(&rounded, 1.0), Some(Look::Floating));

        let named: BarConfig = toml::from_str("style = \"rounded\"\n").expect("parses");
        assert_eq!(named.style, BarStyle::Bubbles);
        assert_eq!(Look::current(&named, 1.0), Some(Look::Floating));
    }

    /// A preset never touches what the user placed in the bar.
    #[test]
    fn presets_leave_widgets_alone() {
        let mut bar = BarConfig {
            start: vec!["Clock".into()],
            size: 40.0,
            ..Default::default()
        };
        Look::Blocky.apply(&mut bar);
        assert_eq!(bar.start, vec!["Clock".into()]);
        assert_eq!(bar.size, 40.0);
    }
}
