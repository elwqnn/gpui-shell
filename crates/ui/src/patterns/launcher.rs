//! Launcher chrome: the scope, inspect and act zones, the index rows and cells,
//! and the inspector. State and keys stay in the app.

mod hero;
mod inspector;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, EntityId, Hsla, ImageSource, IntoElement, ObjectFit,
    Pixels, RenderOnce, SharedString, Size, Window, div, img, prelude::*, px, size,
};

pub use hero::{BarCorners, Hero, MediaControls, mini_bar, theme_thumbnail};
pub use inspector::{Fact, Inspector, MenuEntry, MenuView, Related, RelatedRow, render_inspector};

use super::{panel_fill, surface_radius};
use crate::{
    ActiveTheme, Button, ButtonCommon, ButtonStyle, ClickHandler, Clickable, Color,
    HighlightedLabel, Icon, IconName, IconSize, IconSource, Indicator, KeyBinding, Label,
    LabelCommon, ListItem, ProgressBar, StyledExt, TextRole, Toggleable, radius_px, thumbnail,
};

pub const LAUNCHER_WIDTH: f32 = 880.;
pub const LAUNCHER_HEIGHT: f32 = 576.;
/// The index pane, its right hairline included.
pub const INDEX_WIDTH: Pixels = px(320.);
pub const ROW_HEIGHT: Pixels = px(36.);
pub const CELL_WIDTH: Pixels = px(148.);
pub const CELL_HEIGHT: Pixels = px(106.);
pub const CELL_GAP: Pixels = px(8.);
const THUMB_HEIGHT: Pixels = px(84.);

/// Builds an element from the live state when the launcher draws it.
pub type ElementBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
pub type RowHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The 20 px slot at the start of a row, or the picture of a cell or hero.
#[derive(Clone, Default)]
pub enum Lead {
    #[default]
    None,
    /// A lucide icon, at 20.
    Icon(IconSource),
    /// A curved glyph at 14, in `color` or the row's ink.
    Glyph(IconName, Option<Color>),
    /// An image drawn as it is, such as an app icon or a cover.
    Image(ImageSource),
    /// A large image drawn through the shared thumbnail cache; `owner` is
    /// notified when it lands.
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

/// The 20 px lead of a row; base04, base05 on the selected row.
pub fn render_lead(lead: &Lead, selected: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let ink = if selected {
        Color::Default
    } else {
        Color::Muted
    };
    let slot = div()
        .flex_none()
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center();
    match lead {
        Lead::None => slot.into_any_element(),
        Lead::Icon(source) => slot
            .child(
                Icon::new(source.clone())
                    .size(IconSize::design(20.))
                    .color(ink),
            )
            .into_any_element(),
        Lead::Glyph(icon, color) => slot
            .child(
                Icon::new(*icon)
                    .size(IconSize::design(14.))
                    .color(color.unwrap_or(ink)),
            )
            .into_any_element(),
        Lead::Swatch(color) => slot
            .child(div().size(px(14.)).rounded(radius_px(3.)).bg(*color))
            .into_any_element(),
        _ => slot
            .child(render_picture(
                lead,
                size(px(20.), px(20.)),
                radius_px(4.),
                window,
                cx,
            ))
            .into_any_element(),
    }
}

/// `lead` filling a box of `slot`, its images cut to `radius`: a clip
/// does not round corners.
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
            .child(Icon::new(source.clone()).size(IconSize::Exact(f32::from(slot.height) * 0.5)))
            .into_any_element(),
        Lead::Glyph(icon, color) => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Icon::new(*icon)
                    .size(IconSize::Exact(f32::from(slot.height) * 0.5))
                    .color(color.unwrap_or(Color::Muted)),
            )
            .into_any_element(),
        Lead::Image(source) => img(source.clone())
            .size_full()
            .rounded(radius)
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        Lead::Thumbnail { path, mtime, owner } => {
            let image =
                thumbnail::cached_image(path, *mtime, slot, *owner, window.scale_factor(), cx);
            div()
                .size_full()
                .children(image.map(|image| {
                    img(image)
                        .size_full()
                        .rounded(radius)
                        .object_fit(ObjectFit::Cover)
                }))
                .into_any_element()
        }
        Lead::Swatch(color) => div()
            .size_full()
            .rounded(radius)
            .bg(*color)
            .into_any_element(),
        Lead::Picture(build) => build(window, cx),
    }
}

