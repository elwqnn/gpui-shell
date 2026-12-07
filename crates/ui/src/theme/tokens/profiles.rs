//! The built-in profiles: named value sets the launcher and the workbench
//! apply whole. Nothing reads a profile's name; applying one writes values.

use super::model::{SpacingTokens, Tokens, spring};

/// The `[bar]` keys a profile sets; the app maps them onto its bar config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarLook {
    /// `style = "attached"`; otherwise `"bubbles"`, one island per entry.
    pub attached: bool,
    pub show_border: bool,
    /// `widget_background` and `widget_border`; `None` leaves them, since
    /// islands draw no chips.
    pub chips: Option<bool>,
    pub widget_stretch: bool,
}

/// A named value set: every token and the bar's look keys.
#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub name: &'static str,
    pub description: &'static str,
    /// The full token set it writes.
    pub tokens: fn() -> Tokens,
    pub bar: BarLook,
}

const ISLANDS: BarLook = BarLook {
    attached: false,
    show_border: true,
    chips: None,
    widget_stretch: false,
};

static PROFILES: [Profile; 6] = [
    Profile {
        name: "Floating",
        description: "Floating islands, one per entry: the stock look",
        tokens: Tokens::default,
        bar: ISLANDS,
    },
    Profile {
        name: "Blocky",
        description: "Square corners, attached bar, flush full-height segments",
        tokens: blocky,
        bar: BarLook {
            attached: true,
            show_border: false,
            chips: Some(false),
            widget_stretch: true,
        },
    },
    Profile {
        name: "Compact",
        description: "Denser: every gap a step smaller, smaller controls and text",
        tokens: compact,
        bar: ISLANDS,
    },
    Profile {
        name: "Comfortable",
        description: "Roomier: every gap a step larger, larger controls and text",
        tokens: comfortable,
        bar: ISLANDS,
    },
    Profile {
        name: "Sharp",
        description: "Crisp small corners and quick motion without overshoot",
        tokens: sharp,
        bar: ISLANDS,
    },
    Profile {
        name: "Calm",
        description: "Only hovers and fades move, gently; nothing slides or pops",
        tokens: calm,
        bar: ISLANDS,
    },
];

/// Every built-in profile; the first is the defaults.
pub fn profiles() -> &'static [Profile] {
    &PROFILES
}

fn blocky() -> Tokens {
    let mut t = Tokens::default();
    t.radius.scale = 0.0;
    t.size.bar_padding = Some(0.0);
    t
}

/// `steps` units for xxsmall up to xxxlarge.
fn spacing(steps: [f32; 7]) -> SpacingTokens {
    let [xxsmall, xsmall, medium, large, xlarge, xxlarge, xxxlarge] = steps;
    SpacingTokens {
        xxsmall,
        xsmall,
        medium,
        large,
        xlarge,
        xxlarge,
        xxxlarge,
    }
}

fn compact() -> Tokens {
    // Each step takes the one below's value; the smallest two share a half unit.
    let mut t = Tokens {
        spacing: spacing([0.5, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0]),
        ..Tokens::default()
    };
    t.text.base_size = 12.0;
    let s = &mut t.size;
    (s.bar_thickness, s.bar_island_margin, s.bar_island_gap) = (8.0, 2.0, 1.0);
    (s.launcher_query_height, s.launcher_act_height) = (12.0, 10.0);
    (s.control_xsmall, s.control_small, s.control_medium) = (4.0, 5.0, 6.0);
    (s.control_large, s.control_xlarge) = (7.0, 8.0);
    s.dock_icon = 9.0;
    t
}

fn comfortable() -> Tokens {
    // Each step takes the one above's value.
    let mut t = Tokens {
        spacing: spacing([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0]),
        ..Tokens::default()
    };
    t.text.base_size = 14.0;
    let s = &mut t.size;
    (s.bar_thickness, s.bar_island_margin, s.bar_island_gap) = (10.0, 4.0, 3.0);
    (s.launcher_query_height, s.launcher_act_height) = (16.0, 12.0);
    (s.control_xsmall, s.control_small, s.control_medium) = (6.0, 7.0, 8.0);
    (s.control_large, s.control_xlarge) = (9.0, 10.0);
    s.dock_icon = 12.0;
    t
}

fn sharp() -> Tokens {
    let mut t = Tokens::default();
    // Steps in units rather than a lower scale, so corners stay on the grid.
    let r = &mut t.radius;
    (r.xsmall, r.small, r.large, r.xlarge, r.xxlarge) = (0.5, 0.5, 1.0, 1.0, 2.0);
    (r.nested_floor, r.surface, r.bar_floating, r.bar_frame) = (1.0, 2.0, 1.0, 2.0);
    let m = &mut t.motion;
    (m.fast_ms, m.normal_ms, m.slow_ms, m.stagger_ms) = (90.0, 140.0, 200.0, 10.0);
    m.snappy = spring(150.0, 0.0);
    m.smooth = spring(220.0, 0.0);
    m.bouncy = spring(220.0, 0.0);
    t
}

fn calm() -> Tokens {
    let mut t = Tokens::default();
    let m = &mut t.motion;
    (m.fast_ms, m.normal_ms, m.slow_ms) = (160.0, 220.0, 300.0);
    m.snappy = spring(240.0, 0.0);
    m.smooth = spring(300.0, 0.0);
    m.bouncy = spring(300.0, 0.0);
    let s = &mut m.transitions;
    (s.toggle, s.value, s.enter, s.cascade, s.bounce) = (false, false, false, false, false);
    t
}
