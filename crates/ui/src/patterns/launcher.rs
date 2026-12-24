pub mod cards;
mod hero;
mod inspector;
mod widgets;

use crate::patterns::surface::well;
use crate::theme::{IconFill, border_width, dimension, inset_radius};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, EntityId, Hsla, ImageSource, IntoElement,
    ObjectFit, Pixels, RenderOnce, SharedString, Size, Window, div, img, prelude::*, px, size,
};

pub use hero::{Hero, MediaControls, theme_thumbnail};
pub use inspector::{Fact, Inspector, MenuEntry, MenuView, Related, RelatedRow, render_inspector};
pub use widgets::{WIDGET_CARDS, WidgetCard, WidgetKey, widget_row};

use super::PanelSurface;
use crate::traits::{Handler, UsizeHandler};
use crate::{
    ActiveTheme, Button, ButtonCommon, ButtonStyle, ClickHandler, Clickable, Color,
    HighlightedLabel, Icon, IconName, IconSize, IconSource, KeyBinding, Label, LabelCommon, Level,
    LevelDot, ListItem, ProgressBar, Radius, Spacing, StyledExt, Surface, TextRole, Thresholds,
    Toggleable, motion, thumbnail,
};
use motion::mix;

/// The launcher window: its tokens, shrunk to `room` (the screen less the margins).
pub fn window_size(room: Size<Pixels>) -> Size<Pixels> {
    let fit = |token: Pixels, room: Pixels| token.min(room).max(px(1.));
    Size::new(
        fit(dimension(|s| s.launcher_width), room.width),
        fit(dimension(|s| s.launcher_height), room.height),
    )
}

/// The hairline under the query row.
pub fn query_rule<S: Styled>(row: S, cx: &App) -> S {
    row.border_b(border_width())
        .border_color(cx.theme().colors().border)
}

/// The index pane, its right hairline included.
pub fn index_width() -> Pixels {
    dimension(|s| s.launcher_index_width)
}

fn index_padding() -> Pixels {
    Spacing::Medium.pixels()
}

/// The room for the list in the index pane: the border of the window, the
/// hairline and the padding take the rest.
fn list_width() -> Pixels {
    index_width() - (border_width() + index_padding()) * 2.
}

pub fn row_height() -> Pixels {
    dimension(|s| s.control_xlarge)
}

/// The cells in a row of the grid.
pub const GRID_COLUMNS: usize = 2;

/// The token is the largest width: a row of cells always fits the list.
fn cell_width() -> Pixels {
    let gaps = cell_gap() * (GRID_COLUMNS - 1) as f32;
    let room = ((list_width() - gaps) / GRID_COLUMNS as f32).floor();
    dimension(|s| s.launcher_cell_width).min(room).max(px(0.))
}

/// The largest part of the window for the wide grid.
const WIDE_SHARE: f32 = 0.6;

/// The cells in a row of the wide grid. `width` is that of the window, see [`window_size`].
pub fn wide_columns(width: Pixels) -> usize {
    let room = width * WIDE_SHARE - index_width();
    let step = (cell_width() + cell_gap()).as_f32().max(1.);
    GRID_COLUMNS + (room.as_f32() / step).max(0.) as usize
}

/// The index pane with room for a row of `columns` cells.
fn pane_width(columns: usize) -> Pixels {
    let more = columns.saturating_sub(GRID_COLUMNS) as f32;
    index_width() + (cell_width() + cell_gap()) * more
}

pub fn cell_height() -> Pixels {
    dimension(|s| s.launcher_cell_height)
}

pub fn cell_gap() -> Pixels {
    dimension(|s| s.launcher_cell_gap)
}

fn thumb_height() -> Pixels {
    dimension(|s| s.launcher_thumb_height)
}

pub type ElementBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone, Default)]
pub enum Lead {
    #[default]
    None,
    Icon(IconSource),
    Glyph(IconName, Option<Color>),
    Image(ImageSource),
    Thumbnail {
        path: PathBuf,
        mtime: Option<SystemTime>,
        owner: EntityId,
    },
    Swatch(Hsla),
    Picture(ElementBuilder),
}

impl Lead {
    pub fn glyph(icon: IconName) -> Self {
        Lead::Glyph(icon, None)
    }

    pub fn picture(build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Lead::Picture(Rc::new(build))
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Lead::None)
    }
}

