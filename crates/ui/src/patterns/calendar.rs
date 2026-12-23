//! The calendar panel: one month. The app fills it from the date, the stories
//! from fixtures.

use gpui::{
    App, IntoElement, ParentElement, RenderOnce, ScrollHandle, SharedString, Window, prelude::*,
};

use super::control_center::icon_button;
use super::surface::{PanelFrame, card, surface_gap, surface_padding};
use crate::traits::Handler;
use crate::{
    ActiveTheme, ButtonSize, Color, IconName, Label, LabelCommon, PanelHeader, Radius, Spacing,
    TextRole, dimension, h_flex,
};

pub const WEEK: usize = 7;
/// Every month fits in six weeks, so the panel keeps its height.
pub const WEEKS: usize = 6;

fn cell() -> gpui::Pixels {
    dimension(|s| s.control_large)
}

/// The calendar window: as wide as a week, and the height its content fits
/// under, close to it because a vertical bar centres the panel by this height.
pub fn panel_size() -> gpui::Size<gpui::Pixels> {
    let gap = Spacing::XXSmall.pixels();
    let padding = surface_padding() * 4.;
    gpui::size(
        cell() * WEEK as f32 + gap * (WEEK - 1) as f32 + padding,
        // The title, the week days and the weeks; the second gap is spare.
        cell() * (WEEKS + 2) as f32 + gap * WEEKS as f32 + surface_gap() * 2. + padding,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarDay {
    pub day: u32,
    /// False for a day of the month before or after.
    pub in_month: bool,
    pub today: bool,
}

#[derive(IntoElement)]
pub struct Calendar {
    pub scroll: ScrollHandle,
    pub title: SharedString,
    pub week_days: Vec<SharedString>,
    /// [`WEEKS`] weeks, from the first day of the week.
    pub days: Vec<CalendarDay>,
    pub on_previous: Option<Handler>,
    pub on_next: Option<Handler>,
}

impl RenderOnce for Calendar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let square = || h_flex().flex_none().size(cell()).justify_center();
        let row = || h_flex().w_full().justify_between();

        let names =
            row().children(self.week_days.into_iter().map(|name| {
                square().child(Label::new(name).size(TextRole::Tag).color(Color::Muted))
            }));
        let weeks = self.days.chunks(WEEK).map(|week| {
            row().children(week.iter().map(|day| {
                let ink = match day {
                    CalendarDay { today: true, .. } => Color::Custom(colors.background),
                    CalendarDay { in_month: true, .. } => Color::Default,
                    _ => Color::Disabled,
                };
                square()
                    .rounded(Radius::Large.pixels())
                    .when(day.today, |this| this.bg(colors.accent))
                    .child(
                        Label::new(day.day.to_string())
                            .size(TextRole::DataMd)
                            .color(ink),
                    )
            }))
        });

        let arrow = |id: &'static str, icon, tooltip: &'static str, handler| {
            icon_button(id, icon, tooltip, ButtonSize::Default, handler)
        };
        PanelFrame::new(&self.scroll)
            .child(
                PanelHeader::new(self.title)
                    .child(arrow(
                        "calendar-previous",
                        IconName::ChevronLeft,
                        "Previous month",
                        self.on_previous,
                    ))
                    .child(arrow(
                        "calendar-next",
                        IconName::ChevronRight,
                        "Next month",
                        self.on_next,
                    )),
            )
            .child(
                card(cx)
                    .gap(Spacing::XXSmall.pixels())
                    .child(names)
                    .children(weeks),
            )
    }
}
