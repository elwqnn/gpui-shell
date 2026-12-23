//! Status bar chrome: the edge-anchored surface and the chip each widget sits in.

mod ctx;
pub mod parts;
mod spec;

pub use ctx::{BarChipStyle, BarCtx, BarInk, BarMetrics, CellMetrics, IslandEnds, SegmentStyle};
pub use parts::{Chrome, IslandMember, Shell};
pub use spec::{BarSpec, BarStyle, island_radius};

use gpui::{
    AnyElement, App, Edges, ElementId, Hsla, IntoElement, Pixels, Point, RenderOnce, Window, div,
    point, prelude::*, px,
};

use crate::motion::{self, mix};
use crate::theme::border_width;
use crate::{ActiveTheme, Spacing, StyledExt, Surface, TextSize, Theme};

use super::surface::SurfaceChrome;

/// A screen edge: where the bar, the dock or a panel sits. Config spells it
/// in lowercase (`bar.position`, `dock.position`).
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::Display,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
pub enum BarEdge {
    /// Left edge of the screen.
    Left,
    /// Right edge of the screen.
    Right,
    /// Top edge of the screen.
    #[default]
    Top,
    /// Bottom edge of the screen.
    Bottom,
}

impl BarEdge {
    pub fn is_vertical(self) -> bool {
        matches!(self, BarEdge::Left | BarEdge::Right)
    }

    /// This edge's side of `edges`.
    pub fn of(self, edges: &mut Edges<Pixels>) -> &mut Pixels {
        match self {
            BarEdge::Top => &mut edges.top,
            BarEdge::Right => &mut edges.right,
            BarEdge::Bottom => &mut edges.bottom,
            BarEdge::Left => &mut edges.left,
        }
    }

    /// `style` offset `distance` from this edge.
    pub fn offset<S: Styled>(self, style: S, distance: Pixels) -> S {
        match self {
            BarEdge::Bottom => style.bottom(distance),
            BarEdge::Top => style.top(distance),
            BarEdge::Left => style.left(distance),
            BarEdge::Right => style.right(distance),
        }
    }

    /// Only the side away from this edge, where an attached surface's hairline runs.
    pub fn inner_side(self) -> Edges<bool> {
        Edges {
            top: self == BarEdge::Bottom,
            right: self == BarEdge::Left,
            bottom: self == BarEdge::Top,
            left: self == BarEdge::Right,
        }
    }

    /// `distance` toward this edge of the screen.
    pub fn toward(self, distance: f32) -> Point<Pixels> {
        let d = px(distance);
        match self {
            BarEdge::Top => point(px(0.), -d),
            BarEdge::Bottom => point(px(0.), d),
            BarEdge::Left => point(-d, px(0.)),
            BarEdge::Right => point(d, px(0.)),
        }
    }
}

/// How the bar meets the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarShape {
    /// Flush with the screen edge; the border is the screen-facing hairline.
    Attached,
    /// Inset from the edges; rounded and bordered all around.
    Floating { radius: Pixels },
    /// One side of a [`ScreenFrame`](super::ScreenFrame), which draws the
    /// border, so the bar draws none.
    Framed,
    /// No surface: the segments are the islands, `inset` from the screen.
    Islands,
}

impl BarShape {
    pub fn scaled(self, scale: f32) -> Self {
        match self {
            Self::Floating { radius } => Self::Floating {
                radius: radius * scale,
            },
            shape => shape,
        }
    }
}

/// Where a section sits along the bar's long axis.
#[derive(Clone, Copy)]
enum Align {
    Start,
    Center,
    End,
}

/// The bar itself: a full-bleed surface with three widget sections.
#[derive(IntoElement)]
#[must_use = "BarSurface does nothing unless rendered"]
pub struct BarSurface {
    edge: BarEdge,
    shape: BarShape,
    border: bool,
    padding: Pixels,
    inset: Pixels,
    segment_gap: Pixels,
    /// A theme other than the live one, for a miniature of another palette.
    theme: Option<Theme>,
    start: Vec<AnyElement>,
    center: Vec<AnyElement>,
    end: Vec<AnyElement>,
}

impl BarSurface {
    /// A vertical bar keeps this much between its long edges and the
    /// segments, on top of any inset, so full-width chips clear the hairline.
    pub fn vertical_edge_padding() -> Pixels {
        border_width()
    }