impl From<IconName> for Lead {
    fn from(icon: IconName) -> Self {
        let name: &'static str = icon.into();
        if name.starts_with("glyph_") {
            Lead::glyph(icon)
        } else {
            Lead::Icon(icon.into())
        }
    }
}

impl From<IconSource> for Lead {
    fn from(icon: IconSource) -> Self {
        Lead::Icon(icon)
    }
}

pub fn render_lead(
    lead: &Lead,
    selected: bool,
    tint: Option<Color>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let ink = tint.unwrap_or(if selected {
        Color::Default
    } else {
        Color::Muted
    });
    let slot = div()
        .flex_none()
        .size(IconSize::Large.pixels())
        .flex()
        .items_center()
        .justify_center();
    match lead {
        Lead::None => slot.into_any_element(),
        Lead::Icon(source) => slot
            .child(Icon::new(source.clone()).size(IconSize::Large).color(ink))
            .into_any_element(),
        Lead::Glyph(icon, color) => slot
            .child(
                Icon::new(*icon)
                    .size(IconSize::Medium)
                    .color(color.unwrap_or(ink)),
            )
            .into_any_element(),
        Lead::Swatch(color) => slot
            .child(
                div()
                    .size(IconSize::Medium.pixels())
                    .rounded(Radius::Small.pixels())
                    .bg(*color),
            )
            .into_any_element(),
        _ => slot
            .child(render_picture(
                lead,
                size(IconSize::Large.pixels(), IconSize::Large.pixels()),
                Radius::Small.pixels(),
                window,
                cx,
            ))
            .into_any_element(),
    }
}

fn half(icon: Icon) -> Div {
    div().size(IconFill::Picture.relative()).child(icon)
}

/// A clip does not round corners, so images take the radius themselves.
fn fitted(image: Option<impl Into<ImageSource>>, radius: Pixels, fit: ObjectFit) -> Div {
    // In a block, gpui takes the height of an image from its ratio: a tall one
    // hangs out of its slot.
    div().size_full().flex().children(image.map(|image| {
        img(image)
            .size_full()
            .rounded(radius)
            .object_fit(fit)
            .debug_selector(|| "picture".into())
    }))
}

/// A cover fills its square, as in the media panel; other pictures show whole.
fn render_cover(
    lead: &Lead,
    slot: Size<Pixels>,
    radius: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match lead {
        Lead::Image(source) => {
            let image = thumbnail::scaled(source.clone(), slot);
            fitted(Some(image), radius, ObjectFit::Cover).into_any_element()
        }
        lead => render_picture(lead, slot, radius, window, cx),
    }
}

pub fn render_picture(
    lead: &Lead,
    slot: Size<Pixels>,
    radius: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match lead {
        Lead::None => div().into_any_element(),
        Lead::Icon(source) => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(half(Icon::new(source.clone()).size(IconSize::Fill)))
            .into_any_element(),
        Lead::Glyph(icon, color) => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(half(
                Icon::new(*icon)
                    .size(IconSize::Fill)
                    .color(color.unwrap_or(Color::Muted)),
            ))
            .into_any_element(),
        Lead::Image(source) => {
            let image = thumbnail::scaled(source.clone(), slot);
            fitted(Some(image), radius, ObjectFit::Contain).into_any_element()
        }
        Lead::Thumbnail { path, mtime, owner } => {
            let image =
                thumbnail::cached_image(path, *mtime, slot, *owner, window.scale_factor(), cx);
            fitted(image, radius, ObjectFit::Cover).into_any_element()
        }
        Lead::Swatch(color) => div()
            .size_full()
            .rounded(radius)
            .bg(*color)
            .into_any_element(),
        Lead::Picture(build) => build(window, cx),
    }
}

#[derive(Clone, Default)]
pub struct Meta {
    pub text: Option<SharedString>,
    pub dot: Option<Level>,
    pub meter: Option<f32>,
    pub accent: bool,
}