/// The trailing data of a row: a status dot, a meter, then mono text.
#[derive(Clone, Default)]
pub struct Meta {
    pub text: Option<SharedString>,
    pub dot: Option<Color>,
    /// From 0 to 1.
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

    pub fn dot(mut self, color: Color) -> Self {
        self.dot = Some(color);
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

    pub fn render(&self, selected: bool) -> AnyElement {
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
            .gap(px(6.))
            .children(self.dot.map(|dot| Indicator::dot().color(dot)))
            .children(
                self.meter
                    .map(|level| ProgressBar::meter(level.clamp(0., 1.) * 100., 100.)),
            )
            .children(
                self.text
                    .clone()
                    .map(|text| Label::new(text).role(TextRole::DataSm).color(color)),
            )
            .into_any_element()
    }
}

/// One line of the index or of an inspector list: lead, title, a muted
/// detail, then the meta.
#[derive(IntoElement)]
#[must_use = "IndexRow does nothing unless rendered"]
pub struct IndexRow {
    id: ElementId,
    lead: Lead,
    title: SharedString,
    highlights: Vec<usize>,
    detail: Option<SharedString>,
    meta: Meta,
    selected: bool,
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
            meta: Meta::default(),
            selected: false,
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

    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = meta;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// No side padding: an inspector list, aligned with the facts.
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
        let lead =
            (!self.lead.is_none()).then(|| render_lead(&self.lead, self.selected, window, cx));
        let title = div().max_w_full().flex_shrink_0().min_w_0().child(
            HighlightedLabel::new(self.title, self.highlights)
                .role(TextRole::Body)
                .truncate(),
        );
        let detail = self.detail.map(|detail| {
            div().min_w_0().child(
                Label::new(detail)
                    .role(TextRole::Body)
                    .color(Color::Muted)
                    .truncate(),
            )
        });
        let meta = (!self.meta.is_empty()).then(|| self.meta.render(self.selected));
        let mut row = ListItem::new(self.id)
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
        div().h(ROW_HEIGHT).flex_none().w_full().child(row)
    }
}

/// A 148 px cell of the two-column grid: the picture, its name and meta.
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

    /// `accent` draws it in base0A, as for the current item.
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
        let ring = if self.selected { 2. } else { 1. };
        let picture = render_picture(
            &self.picture,
            size(CELL_WIDTH, THUMB_HEIGHT),
            radius_px(8. - ring),
            window,
            cx,
        );
        let colors = *cx.theme().colors();
        let meta_color = if self.accent || self.selected {
            Color::Accent
        } else {
            Color::Muted
        };
        div()
            .id(self.id)
            .w(CELL_WIDTH)
            .h(CELL_HEIGHT)
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .cursor_pointer()
            .when_some(self.on_click, |el, handler| {
                el.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(
                div()
                    .w(CELL_WIDTH)
                    .h(THUMB_HEIGHT)
                    .flex_none()
                    .rounded(radius_px(8.))
                    .overflow_hidden()
                    .bg(colors.background)
                    .map(|el| {
                        if self.selected {
                            el.border_2().border_color(colors.accent)
                        } else {
                            el.border_1().border_color(colors.border)
                        }
                    })
                    .child(picture),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Label::new(self.name).role(TextRole::Tag).truncate()),
                    )
                    .children(
                        self.meta
                            .map(|meta| Label::new(meta).role(TextRole::DataSm).color(meta_color)),
                    ),
            )
    }
}

/// The scope chip left of the query: the module glyph and name, or an
/// outline ring with no scope.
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
            .h(px(32.))
            .flex()
            .items_center()
            .rounded(radius_px(8.));
        match self.module {
            Some((glyph, name)) => chip
                .gap(px(8.))
                .pl(px(8.))
                .pr(px(12.))
                .bg(colors.elevated_surface_background)
                .child(
                    Icon::new(glyph)
                        .size(IconSize::design(16.))
                        .color(Color::Accent),
                )
                .child(Label::new(name).role(TextRole::Action)),
            None => chip
                .w(px(32.))
                .justify_center()
                .border_1()
                .border_color(colors.border)
                .child(
                    Icon::new(IconName::GlyphRing)
                        .size(IconSize::design(14.))
                        .color(Color::Muted),
                ),
        }
    }
}