    pub fn new(edge: BarEdge) -> Self {
        Self {
            edge,
            shape: BarShape::Attached,
            border: false,
            padding: px(0.),
            inset: px(0.),
            segment_gap: px(0.),
            theme: None,
            start: Vec::new(),
            center: Vec::new(),
            end: Vec::new(),
        }
    }

    pub fn shape(mut self, shape: BarShape) -> Self {
        self.shape = shape;
        self
    }

    /// Draw the border the shape calls for.
    pub fn border(mut self, border: bool) -> Self {
        self.border = border;
        self
    }

    /// Padding along the long axis.
    pub fn padding(mut self, padding: Pixels) -> Self {
        self.padding = padding;
        self
    }

    /// Padding across the bar, between its long edges and the segments.
    pub fn inset(mut self, inset: Pixels) -> Self {
        self.inset = inset;
        self
    }

    /// Space between neighbouring segments in a section.
    pub fn segment_gap(mut self, gap: Pixels) -> Self {
        self.segment_gap = gap;
        self
    }

    /// Paint under `theme` rather than the live one.
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    pub fn start(mut self, widgets: impl IntoIterator<Item = AnyElement>) -> Self {
        self.start.extend(widgets);
        self
    }

    pub fn center(mut self, widgets: impl IntoIterator<Item = AnyElement>) -> Self {
        self.center.extend(widgets);
        self
    }

    pub fn end(mut self, widgets: impl IntoIterator<Item = AnyElement>) -> Self {
        self.end.extend(widgets);
        self
    }
}

impl RenderOnce for BarSurface {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = self.theme.as_ref().unwrap_or_else(|| cx.theme());
        let colors = *theme.colors();
        let vertical = self.edge.is_vertical();
        let edge = self.edge;
        let islands = self.shape == BarShape::Islands;
        // A floating bar's border runs all around; an attached one has an edge hairline.
        let chrome = SurfaceChrome::shell_for(Surface::Bar, theme);
        let chrome = match self.shape {
            BarShape::Floating { radius } => chrome.corner(radius).sides(Edges::all(self.border)),
            BarShape::Attached => chrome.corner(px(0.)).sides(if self.border {
                edge.inner_side()
            } else {
                Edges::default()
            }),
            BarShape::Framed => chrome.corner(px(0.)).no_border(),
            BarShape::Islands => chrome.corner(px(0.)).no_border().fill(None),
        };
        let root = chrome
            .paint(div())
            .size_full()
            .flex()
            .ui_font()
            .text_role(TextSize::Small)
            .text_color(colors.text);

        let root = if islands {
            root.when(vertical, |el| el.flex_col())
                .items_center()
                .map(|el| {
                    if vertical {
                        el.px(self.inset).py(self.padding)
                    } else {
                        el.px(self.padding).py(self.inset)
                    }
                })
        } else if vertical {
            root.flex_col()
                .items_center()
                .px(Self::vertical_edge_padding() + self.inset)
                .py(Spacing::Medium.pixels())
        } else {
            root.items_center().px(self.padding).py(self.inset)
        };

        let gap = self.segment_gap;
        root.child(section(vertical, islands, Align::Start, gap, self.start))
            .child(section(vertical, islands, Align::Center, gap, self.center))
            .child(section(vertical, islands, Align::End, gap, self.end))
    }
}

fn section(
    vertical: bool,
    islands: bool,
    align: Align,
    gap: Pixels,
    segments: Vec<AnyElement>,
) -> AnyElement {
    if islands {
        // Start and end share what the centre leaves, so the centre sits on the
        // screen's centre until one side outgrows its half.
        let el = div().id(align as usize).flex().items_center().gap(gap);
        let el = if vertical {
            el.flex_col().w_full()
        } else {
            el.h_full()
        };
        return el
            .map(|el| match align {
                Align::Start => el.flex_1().justify_start(),
                Align::Center => {
                    let el = el.flex_initial().justify_center().overflow_hidden();
                    if vertical { el.min_h_0() } else { el.min_w_0() }
                }
                Align::End => el.flex_1().justify_end(),
            })
            .children(segments)
            .into_any_element();
    }
    if vertical {
        // A vertical bar sizes to its widgets, so only the centre section
        // claims the leftover space; start and end stay at their content
        // height and hug their ends.
        div()
            .id(align as usize)
            .flex()
            .w_full()
            .flex_col()
            .items_center()
            .gap(gap)
            .map(|el| match align {
                Align::Start => el.justify_start(),
                Align::Center => el.flex_1().justify_center(),
                Align::End => el.justify_end(),
            })
            .children(segments)
            .into_any_element()
    } else {
        div()
            .id(align as usize)
            .flex()
            .h_full()
            .items_center()
            .flex_1()
            .gap(gap)
            .map(|el| match align {
                Align::Start => el.justify_start(),
                Align::Center => el.justify_center().overflow_hidden(),
                Align::End => el.justify_end(),
            })
            .children(segments)
            .into_any_element()
    }
}

