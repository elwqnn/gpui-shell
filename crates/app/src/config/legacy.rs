//! Size and opacity keys that left `config.toml` for `theme.toml` `[tokens]`,
//! folded under the theme's own. Remove with this file after the next release.

use std::collections::BTreeMap;
use std::sync::Mutex;

use ui::{Theme, Token, Tokens, TokensPartial};

use super::Config;

/// How a `config.toml` value becomes a token value.
#[derive(Clone, Copy, PartialEq)]
enum Unit {
    /// px to grid units.
    Px,
    /// px to whole grid units, as the bar lays itself out.
    Whole,
    /// As is.
    Raw,
}

struct Moved {
    key: &'static str,
    token: &'static str,
    slot: fn(&mut TokensPartial) -> &mut Option<f32>,
    unit: Unit,
}

/// The moved keys a `config.toml` sets, by dotted key; `None` is not a number.
pub type Old = BTreeMap<&'static str, Option<f32>>;

macro_rules! moved {
    (@unit px) => { Unit::Px };
    (@unit whole) => { Unit::Whole };
    (@unit raw) => { Unit::Raw };
    ($first:ident $(. $rest:ident)* => $family:ident . $token:ident, $unit:ident) => {
        Moved {
            key: concat!(stringify!($first) $(, ".", stringify!($rest))*),
            token: concat!("tokens.", stringify!($family), ".", stringify!($token)),
            slot: |t| &mut t.$family.$token,
            unit: moved!(@unit $unit),
        }
    };
}

/// `[frame]` comes before its `bar.frame` alias and `bar.opacity` before
/// its older `bar.background` spelling, so each wins.
const MOVED: &[Moved] = &[
    moved!(bar.size => size.bar_thickness, whole),
    moved!(bar.padding => size.bar_padding, px),
    moved!(bar.segments.gap => size.bar_island_gap, px),
    moved!(bar.segments.inset => size.bar_island_margin, px),
    moved!(bar.segments.padding => size.bar_segment_padding, px),
    moved!(bar.floating.radius => radius.bar_floating, px),
    moved!(frame.radius => radius.bar_frame, px),
    moved!(frame.thickness => size.bar_frame_thickness, px),
    moved!(frame.opacity => surface.frame, raw),
    moved!(bar.frame.radius => radius.bar_frame, px),
    moved!(bar.frame.thickness => size.bar_frame_thickness, px),
    moved!(bar.modules.tray.icon_size => icon.tray, px),
    moved!(dock.icon_size => size.dock_icon, px),
    moved!(launcher.width => size.launcher_width, px),
    moved!(launcher.height => size.launcher_height, px),
    moved!(notification.center_width => size.notification_center_width, px),
    moved!(notification.center_height => size.notification_center_height, px),
    moved!(notification.popup_width => size.toast_width, px),
    moved!(notification.popup_height => size.notification_popup_height, px),
    moved!(bar.opacity => surface.bar, raw),
    moved!(bar.background => surface.bar, raw),
    moved!(dock.opacity => surface.dock, raw),
    moved!(launcher.opacity => surface.launcher, raw),
    moved!(notification.opacity => surface.notification, raw),
    moved!(osd.opacity => surface.osd, raw),
    moved!(panels.opacity => surface.panel, raw),
];

/// The moved keys `file` sets.
pub fn read(file: &toml::Table) -> Old {
    let number = |value: &toml::Value| match value {
        toml::Value::Float(f) if !f.is_nan() => Some(*f as f32),
        toml::Value::Integer(i) => Some(*i as f32),
        _ => None,
    };
    MOVED
        .iter()
        .filter_map(|moved| {
            let mut path = moved.key.split('.');
            let first = file.get(path.next()?)?;
            let value = path.try_fold(first, |value, key| value.as_table()?.get(key))?;
            Some((moved.key, number(value)))
        })
        .collect()
}

/// The token fallback `config`'s old keys give `theme`, with a note per key set.
pub fn fold(config: &Config, theme: &Theme) -> (TokensPartial, Vec<String>) {
    let unit = theme.tokens().grid.unit;
    let mut file = theme.token_file().clone();
    let mut fallback = TokensPartial::default();
    let read = |moved: &Moved| config.legacy.get(moved.key).copied().flatten();
    for moved in MOVED {
        let Some(value) = read(moved) else {
            continue;
        };
        if (moved.slot)(&mut file).is_some() || (moved.slot)(&mut fallback).is_some() {
            continue;
        }
        let value = match moved.unit {
            Unit::Px if unit > 0. => value / unit,
            Unit::Whole if unit > 0. => (value / unit).round(),
            _ => value,
        };
        *(moved.slot)(&mut fallback) = Some(value);
    }

    // The notes give the value the shell uses: the one in range.
    let mut clamped = Vec::new();
    let mut used = Tokens::default()
        .refine(&fallback, None, "tokens", &mut clamped)
        .fill();
    let mut notes = Vec::new();
    for moved in MOVED {
        let key = moved.key;
        let Some(&value) = config.legacy.get(key) else {
            continue;
        };
        let Some(value) = value else {
            notes.push(format!(
                "`{key}` is deprecated and ignored: its value is not a number"
            ));
            continue;
        };
        let token = moved.token;
        let by = MOVED
            .iter()
            .find(|other| other.token == token && read(other).is_some())
            .map_or(key, |other| other.key);
        if (moved.slot)(&mut file).is_some() {
            notes.push(format!(
                "`{key}` is deprecated and ignored: theme.toml sets `{token}`"
            ));
        } else if by != key {
            notes.push(format!(
                "`{key}` is deprecated and ignored: `{by}` sets `{token}`"
            ));
        } else if let Some(to) = *(moved.slot)(&mut used) {
            let why = if clamped.iter().any(|c| c.key == token) {
                format!(" (`{key} = {value}` is out of range)")
            } else {
                String::new()
            };
            notes.push(format!(
                "`{key}` is deprecated: set `{token} = {to}` in theme.toml{why}"
            ));
        }
    }
    (fallback, notes)
}

