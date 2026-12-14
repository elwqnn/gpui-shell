//! What the section previews share beyond `ui::patterns::preview`: the
//! clickable zones along a screen's edges or in its corners that move a thing there.

use std::rc::Rc;

use gpui::{App, Div, Pixels, SharedString, div, prelude::*, px};
use serde::Serialize;
use strum::IntoEnumIterator;
use ui::patterns::preview::{SCREEN_WIDTH, unit};
use ui::{ActiveTheme, Fade, Opacity};

use super::schema::{ConfigPath, to_value};

/// How far in from an edge a click still means "that edge".
const EDGE_HIT: f32 = 22.;
/// Corner zones are squarer and a little bigger, so a corner is easy to hit.
const CORNER_HIT: f32 = 36.;

/// `value` config px as preview px against the real primary display, for a
/// preview where true proportions matter more than legibility.
pub fn scale_to_display(value: f32, lo: f32, hi: f32, cx: &App) -> Pixels {
    let display_width = Some(f32::from(crate::state::display_extent(None, cx).width))
        .filter(|width| *width > 0.)
        .unwrap_or(1920.);
    px(value * SCREEN_WIDTH / display_width).clamp(unit() * lo, unit() * hi)
}

/// Where a hit zone sits on the screen.
#[derive(Clone, Copy)]
pub enum Zone {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Zone {
    fn name(self) -> &'static str {
        match self {
            Zone::Left => "left",
            Zone::Right => "right",
            Zone::Top => "top",
            Zone::Bottom => "bottom",
            Zone::TopLeft => "top-left",
            Zone::TopRight => "top-right",
            Zone::BottomLeft => "bottom-left",
            Zone::BottomRight => "bottom-right",
        }
    }

    fn place<E: Styled>(self, zone: E) -> E {
        let edge = px(EDGE_HIT);
        let corner = px(CORNER_HIT);
        match self {
            Zone::Left => zone.top_0().bottom_0().left_0().w(edge),
            Zone::Right => zone.top_0().bottom_0().right_0().w(edge),
            Zone::Top => zone.left_0().right_0().top_0().h(edge),
            Zone::Bottom => zone.left_0().right_0().bottom_0().h(edge),
            Zone::TopLeft => zone.top_0().left_0().size(corner),
            Zone::TopRight => zone.top_0().right_0().size(corner),
            Zone::BottomLeft => zone.bottom_0().left_0().size(corner),
            Zone::BottomRight => zone.bottom_0().right_0().size(corner),
        }
    }
}

/// One clickable zone per value of a position enum, laid over `screen`.
/// Only a zone that is not the current value lights up on hover.
pub fn hit_zones<P>(
    mut screen: Div,
    id: &str,
    current: P,
    zone: fn(P) -> Zone,
    set: impl Fn(P, &mut App) + 'static,
    cx: &App,
) -> Div
where
    P: IntoEnumIterator + Copy + PartialEq + 'static,
{
    let colors = cx.theme().colors();
    let set = Rc::new(set);
    for position in P::iter() {
        let set = set.clone();
        let zone = zone(position);
        let hit = div()
            .id(SharedString::from(format!("{id}-{}", zone.name())))
            .absolute()
            .cursor_pointer()
            .map(|hit| zone.place(hit))
            .when(position != current, |hit| {
                hit.hover(move |s| s.bg(colors.accent.fade(Opacity::Faint)))
            })
            .on_click(move |_, _, cx| set(position, cx));
        screen = screen.child(hit);
    }
    screen
}

/// Set one field of the section from a click on the preview, recording it
/// under `key` the way the field's own editor would.
pub fn set_field<S, V>(
    path: &ConfigPath<S>,
    key: &'static str,
    value: V,
    set: fn(&mut S, V),
    cx: &mut App,
) where
    S: Clone + 'static,
    V: Serialize,
{
    let mut section = path.read(cx).clone();
    let toml = to_value(&value);
    set(&mut section, value);
    path.set_raw(path.keys_for(key), toml, section, cx);
}