impl Meta {
    pub fn text(text: impl Into<SharedString>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    /// The accent word of the chosen entry of a picker; empty otherwise.
    pub fn chosen(on: bool, word: impl Into<SharedString>) -> Self {
        if on {
            Self::text(word).accent()
        } else {
            Self::default()
        }
    }

    /// When a history entry was last seen ("3 min"); empty if never.
    pub fn since(at: impl Into<Option<SystemTime>>) -> Self {
        at.into()
            .map_or_else(Self::default, |at| Self::text(crate::format::relative(at)))
    }

    pub fn dot(mut self, level: Level) -> Self {
        self.dot = Some(level);
        self
    }

    pub fn meter(mut self, level: f32) -> Self {
        self.meter = Some(level);
        self
    }

    pub fn accent(mut self) -> Self {
        self.accent = true;
        self
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.dot.is_none() && self.meter.is_none()
    }

    /// `id` keys the meter's spring.
    pub fn render(&self, id: ElementId, selected: bool) -> AnyElement {
        let color = if self.accent {
            Color::Accent
        } else if selected {
            Color::Default
        } else {
            Color::Muted
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(Spacing::XSmall.pixels())
            .children(self.dot.map(LevelDot))
            .children(self.meter.map(|level| {
                ProgressBar::meter(level.clamp(0., 1.) * 100., 100., &Thresholds::METER).id(id)
            }))
            .children(
                self.text
                    .clone()
                    .map(|text| Label::new(text).size(TextRole::DataSm).color(color)),
            )
            .into_any_element()
    }
}

#[derive(IntoElement)]
#[must_use = "IndexRow does nothing unless rendered"]
pub struct IndexRow {
    id: ElementId,
    lead: Lead,
    title: SharedString,
    highlights: Vec<usize>,
    detail: Option<SharedString>,
    detail_highlights: Vec<usize>,
    meta: Meta,
    selected: bool,
    level: Option<Level>,
    flush: bool,
    on_click: Option<ClickHandler>,
}

impl IndexRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            lead: Lead::None,
            title: title.into(),
            highlights: Vec::new(),
            detail: None,
            detail_highlights: Vec::new(),
            meta: Meta::default(),
            selected: false,
            level: None,
            flush: false,
            on_click: None,
        }
    }

    pub fn lead(mut self, lead: Lead) -> Self {
        self.lead = lead;
        self
    }

    pub fn highlights(mut self, highlights: Vec<usize>) -> Self {
        self.highlights = highlights;
        self
    }

    pub fn detail(mut self, detail: Option<SharedString>) -> Self {
        self.detail = detail;
        self
    }

    pub fn detail_highlights(mut self, highlights: Vec<usize>) -> Self {
        self.detail_highlights = highlights;
        self
    }

    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = meta;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Tints the title and lead, `Level::Error` for a destructive action.
    pub fn level(mut self, level: Level) -> Self {
        self.level = Some(level);
        self
    }

    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IndexRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tint = self.level.map(Color::Level);
        let lead = (!self.lead.is_none())
            .then(|| render_lead(&self.lead, self.selected, tint, window, cx));
        let title = div().max_w_full().flex_shrink_0().min_w_0().child(
            HighlightedLabel::new(self.title, self.highlights)
                .size(TextRole::Body)
                .color(tint.unwrap_or_default())
                .truncate(),
        );
        let detail_highlights = self.detail_highlights;
        let detail = self.detail.map(|detail| {
            div().min_w_0().child(
                HighlightedLabel::new(detail, detail_highlights)
                    .size(TextRole::Body)
                    .color(Color::Muted)
                    .truncate(),
            )
        });
        let meta = (!self.meta.is_empty()).then(|| {
            self.meta
                .render((self.id.clone(), "meter").into(), self.selected)
        });
        let mut row = ListItem::new(self.id)
            .instant()
            .toggle_state(self.selected)
            .children([title.into_any_element()])
            .children(detail.map(IntoElement::into_any_element));
        if self.flush {
            row = row.flush();
        }
        if let Some(lead) = lead {
            row = row.start_slot(lead);
        }
        if let Some(meta) = meta {
            row = row.end_slot(meta);
        }
        if let Some(handler) = self.on_click {
            row = row.on_click(move |event, window, cx| handler(event, window, cx));
        }
        div().h(row_height()).flex_none().w_full().child(row)
    }
}

#[derive(IntoElement)]
#[must_use = "ThumbCell does nothing unless rendered"]
pub struct ThumbCell {
    id: ElementId,
    picture: Lead,
    name: SharedString,
    meta: Option<SharedString>,
    accent: bool,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl ThumbCell {
    pub fn new(id: impl Into<ElementId>, picture: Lead, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            picture,
            name: name.into(),
            meta: None,
            accent: false,
            selected: false,
            on_click: None,
        }
    }

