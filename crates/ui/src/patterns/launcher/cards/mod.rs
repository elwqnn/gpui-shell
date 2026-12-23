//! The looks of the builtin cards, and the parts that they share.

mod calendar;
mod clock;
mod commits;
mod focus;
mod weather;

pub use calendar::CalendarCard;
pub use clock::ClockCard;
pub use commits::{CommitDay, CommitsCard, commit_weeks};
pub use focus::{FOCUS_ROUNDS, FocusCard, FocusRun};
pub use weather::{Sky, WeatherCard, WeatherHour, weather_hours};

use std::rc::Rc;

use gpui::{
    App, Div, ElementId, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString,
    Size, StyleRefinement, Styled, Window, div, prelude::*, px, size,
};

use super::{WIDGET_CARDS, WidgetKey};
use crate::components::focus::named;
use crate::patterns::surface::{card_radius, surface_gap};
use crate::theme::{border_width, inset_radius};
use crate::traits::Handler;
use crate::{
    ActiveTheme, Color, Icon, IconName, IconSize, Label, LabelCommon, Spacing, TextRole, h_flex,
};

/// A card under this width takes its compact form.
const COMPACT_UNDER: Pixels = px(300.);
/// From the outer edge of the card, its border included.
const PADDING: Pixels = px(16.);
const PADDING_COMPACT: Pixels = px(12.);
const PLATE_COMPACT: Pixels = px(72.);

/// The narrowest card that holds each compact form.
const NARROWEST: Pixels = px(245.);

/// The form that a card takes for its width.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CardFace {
    pub compact: bool,
}

/// The width of each of `count` cards in a launcher window of `window_width`.
fn card_width(window_width: Pixels, count: usize) -> Pixels {
    let count = count as f32;
    let row = window_width - (border_width() + Spacing::Large.pixels()) * 2.;
    (row - surface_gap() * (count - 1.)) / count
}

/// The form of `count` cards in a launcher window of `window_width`.
pub fn card_face(window_width: Pixels, count: usize) -> CardFace {
    CardFace {
        compact: card_width(window_width, count.max(1)) < COMPACT_UNDER,
    }
}

/// How many cards a launcher window of `window_width` has room for.
pub fn cards_that_fit(window_width: Pixels) -> usize {
    let fits = |count: &usize| card_width(window_width, *count) >= NARROWEST;
    (2..=WIDGET_CARDS).rev().find(fits).unwrap_or(1)
}

/// The whole card with the padding of `face`, its children centred in the
/// height and spread over the width.
pub fn card_body(face: CardFace) -> Div {
    let padding = if face.compact {
        PADDING_COMPACT
    } else {
        PADDING
    };
    h_flex()
        .size_full()
        .justify_between()
        .px(padding - border_width())
}

/// The radius of a corner that touches the corner of the card: the card clips
/// its content to a rectangle.
pub fn edge_radius() -> Pixels {
    inset_radius(card_radius(), border_width())
}

/// The plate at the left edge: a square of the height of the card, narrower
/// when compact. Its child is in the centre.
pub fn plate(face: CardFace, color: Hsla) -> Div {
    let radius = edge_radius();
    h_flex()
        .relative()
        .flex_none()
        .h_full()
        .map(|el| match face.compact {
            true => el.w(PLATE_COMPACT - border_width()),
            false => el.aspect_square(),
        })
        .justify_center()
        .overflow_hidden()
        .rounded_l(radius)
        .bg(color)
}

pub fn capsule(size: Size<Pixels>, color: Hsla) -> Div {
    div()
        .flex_none()
        .w(size.width)
        .h(size.height)
        .rounded_full()
        .bg(color)
}

/// A [`capsule`] that is empty, with a line of the width `line`.
pub fn capsule_outline(size: Size<Pixels>, line: Pixels, color: Hsla) -> Div {
    div()
        .flex_none()
        .w(size.width)
        .h(size.height)
        .rounded_full()
        .border(line)
        .border_color(color)
}

pub fn dot(side: Pixels, color: Hsla) -> Div {
    capsule(size(side, side), color)
}

pub fn ring(side: Pixels, line: Pixels, color: Hsla) -> Div {
    capsule_outline(size(side, side), line, color)
}

/// `side` is the side of the whole icon: a shape can have room around it.
pub fn glyph(name: IconName, side: Pixels, color: Hsla) -> Div {
    div().flex_none().size(side).child(
        Icon::new(name)
            .size(IconSize::Fill)
            .color(Color::Custom(color)),
    )
}

/// One line of text, cut where its row has no more room.
pub fn line(text: impl Into<SharedString>, role: TextRole, color: Hsla) -> Div {
    div().min_w_0().child(
        Label::new(text)
            .size(role)
            .color(Color::Custom(color))
            .single_line()
            .truncate(),
    )
}