/// The module facets: a segmented control on a base00 well.
#[derive(IntoElement)]
#[must_use = "Facets does nothing unless rendered"]
pub struct Facets {
    items: Vec<(SharedString, SharedString)>,
    selected: usize,
    on_select: Option<RowHandler>,
}

impl Facets {
    /// `items` are `(label, count)`.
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let on_select = self.on_select;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .p(px(2.))
            .rounded(radius_px(8.))
            .bg(colors.background)
            .children(
                self.items
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (label, count))| {
                        let selected = ix == self.selected;
                        let on_select = on_select.clone();
                        div()
                            .id(("facet", ix))
                            .h(px(24.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(radius_px(6.))
                            .cursor_pointer()
                            .when(selected, |el| el.bg(colors.elevated_surface_background))
                            .child(Label::new(label).role(TextRole::Tag).color(if selected {
                                Color::Default
                            } else {
                                Color::Muted
                            }))
                            .child(Label::new(count).role(TextRole::DataSm).color(if selected {
                                Color::Accent
                            } else {
                                Color::Placeholder
                            }))
                            .when_some(on_select, |el, on_select| {
                                el.on_click(move |_, window, cx| on_select(ix, window, cx))
                            })
                    }),
            )
    }
}

/// The result count right of the query.
pub fn scope_count(text: impl Into<SharedString>) -> AnyElement {
    Label::new(text)
        .role(TextRole::DataSm)
        .color(Color::Muted)
        .into_any_element()
}

/// One secondary action of the act zone: its name and its keys.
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

/// The act zone: esc and the breadcrumb, the secondary actions, then the
/// primary button.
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

    /// The filled button; its keys are always enter.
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
            .gap(px(16.))
            .pl(px(12.))
            .pr(px(8.))
            .child(
                div()
                    .id("launcher-back")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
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
                    .gap(px(6.))
                    .when_some(hint.on_click, |el, handler| {
                        el.cursor_pointer()
                            .on_click(move |_, window, cx| handler(window, cx))
                    })
                    .child(
                        Label::new(hint.label)
                            .role(TextRole::Body)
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

/// The launcher surface: scope row (56), inspect zone (476: index 320 and
/// inspector), act zone (44).
#[derive(IntoElement)]
#[must_use = "LauncherFrame does nothing unless rendered"]
pub struct LauncherFrame {
    scope: ScopeChip,
    query: AnyElement,
    trailing: Option<AnyElement>,
    index: Option<AnyElement>,
    inspector: Option<AnyElement>,
    act: Option<ActionBar>,
    background: Option<Hsla>,
}

impl LauncherFrame {
    pub fn new(scope: ScopeChip, query: impl IntoElement) -> Self {
        Self {
            scope,
            query: query.into_any_element(),
            trailing: None,
            index: None,
            inspector: None,
            act: None,
            background: None,
        }
    }

    /// Surface fill in place of the theme's, e.g. at a configured opacity.
    pub fn background(mut self, background: Hsla) -> Self {
        self.background = Some(background);
        self
    }

    /// Right of the query: the facets or the result count.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    pub fn index(mut self, index: impl IntoElement) -> Self {
        self.index = Some(index.into_any_element());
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
        let background = self.background.unwrap_or_else(|| panel_fill(None, cx));
        let colors = cx.theme().colors();
        let border = colors.border;

        div()
            .size_full()
            .flex()
            .flex_col()
            .ui_font()
            .overflow_hidden()
            .bg(background)
            .border_1()
            .border_color(border)
            .rounded(surface_radius())
            .text_color(colors.text)
            .child(
                div()
                    .w_full()
                    .h(px(55.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .pl(px(12.))
                    .pr(px(16.))
                    .border_b_1()
                    .border_color(border)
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
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .w(INDEX_WIDTH - px(1.))
                            .h_full()
                            .flex_none()
                            .pl(px(8.))
                            .pr(px(6.))
                            .py(px(8.))
                            .border_r_1()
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
                    .h(px(43.))
                    .flex_none()
                    .border_t_1()
                    .border_color(border)
                    .children(self.act),
            )
    }
}