/// One entry of a bar section: the box one or more widgets share. With no
/// fill, border or padding it is invisible, which is how an attached bar
/// lays its widgets out; a bubbles bar gives it the bar's fill and a pill
/// radius. The bar hands it an explicit thickness across the bar so what is
/// inside can be sized exactly.
#[derive(IntoElement)]
#[must_use = "BarSegment does nothing unless rendered"]
pub struct BarSegment {
    id: ElementId,
    vertical: bool,
    fill: Option<Hsla>,
    border: Option<Hsla>,
    hover: Option<Hsla>,
    shrink: bool,
    radius: Pixels,
    thickness: Option<Pixels>,
    ends: (Pixels, Pixels),
    children: Vec<AnyElement>,
}

impl BarSegment {
    pub fn new(vertical: bool) -> Self {
        Self {
            id: "bar-segment".into(),
            vertical,
            fill: None,
            border: None,
            hover: None,
            shrink: false,
            radius: px(0.),
            thickness: None,
            ends: (px(0.), px(0.)),
            children: Vec::new(),
        }
    }

    pub fn fill(mut self, fill: Option<Hsla>) -> Self {
        self.fill = fill;
        self
    }

    pub fn border(mut self, border: Option<Hsla>) -> Self {
        self.border = border;
        self
    }

    /// Keys the hover transition; siblings that hover need their own.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    pub fn hover(mut self, hover: Option<Hsla>) -> Self {
        self.hover = hover;
        self
    }

    /// Let a painted pill shrink, so a truncating label in it shows its ellipsis.
    pub fn shrink(mut self, shrink: bool) -> Self {
        self.shrink = shrink;
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// Size across the bar; `None` fills the section.
    pub fn thickness(mut self, thickness: Option<Pixels>) -> Self {
        self.thickness = thickness;
        self
    }

    /// Room inside the segment's two ends.
    pub fn padding(mut self, padding: Pixels) -> Self {
        self.ends = (padding, padding);
        self
    }

    pub fn ends(mut self, start: Pixels, end: Pixels) -> Self {
        self.ends = (start, end);
        self
    }
}

impl ParentElement for BarSegment {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for BarSegment {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (start, end) = self.ends;
        // A painted pill never shrinks, and is never shorter than it is thick.
        let min_length = self.thickness.filter(|_| self.fill.is_some());
        let segment = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .when(min_length.is_some() && !self.shrink, |el| el.flex_none())
            .map(|el| {
                if self.vertical {
                    el.flex_col()
                        .pt(start)
                        .pb(end)
                        .when_some(min_length, |el, length| el.min_h(length))
                        .map(|el| match self.thickness {
                            Some(thickness) => el.w(thickness),
                            None => el.w_full(),
                        })
                } else {
                    el.pl(start)
                        .pr(end)
                        .when_some(min_length, |el, length| el.min_w(length))
                        .map(|el| match self.thickness {
                            Some(thickness) => el.h(thickness),
                            None => el.h_full(),
                        })
                }
            })
            .rounded(self.radius)
            .when_some(self.border, |el, color| {
                el.border(border_width()).border_color(color)
            })
            .children(self.children);
        let fill = self.fill.unwrap_or_default();
        hovered_fill(segment, fill, self.hover, window, cx)
    }
}

/// `fill`, eased toward `hover` under the pointer when there is one.
fn hovered_fill(
    el: gpui::Stateful<gpui::Div>,
    fill: Hsla,
    hover: Option<Hsla>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match hover {
        Some(hover) => {
            let held = motion::pressed(hover, cx.theme().colors());
            let el = el.cursor_pointer().active(move |s| s.bg(held));
            motion::hover(el, window, cx, move |el, t| el.bg(mix(fill, hover, t)))
                .into_any_element()
        }
        None => el.bg(fill).into_any_element(),
    }
}

