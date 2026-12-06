//! Size and opacity keys that left `config.toml` for `theme.toml` `[tokens]`.
//! For one release each is still read and folded under the theme's own keys:
//! a token the theme sets wins.

use ui::{Theme, TokensPartial};

use super::Config;

struct Moved {
    key: &'static str,
    token: &'static str,
    read: fn(&Config) -> Option<f32>,
    slot: fn(&mut TokensPartial) -> &mut Option<f32>,
    /// px in `config.toml`, grid units in `[tokens]`.
    px: bool,
}

const MOVED: &[Moved] = &[
    Moved {
        key: "bar.size",
        token: "tokens.size.bar_thickness",
        read: |c| c.bar.size,
        slot: |t| &mut t.size.bar_thickness,
        px: true,
    },
    Moved {
        key: "bar.padding",
        token: "tokens.size.bar_padding",
        read: |c| c.bar.padding,
        slot: |t| &mut t.size.bar_padding,
        px: true,
    },
    Moved {
        key: "bar.segments.gap",
        token: "tokens.size.bar_island_gap",
        read: |c| c.bar.segments.gap,
        slot: |t| &mut t.size.bar_island_gap,
        px: true,
    },
    Moved {
        key: "bar.segments.inset",
        token: "tokens.size.bar_island_margin",
        read: |c| c.bar.segments.inset,
        slot: |t| &mut t.size.bar_island_margin,
        px: true,
    },
    Moved {
        key: "bar.segments.padding",
        token: "tokens.size.bar_segment_padding",
        read: |c| c.bar.segments.padding,
        slot: |t| &mut t.size.bar_segment_padding,
        px: true,
    },
    Moved {
        key: "bar.floating.radius",
        token: "tokens.radius.bar_floating",
        read: |c| c.bar.floating.radius,
        slot: |t| &mut t.radius.bar_floating,
        px: true,
    },
    Moved {
        key: "bar.frame.radius",
        token: "tokens.radius.bar_frame",
        read: |c| c.bar.frame.radius,
        slot: |t| &mut t.radius.bar_frame,
        px: true,
    },
    Moved {
        key: "bar.frame.thickness",
        token: "tokens.size.bar_frame_thickness",
        read: |c| c.bar.frame.thickness,
        slot: |t| &mut t.size.bar_frame_thickness,
        px: true,
    },
    Moved {
        key: "bar.modules.tray.icon_size",
        token: "tokens.size.tray_icon",
        read: |c| c.bar.modules.tray.icon_size,
        slot: |t| &mut t.size.tray_icon,
        px: true,
    },
    Moved {
        key: "dock.icon_size",
        token: "tokens.size.dock_icon",
        read: |c| c.dock.icon_size,
        slot: |t| &mut t.size.dock_icon,
        px: true,
    },
    Moved {
        key: "launcher.width",
        token: "tokens.size.launcher_width",
        read: |c| c.launcher.width,
        slot: |t| &mut t.size.launcher_width,
        px: true,
    },
    Moved {
        key: "launcher.height",
        token: "tokens.size.launcher_height",
        read: |c| c.launcher.height,
        slot: |t| &mut t.size.launcher_height,
        px: true,
    },
    Moved {
        key: "notification.center_width",
        token: "tokens.size.notification_center_width",
        read: |c| c.notification.center_width,
        slot: |t| &mut t.size.notification_center_width,
        px: true,
    },
    Moved {
        key: "notification.center_height",
        token: "tokens.size.notification_center_height",
        read: |c| c.notification.center_height,
        slot: |t| &mut t.size.notification_center_height,
        px: true,
    },
    Moved {
        key: "notification.popup_width",
        token: "tokens.size.toast_width",
        read: |c| c.notification.popup_width,
        slot: |t| &mut t.size.toast_width,
        px: true,
    },
    Moved {
        key: "notification.popup_height",
        token: "tokens.size.notification_popup_height",
        read: |c| c.notification.popup_height,
        slot: |t| &mut t.size.notification_popup_height,
        px: true,
    },
    Moved {
        key: "bar.opacity",
        token: "tokens.surface.bar",
        read: |c| c.bar.opacity,
        slot: |t| &mut t.surface.bar,
        px: false,
    },
    Moved {
        key: "dock.opacity",
        token: "tokens.surface.dock",
        read: |c| c.dock.opacity,
        slot: |t| &mut t.surface.dock,
        px: false,
    },
    Moved {
        key: "launcher.opacity",
        token: "tokens.surface.launcher",
        read: |c| c.launcher.opacity,
        slot: |t| &mut t.surface.launcher,
        px: false,
    },
    Moved {
        key: "notification.opacity",
        token: "tokens.surface.notification",
        read: |c| c.notification.opacity,
        slot: |t| &mut t.surface.notification,
        px: false,
    },
    Moved {
        key: "osd.opacity",
        token: "tokens.surface.osd",
        read: |c| c.osd.opacity,
        slot: |t| &mut t.surface.osd,
        px: false,
    },
    Moved {
        key: "panels.opacity",
        token: "tokens.surface.panel",
        read: |c| c.panels.opacity,
        slot: |t| &mut t.surface.panel,
        px: false,
    },
];