/// A press of a card. It takes the style and the children of the card, and
/// adds the hover and the digit.
#[derive(IntoElement)]
#[must_use = "CardButton does nothing unless rendered"]
pub struct CardButton {
    base: Div,
    id: ElementId,
    label: SharedString,
    digit: Option<usize>,
    at_edge: bool,
    on_click: Handler,
}

impl CardButton {
    /// `label` is for assistive tools. `digit` shows while Ctrl is down.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        digit: Option<usize>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            base: div(),
            id: id.into(),
            label: label.into(),
            digit,
            at_edge: false,
            on_click: Rc::new(on_click),
        }
    }

    /// The button touches the edge of the card, which would cut its digit.
    pub fn at_edge(mut self) -> Self {
        self.at_edge = true;
        self
    }
}

impl Styled for CardButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for CardButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.base.extend(elements);
    }
}

impl RenderOnce for CardButton {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        const GROUP: &str = "card-button";
        let hover = cx.theme().colors().ghost_element_hover;
        let selector = format!("{GROUP}-{}", self.label);
        // Over the children, because a plate would hide a fill under it.
        let mut wash = div().absolute().inset_0();
        wash.style().corner_radii = self.base.style().corner_radii.clone();
        let on_click = self.on_click;
        named(self.base.id(self.id), Role::Button, Some(self.label))
            .debug_selector(|| selector)
            .group(GROUP)
            .relative()
            .cursor_pointer()
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(wash.group_hover(GROUP, move |el| el.bg(hover)))
            .children(self.digit.map(|digit| match self.at_edge {
                true => WidgetKey::new(digit).inside(),
                false => WidgetKey::new(digit),
            }))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{AnyElement, Bounds, Context, Modifiers, Render, TestAppContext, VisualTestContext};

    use super::*;
    use crate::patterns::WidgetCard;
    use crate::patterns::calendar::{CalendarDay, WEEK, WEEKS};

    struct Stage<F>(Pixels, F);