/// The bar's spacing grid: keyed spacing steps around the thickness a
/// segment has across it, so a bar of any size reads as one rhythm:
///
/// | name        | value                         | 36px bar |
/// |-------------|-------------------------------|----------|
/// | `unit`      | `Spacing::XXSmall`            | 2        |
/// | `breath`    | `Spacing::XSmall`             | 4        |
/// | chip        | thickness − 2 × breath        | 28       |
/// | chip ends   | 2 × breath (single), breath + unit (group), unit when the chip draws no chrome | 8 / 6 / 2 |
///
/// `breath` is the space above a chip, between two chips (one `unit` of
/// margin each) and between the first chip and the bar's end (its `unit` of
/// padding plus the chip's margin). `unit` is also the step inner corners
/// shrink by to stay concentric.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarRhythm {
    /// What a segment gets across the bar.
    pub thickness: Pixels,
    pub unit: Pixels,
    pub breath: Pixels,
}

impl BarRhythm {
    pub fn derive(thickness: Pixels) -> Self {
        Self {
            thickness,
            unit: Spacing::XXSmall.pixels(),
            breath: Spacing::XSmall.pixels(),
        }
    }

    /// Cross-axis size of a chip that breathes on both sides.
    pub fn chip(&self) -> Pixels {
        (self.thickness - self.breath * 2.).max(px(0.))
    }
}

/// The box a [`BarChip`] draws, in the bar's own axes: *main* runs along the
/// bar, *cross* across it. The bar derives one per orientation from its
/// [`BarRhythm`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChipGeometry {
    /// Padding at the chip's two ends along the bar.
    pub padding_main: Pixels,
    /// Padding between the content and the bar's long edges.
    pub padding_cross: Pixels,
    /// Fixed thickness across the bar; `None` sizes to the content.
    pub thickness: Option<Pixels>,
    pub radius: Pixels,
    /// Breathing room around the chip.
    pub margin: Pixels,
}

impl ChipGeometry {
    /// A chip on the rhythm's grid: `breath` from the bar's long edges, a
    /// `unit` of margin at each end so two chips sit `breath` apart, and
    /// content padded by a `unit` across. `grouped` chips (workspaces, tray)
    /// hold items with their own padding, so their ends are tighter.
    pub fn derive(rhythm: &BarRhythm, grouped: bool, radius: Pixels) -> Self {
        Self {
            padding_main: if grouped {
                rhythm.breath + rhythm.unit
            } else {
                rhythm.breath * 2.
            },
            padding_cross: rhythm.unit,
            thickness: Some(rhythm.chip()),
            radius,
            margin: rhythm.unit,
        }
    }

    pub fn scaled(self, scale: f32) -> Self {
        Self {
            padding_main: self.padding_main * scale,
            padding_cross: self.padding_cross * scale,
            thickness: self.thickness.map(|thickness| thickness * scale),
            radius: self.radius * scale,
            margin: self.margin * scale,
        }
    }

    /// A chip that fills its segment: the full thickness, no margin and no
    /// cross padding, so neighbours sit flush. The ends keep their padding
    /// so content still breathes along the bar.
    pub fn stretched(rhythm: &BarRhythm, grouped: bool, radius: Pixels) -> Self {
        Self {
            padding_cross: px(0.),
            thickness: Some(rhythm.thickness),
            margin: px(0.),
            ..Self::derive(rhythm, grouped, radius)
        }
    }
}

/// The pill a bar widget lives in, plus the breathing room around it. Its
/// box and colours are the bar's [`BarChipStyle`], so no caller picks them.
#[derive(IntoElement)]
#[must_use = "BarChip does nothing unless rendered"]
pub struct BarChip {
    id: ElementId,
    content: AnyElement,
    vertical: bool,
    style: BarChipStyle,
    grouped: bool,
    interactive: bool,
    pressed: bool,
}

impl BarChip {
    pub fn new(ctx: &BarCtx, content: impl IntoElement) -> Self {
        Self {
            id: "bar-chip".into(),
            content: content.into_any_element(),
            vertical: ctx.vertical,
            style: ctx.chip,
            grouped: false,
            interactive: false,
            pressed: false,
        }
    }

    /// Wider inner padding, for widgets that hold several items (workspaces,
    /// tray) rather than one icon and a value.
    pub fn grouped(mut self, grouped: bool) -> Self {
        self.grouped = grouped;
        self
    }

    /// Paints the bar's hover and press, and a pointer cursor.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Draws the press without a pointer.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    /// Keys the hover transition; siblings that hover need their own.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }
}