/// The token fallback the old keys of `config` give `theme`, and one note
/// per key set: applied, or overridden by the token the theme's file sets.
pub fn fold(config: &Config, theme: &Theme) -> (TokensPartial, Vec<String>) {
    let unit = theme.tokens().grid.unit;
    let mut file = theme.token_file().clone();
    let mut fallback = TokensPartial::default();
    let mut notes = Vec::new();
    for moved in MOVED {
        let Some(value) = (moved.read)(config) else {
            continue;
        };
        let (key, token) = (moved.key, moved.token);
        if (moved.slot)(&mut file).is_some() {
            notes.push(format!(
                "`{key}` is deprecated and ignored: theme.toml sets `{token}`"
            ));
            continue;
        }
        let value = if moved.px && unit > 0. {
            value / unit
        } else {
            value
        };
        *(moved.slot)(&mut fallback) = Some(value);
        notes.push(format!(
            "`{key}` is deprecated: set `{token} = {value}` in theme.toml"
        ));
    }
    (fallback, notes)
}

/// Fold `config`'s old keys under `theme`, warning once per key.
pub fn apply(config: &Config, theme: &mut Theme) {
    let (fallback, notes) = fold(config, theme);
    for note in notes {
        tracing::warn!("config.toml: {note}");
    }
    for clamped in theme.set_token_fallback(fallback) {
        tracing::warn!("config.toml: {clamped}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(raw: &str) -> Config {
        toml::from_str(raw).expect("config parses")
    }

    #[test]
    fn an_old_key_alone_is_applied_with_a_note() {
        let mut theme = Theme::default();
        let old = config("[bar]\nsize = 40\nopacity = 0.5\n");

        let (_, notes) = fold(&old, &theme);
        apply(&old, &mut theme);

        assert_eq!(theme.tokens().size.bar_thickness, 10.0);
        assert_eq!(theme.tokens().surface.bar, Some(0.5));
        assert_eq!(
            notes,
            [
                "`bar.size` is deprecated: set `tokens.size.bar_thickness = 10` in theme.toml",
                "`bar.opacity` is deprecated: set `tokens.surface.bar = 0.5` in theme.toml",
            ]
        );
    }

    #[test]
    fn the_token_wins_over_the_old_key_with_a_note() {
        let mut theme = Theme::default();
        let mut file = TokensPartial::default();
        file.size.dock_icon = Some(12.0);
        theme.set_token_file(file);
        let old = config("[dock]\nicon_size = 40\n");

        let (_, notes) = fold(&old, &theme);
        apply(&old, &mut theme);

        assert_eq!(theme.tokens().size.dock_icon, 12.0);
        assert_eq!(
            notes,
            ["`dock.icon_size` is deprecated and ignored: theme.toml sets `tokens.size.dock_icon`"]
        );
    }

    /// Each reload folds afresh: a key removed from `config.toml` stops
    /// applying, and the fallback is never saved to `theme.toml`.
    #[test]
    fn a_reload_refolds_from_scratch() {
        let mut theme = Theme::default();
        apply(&config("[launcher]\nwidth = 800\n"), &mut theme);
        assert_eq!(theme.tokens().size.launcher_width, 200.0);
        assert!(
            ui::StoredTheme::from_theme(&theme)
                .tokens
                .size
                .launcher_width
                .is_none()
        );

        apply(&config("[launcher]\nmargin_top = 50\n"), &mut theme);
        assert_eq!(
            theme.tokens().size.launcher_width,
            ui::Tokens::default().size.launcher_width
        );
    }

    /// The old px defaults snapped to the half unit; the tray icon moves 15 → 16.
    #[test]
    fn the_moved_defaults_are_the_old_ones_on_the_grid() {
        let tokens = ui::Tokens::default();
        let unit = tokens.grid.unit;
        let snap = |px: f32| (px / (unit / 2.)).round() * unit / 2.;
        let (size, radius) = (&tokens.size, &tokens.radius);
        for (key, old, token) in [
            ("bar.size", 36., size.bar_thickness),
            ("bar.segments.gap", 8., size.bar_island_gap),
            ("bar.segments.inset", 12., size.bar_island_margin),
            ("bar.floating.radius", 12., radius.bar_floating),
            ("bar.frame.radius", 16., radius.bar_frame),
            ("bar.frame.thickness", 6., size.bar_frame_thickness),
            ("bar.modules.tray.icon_size", 15., size.tray_icon),
            ("dock.icon_size", 40., size.dock_icon),
            (
                "notification.popup_height",
                320.,
                size.notification_popup_height,
            ),
        ] {
            assert_eq!(snap(old), token * unit, "{key}");
        }
    }

    #[test]
    fn every_moved_key_reads_its_own_field() {
        let mut seen = std::collections::HashSet::new();
        for moved in MOVED {
            assert!(seen.insert(moved.token), "{} twice", moved.token);
            assert_eq!((moved.read)(&Config::default()), None, "{}", moved.key);
        }
    }
}