    pub fn meta(mut self, meta: Option<SharedString>, accent: bool) -> Self {
        self.meta = meta;
        self.accent = accent;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ThumbCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ring_width = if self.selected {
            border_width() * 2.
        } else {
            border_width()
        };
        let picture = render_picture(
            &self.picture,
            size(cell_width(), thumb_height()),
            inset_radius(Radius::Large.pixels(), ring_width),
            window,
            cx,
        );
        let colors = *cx.theme().colors();
        let meta_color = if self.accent || self.selected {
            Color::Accent
        } else {
            Color::Muted
        };
        let selected = self.selected;
        let cell = div()
            .id(self.id)
            .w(cell_width())
            .h(cell_height())
            .flex_none()
            .flex()
            .flex_col()
            .gap(Spacing::XSmall.pixels())
            .cursor_pointer()
            .when_some(self.on_click, |el, handler| {
                el.on_click(move |event, window, cx| handler(event, window, cx))
            });
        let caption = div()
            .w_full()
            .flex()
            .items_center()
            .gap(Spacing::Medium.pixels())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(self.name).size(TextRole::Tag).truncate()),
            )
            .children(
                self.meta
                    .map(|meta| Label::new(meta).size(TextRole::DataSm).color(meta_color)),
            );
        let thumb = well(div(), cx)
            .w(cell_width())
            .h(thumb_height())
            .flex_none()
            .overflow_hidden()
            .border(ring_width)
            .child(picture);
        motion::hover(cell, window, cx, move |cell, hovered| {
            let ring = if selected {
                colors.accent
            } else {
                mix(colors.border, colors.border_focused, hovered)
            };
            cell.child(thumb.border_color(ring)).child(caption)
        })
    }
}

#[derive(IntoElement)]
#[must_use = "ScopeChip does nothing unless rendered"]
pub struct ScopeChip {
    module: Option<(IconName, SharedString)>,
}

impl ScopeChip {
    pub fn module(glyph: IconName, name: impl Into<SharedString>) -> Self {
        Self {
            module: Some((glyph, name.into())),
        }
    }

    pub fn none() -> Self {
        Self { module: None }
    }
}

impl RenderOnce for ScopeChip {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let chip = div()
            .flex_none()
            .h(dimension(|s| s.control_large))
            .flex()
            .items_center()
            .rounded(Radius::Large.pixels());
        // Keyed by the scope, so it enters again each time the scope changes.
        let key = self
            .module
            .as_ref()
            .map_or(SharedString::from("none"), |(_, name)| name.clone());
        let chip = match self.module {
            Some((glyph, name)) => chip
                .gap(Spacing::Medium.pixels())
                .pl(Spacing::Medium.pixels())
                .pr(Spacing::Large.pixels())
                .bg(colors.elevated_surface_background)
                .child(Icon::new(glyph).size(IconSize::Medium).color(Color::Accent))
                .child(Label::new(name).size(TextRole::Action)),
            None => chip
                .w(dimension(|s| s.control_large))
                .justify_center()
                .border(border_width())
                .border_color(colors.border)
                .child(
                    Icon::new(IconName::GlyphRing)
                        .size(IconSize::Medium)
                        .color(Color::Muted),
                ),
        };
        motion::enter(
            chip,
            (ElementId::from("launcher-scope"), key),
            motion::Enter::Fade,
        )
    }
}

#[derive(IntoElement)]
#[must_use = "Facets does nothing unless rendered"]
pub struct Facets {
    items: Vec<(SharedString, SharedString)>,
    selected: usize,
    on_select: Option<UsizeHandler>,
}