/// Set in `file` each token an `old` key folds over, at its value in
/// `tokens`, so the key changes nothing if it comes back (a discard). An
/// optional token `tokens` leaves unset has no spelling and stays exposed.
pub fn pin(old: &Old, tokens: &Tokens, file: &mut TokensPartial) {
    let mut full = tokens.fill();
    for moved in MOVED.iter().filter(|moved| old.contains_key(moved.key)) {
        *(moved.slot)(file) = *(moved.slot)(&mut full);
    }
}

/// Fold `config`'s old keys under `theme`, warning each note once until the
/// set changes, so a reload of an untouched file stays quiet.
pub fn apply(config: &Config, theme: &mut Theme) {
    static WARNED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let (fallback, notes) = fold(config, theme);
    let mut warned = WARNED.lock().unwrap_or_else(|e| e.into_inner());
    for note in notes.iter().filter(|note| !warned.contains(note)) {
        tracing::warn!("config.toml: {note}");
    }
    *warned = notes;
    theme.set_token_fallback(fallback);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(raw: &str) -> Config {
        Config::parse(raw).expect("config parses")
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

    /// `bar.opacity = 0` was a see-through bar before tokens, so the hint keeps 0.
    #[test]
    fn a_zero_bar_opacity_stays_transparent() {
        let mut theme = Theme::default();
        let old = config("[bar]\nopacity = 0.0\n");

        let (_, notes) = fold(&old, &theme);
        apply(&old, &mut theme);

        assert_eq!(theme.tokens().surface.bar, Some(0.0));
        assert_eq!(theme.surface_for(ui::Surface::Bar).a, 0.0);
        assert_eq!(
            notes,
            ["`bar.opacity` is deprecated: set `tokens.surface.bar = 0` in theme.toml"]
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
        let (size, radius, icon) = (&tokens.size, &tokens.radius, &tokens.icon);
        for (key, old, token) in [
            ("bar.size", 36., size.bar_thickness),
            ("bar.segments.gap", 8., size.bar_island_gap),
            ("bar.segments.inset", 12., size.bar_island_margin),
            ("bar.floating.radius", 12., radius.bar_floating),
            ("bar.frame.radius", 16., radius.bar_frame),
            ("bar.frame.thickness", 6., size.bar_frame_thickness),
            ("bar.modules.tray.icon_size", 15., icon.tray),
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

    /// A note gives the value the shell uses: in range, in whole units for
    /// the bar, and the old frame alias yields to `[frame]`.
    #[test]
    fn the_notes_give_the_value_that_applies() {
        let old = config(
            "[bar]\nsize = 5000\nopacity = nan\n[bar.frame]\nradius = 8\n\
             [launcher]\nheight = nan\n[frame]\nradius = 12\n",
        );
        let (_, notes) = fold(&old, &Theme::default());
        assert_eq!(
            notes,
            [
                "`bar.size` is deprecated: set `tokens.size.bar_thickness = 50` in theme.toml (`bar.size = 5000` is out of range)".to_string(),
                "`frame.radius` is deprecated: set `tokens.radius.bar_frame = 3` in theme.toml".to_string(),
                "`bar.frame.radius` is deprecated and ignored: `frame.radius` sets `tokens.radius.bar_frame`".to_string(),
                "`launcher.height` is deprecated and ignored: its value is not a number".to_string(),
                "`bar.opacity` is deprecated and ignored: its value is not a number".to_string(),
            ]
        );
    }

    /// `background` was the bar opacity's name before the theme had one, and
    /// a value that is not a number no longer fails the whole file.
    #[test]
    fn the_old_spellings_still_apply() {
        let mut theme = Theme::default();
        let old = config("[bar]\nbackground = 0.8\n[bar.segments]\ngap = \"wide\"\n");

        let (_, notes) = fold(&old, &theme);
        apply(&old, &mut theme);

        assert_eq!(theme.tokens().surface.bar, Some(0.8));
        assert_eq!(
            notes,
            [
                "`bar.segments.gap` is deprecated and ignored: its value is not a number",
                "`bar.background` is deprecated: set `tokens.surface.bar = 0.8` in theme.toml",
            ]
        );
    }

    /// Only `[frame]` and `bar.opacity` have an older spelling of the same token.
    #[test]
    fn each_token_has_one_old_key() {
        let mut seen = std::collections::HashSet::new();
        for moved in MOVED {
            let alias = moved.key.starts_with("bar.frame.") || moved.key == "bar.background";
            assert!(seen.insert(moved.token) || alias, "{} twice", moved.token);
        }
    }
}