    impl<F: Fn() -> AnyElement + 'static> Render for Stage<F> {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .w(self.0)
                .h(px(111.))
                .child(WidgetCard::ready((self.1)()))
        }
    }

    fn stage(
        width: f32,
        cx: &mut TestAppContext,
        card: impl Fn() -> AnyElement + 'static,
    ) -> &mut VisualTestContext {
        cx.update(|cx| crate::Theme::set(crate::Theme::default(), cx));
        let (_, cx) = cx.add_window_view(|window, cx| {
            window.set_rem_size(cx.theme().font_size());
            Stage(px(width), card)
        });
        cx
    }

    /// The parts are inside the card, from left to right with no overlap.
    fn fits(cx: &mut VisualTestContext, parts: [&'static str; 2]) {
        let card = cx.debug_bounds("widget-card").unwrap();
        let [left, right] = parts.map(|part| -> Bounds<Pixels> { cx.debug_bounds(part).unwrap() });
        assert!(left.right() < right.left(), "{left:?} {right:?}");
        for part in [left, right] {
            assert!(part.is_contained_within(&card), "{part:?} {card:?}");
            let off = part.center().y - card.center().y;
            assert!(off.abs() <= px(1.), "{part:?} is not in the centre");
        }
    }

    const WIDTHS: [(f32, bool); 3] = [(352., false), (262., true), (245., true)];

    #[gpui::test]
    fn the_clock_fits_its_card(cx: &mut TestAppContext) {
        for (width, compact) in WIDTHS {
            let cx = stage(width, cx, move || {
                let clock = ClockCard {
                    face: CardFace { compact },
                    hour: 14,
                    minute: 32,
                    weekday: "WED".into(),
                    day: 23,
                    month: "DEC".into(),
                };
                clock.into_any_element()
            });
            fits(cx, ["clock-matrix", "clock-date"]);
            let matrix = cx.debug_bounds("clock-matrix").unwrap().size;
            let expected = if compact { (198., 54.) } else { (272., 74.) };
            assert_eq!(matrix, size(px(expected.0), px(expected.1)));
        }
    }

    #[gpui::test]
    fn six_weeks_fit_the_calendar(cx: &mut TestAppContext) {
        for (width, compact) in WIDTHS {
            let cx = stage(width, cx, move || {
                let days = (0..WEEKS * WEEK).map(|ix| CalendarDay {
                    day: 1,
                    in_month: (6..37).contains(&ix),
                    today: ix == 30,
                });
                let calendar = CalendarCard {
                    face: CardFace { compact },
                    day: 25,
                    weekday: "Wednesday".into(),
                    detail: "September, week 53".into(),
                    days: days.collect(),
                };
                calendar.into_any_element()
            });
            fits(cx, ["calendar-date", "calendar-month"]);
        }
    }

    #[gpui::test]
    fn the_longest_weather_fits_its_card(cx: &mut TestAppContext) {
        for (width, compact) in WIDTHS {
            let face = CardFace { compact };
            for (temperature, title, detail) in [
                (Some("-12°"), "Partly cloudy", "Feels like -19°"),
                (Some("--°"), "No connection", "Updated 11:40"),
                (None, "City not found", "Set it in the settings"),
            ] {
                let card = move || {
                    let hours = (0..weather_hours(face)).map(|ix| WeatherHour {
                        sky: Sky::Rain,
                        time: format!("{}:00", 18 + ix).into(),
                    });
                    let button = CardButton::new(0, "Set up", Some(1), |_, _| {});
                    let weather = WeatherCard {
                        face,
                        sky: Sky::Rain,
                        temperature: temperature.map(Into::into),
                        title: title.into(),
                        detail: detail.into(),
                        hours: hours.collect(),
                        set_up: temperature.is_none().then_some(button),
                    };
                    weather.into_any_element()
                };
                let cx = stage(width, cx, card);
                fits(cx, ["weather-sky", "weather-facts"]);
            }
        }
    }

    #[gpui::test]
    fn the_focus_fits_its_card(cx: &mut TestAppContext) {
        for (width, compact) in WIDTHS {
            for running in [true, false] {
                let card = move || {
                    let texts: &[&str] = match (running, compact) {
                        (true, _) => &["", ""],
                        (_, true) => &["15", "25", "50"],
                        (_, false) => &["15 min", "25 min", "50 min"],
                    };
                    let buttons = texts.iter().enumerate().map(|(ix, text)| {
                        let button = CardButton::new(ix, "Press", Some(ix + 1), |_, _| {});
                        (SharedString::from(*text), button)
                    });
                    let focus = FocusCard {
                        face: CardFace { compact },
                        run: running.then(|| FocusRun {
                            time: "50:00".into(),
                            rounds: 3,
                            minutes: 50,
                            spent: 0.,
                            paused: false,
                        }),
                        buttons: buttons.collect(),
                    };
                    focus.into_any_element()
                };
                let whole = stage(1000., cx, card).debug_bounds("focus-title");
                let cx = stage(width, cx, card);
                let card = cx.debug_bounds("widget-card").unwrap();
                let part = |cx: &mut VisualTestContext, part| cx.debug_bounds(part).unwrap();
                assert!(part(cx, "focus").is_contained_within(&card));
                assert!(part(cx, "focus-capsules").right() < card.right());
                let title = part(cx, "focus-title");
                assert_eq!(title.size.width, whole.unwrap().size.width);
                assert!(title.right() < part(cx, "focus-buttons").left());
            }
        }
    }

    #[gpui::test]
    fn the_commits_fit_their_card(cx: &mut TestAppContext) {
        for (width, compact) in WIDTHS {
            let face = CardFace { compact };
            for (total, title, detail) in [
                (Some("999"), "commits", "this week"),
                (None, "No repository", "Set it in the settings"),
            ] {
                let card = move || {
                    let weeks = commit_weeks(face, total.is_none());
                    let commits = CommitsCard {
                        face,
                        total: total.map(Into::into),
                        title: title.into(),
                        detail: detail.into(),
                        weeks: vec![[CommitDay::Commits(9); 7]; weeks],
                        set_up: None,
                    };
                    commits.into_any_element()
                };
                let cx = stage(width, cx, card);
                fits(cx, ["commits-week", "commits-weeks"]);
            }
        }
    }

    #[gpui::test]
    fn a_button_takes_a_click_and_keeps_its_digit_in_the_card(cx: &mut TestAppContext) {
        let clicks = Rc::new(Cell::new(0));
        let count = clicks.clone();
        let cx = stage(262., cx, move || {
            let count = count.clone();
            CardButton::new(0, "Fill", Some(3), move |_, _| count.set(count.get() + 1))
                .at_edge()
                .size_full()
                .into_any_element()
        });
        let button = cx.debug_bounds("card-button-Fill").unwrap();
        let digit = cx.debug_bounds("widget-key-3").unwrap();
        assert!(digit.is_contained_within(&button), "{digit:?} {button:?}");
        cx.simulate_click(button.center(), Modifiers::none());
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn a_narrow_launcher_shows_fewer_cards() {
        for (window, count) in [(1100., 4), (800., 3), (560., 2), (500., 1), (1., 1)] {
            assert_eq!(cards_that_fit(px(window)), count, "{window} px");
        }
    }

    #[test]
    fn a_card_under_300_px_is_compact() {
        for (window, count, compact) in [
            (1100., 1, false),
            (1100., 3, false),
            (1100., 4, true),
            (941., 3, true),
            (942., 3, false),
            (500., 1, false),
            (500., 2, true),
            (1., 4, true),
        ] {
            let face = card_face(px(window), count);
            assert_eq!(face, CardFace { compact }, "{window} px, {count} cards");
        }
    }
}