impl Facets {
    pub fn new(items: Vec<(SharedString, SharedString)>, selected: usize) -> Self {
        Self {
            items,
            selected,
            on_select: None,
        }
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Facets {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let on_select = self.on_select;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(Spacing::XXSmall.pixels())
            .p(Spacing::XXSmall.pixels())
            .map(|facets| well(facets, cx))
            .children(
                self.items
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (label, count))| {
                        let selected = ix == self.selected;
                        let on_select = on_select.clone();
                        let facet = div()
                            .id(("facet", ix))
                            .h(dimension(|s| s.control_small))
                            .px(Spacing::Large.pixels())
                            .flex()
                            .items_center()
                            .gap(Spacing::XSmall.pixels())
                            .rounded(inset_radius(
                                Radius::Large.pixels(),
                                Spacing::XXSmall.pixels(),
                            ))
                            .cursor_pointer()
                            .when_some(on_select, |el, on_select| {
                                el.on_click(move |_, window, cx| on_select(ix, window, cx))
                            });
                        motion::hover_toggle(facet, selected, window, cx, move |el, hovered, t| {
                            let rest = mix(
                                gpui::transparent_black(),
                                colors.elevated_surface_background,
                                t,
                            );
                            let ink = |from, to| Color::Custom(mix(from, to, t));
                            el.bg(mix(rest, mix(colors.ghost_element_hover, rest, t), hovered))
                                .child(
                                    Label::new(label)
                                        .size(TextRole::Tag)
                                        .color(ink(colors.text_muted, colors.text)),
                                )
                                .child(
                                    Label::new(count)
                                        .size(TextRole::DataSm)
                                        .color(ink(colors.text_placeholder, colors.text_accent)),
                                )
                        })
                    }),
            )
    }
}

pub fn scope_count(text: impl Into<SharedString>) -> AnyElement {
    Label::new(text)
        .size(TextRole::DataSm)
        .color(Color::Muted)
        .into_any_element()
}

pub struct ActionHint {
    pub label: SharedString,
    pub keys: SharedString,
    pub on_click: Option<Handler>,
}

impl ActionHint {
    pub fn new(label: impl Into<SharedString>, keys: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            keys: keys.into(),
            on_click: None,
        }
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

#[derive(IntoElement, Default)]
#[must_use = "ActionBar does nothing unless rendered"]
pub struct ActionBar {
    crumbs: Vec<SharedString>,
    secondary: Vec<ActionHint>,
    primary: Option<ActionHint>,
    on_back: Option<Handler>,
}

impl ActionBar {
    pub fn new(crumbs: Vec<SharedString>) -> Self {
        Self {
            crumbs,
            ..Self::default()
        }
    }

    pub fn secondary(mut self, hint: ActionHint) -> Self {
        self.secondary.push(hint);
        self
    }

    pub fn primary(mut self, hint: ActionHint) -> Self {
        self.primary = Some(hint);
        self
    }

    pub fn on_back(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_back = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ActionBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let last = self.crumbs.len().saturating_sub(1);
        let crumbs = self.crumbs.into_iter().enumerate().flat_map(|(ix, crumb)| {
            let separator = (ix > 0).then(|| div().child(" › "));
            let crumb = div()
                .when(ix == last, |el| el.text_color(colors.text))
                .child(crumb);
            separator.into_iter().chain([crumb])
        });
        let on_back = self.on_back;
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(Spacing::XLarge.pixels())
            .pl(Spacing::Large.pixels())
            .pr(Spacing::Medium.pixels())
            .child(
                div()
                    .id("launcher-back")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(Spacing::Medium.pixels())
                    .when_some(on_back, |el, on_back| {
                        el.cursor_pointer()
                            .on_click(move |_, window, cx| on_back(window, cx))
                    })
                    .child(KeyBinding::new(["esc"]))
                    .child(
                        div()
                            .flex()
                            .text_role(TextRole::Tag)
                            .text_color(colors.text_muted)
                            .children(crumbs),
                    ),
            )
            .child(div().flex_1())
            .children(self.secondary.into_iter().enumerate().map(|(ix, hint)| {
                div()
                    .id(("launcher-hint", ix))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(Spacing::Medium.pixels())
                    .when_some(hint.on_click, |el, handler| {
                        el.cursor_pointer()
                            .on_click(move |_, window, cx| handler(window, cx))
                    })
                    .child(
                        Label::new(hint.label)
                            .size(TextRole::Body)
                            .color(Color::Muted),
                    )
                    .child(KeyBinding::new([hint.keys]))
            }))
            .children(self.primary.map(|hint| {
                let handler = hint.on_click;
                Button::new("launcher-primary", hint.label)
                    .style(ButtonStyle::Filled)
                    .end_icon(IconName::CornerDownLeft)
                    .when_some(handler, |button, handler| {
                        button.on_click(move |_, window, cx| handler(window, cx))
                    })
            }))
    }
}

#[derive(IntoElement)]
#[must_use = "LauncherFrame does nothing unless rendered"]
pub struct LauncherFrame {
    scope: ScopeChip,
    query: AnyElement,
    trailing: Option<AnyElement>,
    widgets: Option<AnyElement>,
    index: Option<AnyElement>,
    columns: usize,
    inspector: Option<AnyElement>,
    act: Option<ActionBar>,
}

impl LauncherFrame {
    pub fn new(scope: ScopeChip, query: impl IntoElement) -> Self {
        Self {
            scope,
            query: query.into_any_element(),
            trailing: None,
            widgets: None,
            index: None,
            columns: GRID_COLUMNS,
            inspector: None,
            act: None,
        }
    }

    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// A row between the query and the body, see [`widget_row`]. It takes room from
    /// the inspector: set [`Inspector::under_widgets`] too.
    pub fn widgets(mut self, widgets: impl IntoElement) -> Self {
        self.widgets = Some(widgets.into_any_element());
        self
    }