impl RenderOnce for BarChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let vertical = self.vertical;
        let style = self.style;
        let geometry = if self.grouped {
            style.group
        } else {
            style.single
        };

        let chip = div()
            .id(self.id)
            .map(|el| {
                if vertical {
                    el.w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .py(geometry.padding_main)
                        .px(geometry.padding_cross)
                } else {
                    el.flex()
                        .items_center()
                        .px(geometry.padding_main)
                        .py(geometry.padding_cross)
                }
            })
            .when_some(geometry.thickness, |el, thickness| {
                if vertical {
                    el.w(thickness)
                } else {
                    el.h(thickness)
                }
            })
            .justify_center()
            .rounded(geometry.radius)
            .when_some(style.border, |el, color| {
                el.border(border_width()).border_color(color)
            })
            .child(self.content);
        let hover = self.interactive.then_some(style.hover);
        let fill = if self.pressed {
            motion::pressed(style.hover, cx.theme().colors())
        } else {
            style.background
        };
        let chip = hovered_fill(chip, fill, hover, window, cx);

        if vertical {
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .py(geometry.margin)
                .child(chip)
        } else {
            div().mx(geometry.margin).my(geometry.margin).child(chip)
        }
    }
}

/// An interactive chip of an attached bar, at rest or held down, for the stories.
pub fn sample_chip(pressed: bool, cx: &App) -> BarChip {
    let spec = BarSpec {
        style: BarStyle::Attached,
        ..Default::default()
    };
    let ctx = spec.ctx(cx.theme());
    BarChip::new(&ctx, parts::value(&ctx, "14:31", ctx.ink.text))
        .id(("sample-chip", usize::from(pressed)))
        .interactive(true)
        .pressed(pressed)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Modifiers, MouseButton, Render, TestAppContext};

    use super::*;
    use crate::{ButtonCommon, ButtonLike, ButtonStyle, Clickable};

    /// A clickable island, as the bar builds one.
    struct Island;

    impl Render for Island {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(40.)).child(
                BarSegment::new(false).hover(Some(gpui::red())).child(
                    ButtonLike::new("island")
                        .style(ButtonStyle::Transparent)
                        .no_focus()
                        .on_click(|_, _, _| {})
                        .child(div().size(px(20.))),
                ),
            )
        }
    }

    #[gpui::test]
    fn a_press_on_the_button_of_an_island_tints_the_island(cx: &mut TestAppContext) {
        cx.update(|cx| crate::Theme::set(crate::Theme::default(), cx));
        let (_, cx) = cx.add_window_view(|_, _| Island);
        let held = cx.update(|_, cx| motion::pressed(gpui::red(), cx.theme().colors()));
        let shows_held = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, _| {
                window
                    .painted_quads()
                    .iter()
                    .any(|quad| quad.background == held.into())
            })
        };
        let at = point(px(20.), px(20.));
        cx.simulate_mouse_move(at, None, Modifiers::none());
        assert!(!shows_held(cx));
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        assert!(shows_held(cx));
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        assert!(!shows_held(cx));
    }

    /// The rhythm table in the docs, pinned: a 36px bar gives unit 2,
    /// breath 4 and a 28px chip, on the grid.
    #[test]
    fn rhythm_of_the_default_bar() {
        let rhythm = BarRhythm::derive(BarCtx::island());
        assert_eq!(rhythm.thickness, px(36.));
        assert_eq!((rhythm.unit, rhythm.breath), (px(2.), px(4.)));
        assert_eq!(rhythm.chip(), px(28.));
        // A bar thinner than its breath has no chip left, never a negative one.
        assert_eq!(BarRhythm::derive(px(6.)).chip(), px(0.));
    }

    #[test]
    fn chip_geometry_follows_the_rhythm() {
        let rhythm = BarRhythm::derive(px(32.));
        let single = ChipGeometry::derive(&rhythm, false, px(8.));
        assert_eq!(
            (
                single.padding_main,
                single.padding_cross,
                single.thickness,
                single.margin
            ),
            (px(8.), px(2.), Some(px(24.)), px(2.))
        );
        assert_eq!(
            ChipGeometry::derive(&rhythm, true, px(8.)).padding_main,
            px(6.)
        );

        let flush = ChipGeometry::stretched(&rhythm, false, px(0.));
        assert_eq!(flush.thickness, Some(px(32.)));
        assert_eq!((flush.margin, flush.padding_cross), (px(0.), px(0.)));
        assert_eq!(flush.padding_main, single.padding_main);
    }
}