    pub fn index(mut self, index: impl IntoElement) -> Self {
        self.index = Some(index.into_any_element());
        self
    }

    /// The cells in a row of the index. More than [`GRID_COLUMNS`] take room from
    /// the inspector: set [`Inspector::beside`] too.
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns;
        self
    }

    pub fn inspector(mut self, inspector: impl IntoElement) -> Self {
        self.inspector = Some(inspector.into_any_element());
        self
    }

    pub fn act(mut self, act: ActionBar) -> Self {
        self.act = Some(act);
        self
    }
}

impl RenderOnce for LauncherFrame {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let border = colors.border;
        let row = |height: Pixels| {
            query_rule(div(), cx)
                .w_full()
                .h(height)
                .flex_none()
                .pl(Spacing::Large.pixels())
                .pr(Spacing::XLarge.pixels())
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .panel_surface_for(Surface::Launcher, cx)
            .text_color(colors.text)
            .child(
                row(dimension(|s| s.launcher_query_height))
                    .flex()
                    .items_center()
                    .gap(Spacing::Large.pixels())
                    .child(self.scope)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_role(TextRole::Query)
                            .child(self.query),
                    )
                    .children(self.trailing),
            )
            .children(self.widgets.map(|widgets| {
                row(dimension(|s| s.launcher_widgets_height))
                    .debug_selector(|| "launcher-widgets".into())
                    .p(Spacing::Large.pixels())
                    .child(widgets)
            }))
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .w(pane_width(self.columns) - border_width())
                            .h_full()
                            .flex_none()
                            .p(index_padding())
                            .border_r(border_width())
                            .border_color(border)
                            .overflow_hidden()
                            .children(self.index),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .children(self.inspector),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(dimension(|s| s.launcher_act_height))
                    .flex_none()
                    .border_t(border_width())
                    .border_color(border)
                    .children(self.act),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn a_picture_of_any_ratio_stays_in_its_slot(cx: &mut gpui::TestAppContext) {
        let cx = cx.add_empty_window();
        let slot = size(px(112.), px(112.));
        for (width, height) in [(112, 224), (224, 112), (30, 30)] {
            let frame = image::Frame::new(image::RgbaImage::new(width, height));
            let lead = Lead::Image(std::sync::Arc::new(gpui::RenderImage::new(vec![frame])).into());
            for render in [render_picture, render_cover] {
                cx.draw(gpui::Point::default(), slot, |window, cx| {
                    div()
                        .size(slot.width)
                        .child(render(&lead, slot, px(0.), window, cx))
                });
                let bounds = cx.debug_bounds("picture").unwrap();
                assert_eq!(
                    bounds,
                    gpui::Bounds::from_corners(
                        Default::default(),
                        gpui::point(slot.width, slot.height)
                    )
                );
            }
        }
    }

    #[test]
    fn the_window_keeps_the_shell_defaults() {
        let room = |w: f32, h: f32| size(px(w), px(h));
        assert_eq!(window_size(room(1920., 1080.)), room(1100., 720.));
        assert_eq!(window_size(room(800., 600.)), room(800., 600.));
        assert_eq!(window_size(room(-5., 0.)), room(1., 1.));
    }
}
