//! The row of cards at the home of the launcher: the builtin cards, and the
//! Svelte cards of the extensions.

use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, CursorStyle, Div, FontWeight, Hsla, ImageSource, Keystroke,
    Modifiers, ObjectFit, Pixels, Role, SharedString, StyleRefinement, Subscription, div, img,
    prelude::*, px, relative, size, svg,
};
use services::widgets::{
    Align, Card as State, Display, Element, FlexDirection, FlexWrap, Justify, Kind, Length,
    Position, Show, Style, TextAlign, WhiteSpace, Widget,
};
use services::{ManagedService, WidgetsCommand, WidgetsState};
use ui::media::{image_source, is_http};
use ui::patterns::cards::{CardButton, card_face, cards_that_fit};
use ui::patterns::{WIDGET_CARDS, WidgetCard, WidgetKey, widget_row};
use ui::thumbnail::{has_extension, scaled};
use ui::{ActiveTheme, IconName, IconSize, Level, Radius, TextSize, Theme, dimension, parse_color};

use super::Launcher;
use super::action::{Action, Outcome};
use super::cards::{CardHandle, CardKind, EXTENSIONS, REGISTRY};
use super::modules::extension;
use crate::config::Config;
use crate::state::{AppState, watch};

const CLICK_KEYS: usize = 9;
/// The digit row of AZERTY without Shift, as gpui names it.
const AZERTY: [&str; CLICK_KEYS] = [
    "&", "eacute", "\"", "'", "(", "-", "egrave", "_", "ccedilla",
];

type Click = Rc<dyn Fn(u64)>;

/// One card of the row.
enum Place {
    /// `None` until the home shows.
    Builtin(&'static CardKind, Option<Rc<dyn CardHandle>>),
    Extension(Widget, SharedString),
}

impl Place {
    fn is(&self, other: &Place) -> bool {
        match (self, other) {
            (Place::Builtin(a, _), Place::Builtin(b, _)) => a.meta.id == b.meta.id,
            (Place::Extension(a, _), Place::Extension(b, _)) => a.id == b.id,
            _ => false,
        }
    }
}

/// The cards that `show` names, each one time.
fn places(show: &[String], extensions: Vec<(Widget, SharedString)>) -> Vec<Place> {
    let extension =
        |(widget, name): &(Widget, SharedString)| Place::Extension(widget.clone(), name.clone());
    let folder = |name: &str| name.strip_prefix(extension::ID).map(String::from);
    let mut places: Vec<Place> = Vec::new();
    for name in show {
        let found: Vec<Place> = if name == EXTENSIONS {
            let named: Vec<String> = show.iter().filter_map(|name| folder(name)).collect();
            let rest = extensions.iter().filter(|(w, _)| !named.contains(&w.id));
            rest.map(extension).collect()
        } else {
            let place = match folder(name) {
                Some(id) => extensions.iter().find(|(w, _)| w.id == id).map(extension),
                None => REGISTRY
                    .iter()
                    .find(|kind| kind.meta.id == name)
                    .map(|kind| Place::Builtin(kind, None)),
            };
            if place.is_none() {
                tracing::warn!("Unknown launcher card: {name}");
            }
            place.into_iter().collect()
        };
        for place in found {
            if !places.iter().any(|other| other.is(&place)) {
                places.push(place);
            }
        }
    }
    places.truncate(WIDGET_CARDS);
    places
}

/// The service that runs the cards of the extensions, from [`Widgets::start`]
/// to the release of the launcher.
struct Host {
    cards: Vec<State>,
    show: Rc<dyn Fn(Option<Show>)>,
    click: Click,
    _subscriptions: [Subscription; 2],
}

impl Host {
    fn new(
        cards: Vec<State>,
        show: Rc<dyn Fn(Option<Show>)>,
        click: Click,
        cx: &mut Context<Launcher>,
    ) -> Self {
        let hide = show.clone();
        Self {
            cards,
            show,
            click,
            _subscriptions: [
                cx.on_release(move |_, _| hide(None)),
                cx.observe_global::<Theme>(|this, cx| {
                    if let Some(widgets) = this.widgets.as_ref().filter(|w| w.started) {
                        widgets.send(cx);
                    }
                }),
            ],
        }
    }
}

/// The row of cards.
pub(super) struct Widgets {
    places: Vec<Place>,
    /// `None` with no card of an extension.
    host: Option<Host>,
    started: bool,
}

impl Widgets {
    /// `None` with no card to show.
    pub fn open(cx: &mut Context<Launcher>) -> Option<Self> {
        let show = &Config::global(cx).launcher.cards.show;
        let mut places = places(show, extension::widgets(cx));
        let extensions = |place: &Place| matches!(place, Place::Extension(..));
        let mut host = None;
        if places.iter().any(extensions) {
            let service = AppState::widgets(cx).clone();
            if service.lifecycle().is_stopped() {
                // Its mode is `off`.
                places.retain(|place| !extensions(place));
            } else {
                let clicks = service.clone();
                watch(cx, service.subscribe(), |this, state: WidgetsState, cx| {
                    if let Some(host) = this.widgets.as_mut().and_then(|w| w.host.as_mut()) {
                        host.cards = state.cards;
                        cx.notify();
                    }
                });
                let cards = service.get().cards;
                let show = move |show| service.show(show);
                let click = move |id| clicks.dispatch(WidgetsCommand::Click(id));
                host = Some(Host::new(cards, Rc::new(show), Rc::new(click), cx));
            }
        }
        (!places.is_empty()).then_some(Self {
            places,
            host,
            started: false,
        })
    }

    /// The home shows in a window of the width `window`. A launcher that opens
    /// in a module builds no card and needs no host.
    pub fn start(&mut self, window: Pixels, cx: &mut Context<Launcher>) {
        if self.started {
            return;
        }
        self.started = true;
        self.places.truncate(cards_that_fit(window));
        let extensions = |place: &Place| matches!(place, Place::Extension(..));
        self.host = self
            .host
            .take()
            .filter(|_| self.places.iter().any(extensions));
        for place in &mut self.places {
            if let Place::Builtin(kind, card) = place {
                *card = Some((kind.build)(cx));
            }
        }
        self.send(cx);
    }

    fn send(&self, cx: &App) {
        let Some(host) = &self.host else {
            return;
        };
        let widgets = self.places.iter().filter_map(|place| match place {
            Place::Extension(widget, _) => Some(widget.clone()),
            Place::Builtin(..) => None,
        });
        (host.show)(Some(Show {
            widgets: widgets.collect(),
            theme: theme(cx),
        }));
    }

    /// What the host has of the card `widget`.
    fn state(&self, widget: &Widget) -> Option<&State> {
        let cards = &self.host.as_ref()?.cards;
        cards.iter().find(|card| card.id == widget.id)
    }

    /// The presses of a card, in the order of their digits.
    fn presses(&self, place: &Place, cx: &App) -> Vec<Action> {
        match (place, &self.host) {
            (Place::Builtin(_, Some(card)), _) => card.actions(cx),
            (Place::Extension(widget, _), Some(host)) => {
                let press = |id| {
                    let click = host.click.clone();
                    Action::new("Click", move |_, _| {
                        click(id);
                        Outcome::Stay
                    })
                };
                let state = self.state(widget).into_iter();
                state.flat_map(clicks).map(press).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The press of `keystroke` on the keyboard `layout`.
    pub fn shortcut(&self, keystroke: &Keystroke, layout: &str, cx: &App) -> Option<Action> {
        if keystroke.modifiers != Modifiers::control() {
            return None;
        }
        let key = keystroke.key.as_str();
        let ix = match key.parse::<usize>() {
            Ok(digit) => digit.checked_sub(1)?,
            Err(_) if layout.starts_with("French") => {
                AZERTY.iter().position(|name| *name == key)?
            }
            Err(_) => return None,
        };
        let presses = self.places.iter().flat_map(|place| self.presses(place, cx));
        presses.take(CLICK_KEYS).nth(ix)
    }

    /// The row in a window of the width `window`, with the digit of each press
    /// while `keys` is true.
    pub fn row(&self, window: Pixels, keys: bool, cx: &Context<Launcher>) -> Div {
        let face = card_face(window, self.places.len());
        let color = cx.theme().colors().text;
        let mut pressed = 0;
        let cards = self.places.iter().map(|place| {
            let presses = self.presses(place, cx);
            let first = pressed;
            pressed += presses.len();
            let digit = move |ix| (keys && first + ix < CLICK_KEYS).then_some(first + ix + 1);
            match place {
                Place::Builtin(kind, None) => WidgetCard::waiting(kind.meta.name),
                Place::Builtin(kind, Some(card)) => {
                    let buttons = presses.into_iter().enumerate().map(|(ix, action)| {
                        let this = cx.weak_entity();
                        let title = action.title.clone();
                        CardButton::new((kind.meta.id, ix), title, digit(ix), move |window, cx| {
                            this.update(cx, |this, cx| this.run(&action, window, cx))
                                .ok();
                        })
                    });
                    WidgetCard::ready(card.draw(face, buttons.collect(), cx))
                }
                Place::Extension(widget, name) => {
                    let Some((host, state)) = self.host.as_ref().zip(self.state(widget)) else {
                        return WidgetCard::waiting(name);
                    };
                    match (&state.error, &state.view) {
                        (Some(error), _) => WidgetCard::failed(name, error.clone()),
                        (None, None) => WidgetCard::waiting(name),
                        (None, Some(view)) => {
                            let clicks = clicks(state).into_iter().enumerate();
                            let paint = Paint {
                                keys: clicks
                                    .filter_map(|(ix, id)| Some((id, digit(ix)?)))
                                    .collect(),
                                click: host.click.clone(),
                            };
                            let ink = Ink {
                                color,
                                hover: None,
                                active: None,
                            };
                            WidgetCard::ready(div().size_full().children(paint.draw(view, ink)))
                        }
                    }
                }
            }
        });
        widget_row(cards.collect::<Vec<_>>()).text_color(color)
    }
}

/// The elements of a card that take a click, in the order of the card.
fn clicks(card: &State) -> Vec<u64> {
    fn collect(element: &Element, clicks: &mut Vec<u64>) {
        if hidden(element) {
            return;
        }
        if element.click {
            clicks.push(element.id);
        }
        for child in &element.children {
            collect(child, clicks);
        }
    }
    let mut clicks = Vec::new();
    if let (None, Some(view)) = (&card.error, &card.view) {
        collect(view, &mut clicks);
    }
    clicks
}

/// The CSS variables of a widget.
fn theme(cx: &App) -> BTreeMap<String, String> {
    let theme = cx.theme();
    let colors = theme.colors();
    let hex = |color: Hsla| {
        let value = toml::Value::try_from(color).ok();
        value.and_then(|value| value.as_str().map(String::from))
    };
    let colors = [
        ("text", colors.text),
        ("muted", colors.text_muted),
        ("accent", colors.accent),
        ("card", colors.background),
        ("element", colors.element_background),
        ("hover", colors.element_hover),
        ("border", colors.border),
        ("success", colors.level(Level::Success).fg),
        ("warning", colors.level(Level::Warning).fg),
        ("error", colors.level(Level::Error).fg),
        ("info", colors.level(Level::Accent).fg),
    ]
    .into_iter()
    .filter_map(|(name, color)| Some((name, hex(color)?)));
    let font = |size: TextSize| size.pixels(theme.font_size());
    let sizes = [
        ("font", font(TextSize::Default)),
        ("font-small", font(TextSize::Small)),
        ("font-large", font(TextSize::Large)),
        ("radius", Radius::default().pixels()),
    ]
    .map(|(name, size)| (name, size.to_string()));
    colors
        .chain(sizes)
        .map(|(name, value)| (name.into(), value))
        .collect()
}

fn hidden(element: &Element) -> bool {
    element.style.display == Some(Display::None)
}

/// The colours that an icon takes from its parents: gpui paints a svg with
/// its own colour only.
#[derive(Clone)]
struct Ink {
    color: Hsla,
    /// With the group that has the state.
    hover: Option<(SharedString, Hsla)>,
    active: Option<(SharedString, Hsla)>,
}

impl Ink {
    /// The colours in an element of `style`, whose states `group` has.
    fn within(mut self, style: &Style, group: &SharedString) -> Self {
        let color = tint(&style.color).unwrap_or(self.color);
        // The host copies the colour of a parent to an icon.
        if color != self.color {
            (self.hover, self.active) = (None, None);
        }
        self.color = color;
        let state = |state: &Option<Box<Style>>| {
            let color = tint(&state.as_ref()?.color)?;
            Some((group.clone(), color))
        };
        self.hover = state(&style.hover).or(self.hover);
        self.active = state(&style.active).or(self.active);
        self
    }
}

struct Paint {
    /// The clicks that show their digit.
    keys: Vec<(u64, usize)>,
    click: Click,
}

impl Paint {
    /// The service limits the depth.
    fn draw(&self, element: &Element, ink: Ink) -> Option<AnyElement> {
        if hidden(element) {
            return None;
        }
        let style = &element.style;
        let group = SharedString::from(format!("widget-{}", element.id));
        let ink = ink.within(style, &group);

        let mut look = look(style);
        let content = match &element.kind {
            Kind::Group => None,
            Kind::Text(text) => Some(SharedString::from(text).into_any_element()),
            Kind::Image(source) => {
                fixed(&mut look, style);
                look.display.get_or_insert(gpui::Display::Flex);
                picture(source).map(|source| image(source, style, &look))
            }
            Kind::Icon(name) => {
                fixed(&mut look, style);
                let side = gpui::Length::from(IconSize::Medium.pixels());
                look.size.width.get_or_insert(side);
                look.size.height.get_or_insert(side);
                let name: Option<IconName> = name.parse().ok();
                name.map(|name| icon(name, &ink))
            }
        };

        let children = element.children.iter();
        let children = children.filter_map(|child| self.draw(child, ink.clone()));
        let mut root = div()
            .id(element.id)
            .group(group.clone())
            .debug_selector(|| group.to_string());
        *root.style() = look;
        let root = root
            .when_some(style.hover.as_deref(), |el, hover| {
                el.hover(|_| self::look(hover))
            })
            .when_some(style.active.as_deref(), |el, active| {
                el.active(|_| self::look(active))
            })
            .children(content)
            .children(children)
            .when(element.click, |el| {
                let (id, click) = (element.id, self.click.clone());
                let key = self.keys.iter().find(|(key, _)| *key == id);
                el.cursor_pointer()
                    .role(Role::Button)
                    .when_some(element.label.clone(), |el, label| el.aria_label(label))
                    .on_click(move |_, _, _| click(id))
                    .children(key.map(|(_, digit)| WidgetKey::new(*digit)))
            });
        Some(root.into_any_element())
    }
}

/// CSS does not shrink an icon or an image below its size.
fn fixed(look: &mut StyleRefinement, style: &Style) {
    if !matches!(style.width, Some(Length::Relative(_))) {
        look.flex_shrink.get_or_insert(0.);
    }
}

fn icon(name: IconName, ink: &Ink) -> AnyElement {
    svg()
        .path(name.path())
        .id("icon")
        .size_full()
        .text_color(ink.color)
        .when_some(ink.hover.clone(), |el, (group, color)| {
            el.group_hover(group, |el| el.text_color(color))
        })
        .when_some(ink.active.clone(), |el, (group, color)| {
            el.group_active(group, |el| el.text_color(color))
        })
        .into_any_element()
}

/// An absolute path or a link. gpui would run an SVG file at any size.
fn picture(source: &str) -> Option<ImageSource> {
    let path = if is_http(source) {
        source.split(['?', '#']).next()?
    } else {
        source
    };
    let known = is_http(source) || Path::new(source).is_absolute();
    let svg = has_extension(Path::new(path), &["svg", "svgz"]);
    (known && !svg).then(|| image_source(source))
}

/// `look` is the box around it, with the flex that a relative side needs.
fn image(source: ImageSource, style: &Style, look: &StyleRefinement) -> AnyElement {
    // Two larger ones at a high scale do not fit in the thumbnail cache, and load without end.
    let slot = |side, most: Pixels| match side {
        Some(Length::Px(side)) => px(side).min(most),
        _ => most,
    };
    let slot = size(
        slot(style.width, dimension(|s| s.launcher_width) / 2.),
        slot(style.height, dimension(|s| s.launcher_widgets_height)),
    );
    let mut image = img(scaled(source, slot)).object_fit(ObjectFit::Cover);
    // A clip does not round corners.
    image.style().corner_radii = look.corner_radii.clone();
    let side = |side| match side {
        None | Some(Length::Auto) => gpui::Length::Auto,
        Some(Length::Px(side)) => px(side).into(),
        Some(Length::Relative(_)) => relative(1.).into(),
    };
    image
        .w(side(style.width))
        .h(side(style.height))
        .into_any_element()
}

fn tint(color: &Option<String>) -> Option<Hsla> {
    parse_color(color.as_deref()?).ok()
}

fn look(style: &Style) -> StyleRefinement {
    let mut look = StyleRefinement {
        display: style.display.map(|display| match display {
            Display::Flex => gpui::Display::Flex,
            Display::None => gpui::Display::None,
        }),
        flex_direction: style.flex_direction.map(|direction| match direction {
            FlexDirection::Row => gpui::FlexDirection::Row,
            FlexDirection::RowReverse => gpui::FlexDirection::RowReverse,
            FlexDirection::Column => gpui::FlexDirection::Column,
            FlexDirection::ColumnReverse => gpui::FlexDirection::ColumnReverse,
        }),
        flex_wrap: style.flex_wrap.map(|wrap| match wrap {
            FlexWrap::NoWrap => gpui::FlexWrap::NoWrap,
            FlexWrap::Wrap => gpui::FlexWrap::Wrap,
            FlexWrap::WrapReverse => gpui::FlexWrap::WrapReverse,
        }),
        flex_grow: style.flex_grow,
        flex_shrink: style.flex_shrink,
        flex_basis: style.flex_basis.map(|basis| px(basis).into()),
        align_items: style.align_items.map(align),
        align_self: style.align_self.map(align),
        justify_content: style.justify_content.map(|justify| match justify {
            Justify::Start => gpui::JustifyContent::FlexStart,
            Justify::End => gpui::JustifyContent::FlexEnd,
            Justify::Center => gpui::JustifyContent::Center,
            Justify::SpaceBetween => gpui::JustifyContent::SpaceBetween,
            Justify::SpaceAround => gpui::JustifyContent::SpaceAround,
            Justify::SpaceEvenly => gpui::JustifyContent::SpaceEvenly,
        }),
        position: style.position.map(|position| match position {
            Position::Relative => gpui::Position::Relative,
            Position::Absolute => gpui::Position::Absolute,
        }),
        background: tint(&style.background_color)
            .or_else(|| tint(&style.background))
            .map(Into::into),
        border_color: tint(&style.border_color),
        opacity: style.opacity,
        mouse_cursor: style.cursor.map(|_| CursorStyle::PointingHand),
        ..Default::default()
    };

    macro_rules! sides {
        ($($to:ident . $side:ident = $value:expr;)*) => {
            $(look.$to.$side = $value.map(|value| px(value).into());)*
        };
    }
    sides! {
        gap.width = style.column_gap.or(style.gap);
        gap.height = style.row_gap.or(style.gap);
        padding.top = style.padding_top.or(style.padding);
        padding.right = style.padding_right.or(style.padding);
        padding.bottom = style.padding_bottom.or(style.padding);
        padding.left = style.padding_left.or(style.padding);
        margin.top = style.margin_top.or(style.margin);
        margin.right = style.margin_right.or(style.margin);
        margin.bottom = style.margin_bottom.or(style.margin);
        margin.left = style.margin_left.or(style.margin);
        inset.top = style.top;
        inset.right = style.right;
        inset.bottom = style.bottom;
        inset.left = style.left;
        border_widths.top = style.border_top_width.or(style.border_width);
        border_widths.right = style.border_right_width.or(style.border_width);
        border_widths.bottom = style.border_bottom_width.or(style.border_width);
        border_widths.left = style.border_left_width.or(style.border_width);
        corner_radii.top_left = style.border_top_left_radius.or(style.border_radius);
        corner_radii.top_right = style.border_top_right_radius.or(style.border_radius);
        corner_radii.bottom_right = style.border_bottom_right_radius.or(style.border_radius);
        corner_radii.bottom_left = style.border_bottom_left_radius.or(style.border_radius);
    }

    look.size.width = style.width.map(length);
    look.size.height = style.height.map(length);
    look.min_size.width = style.min_width.map(length);
    look.min_size.height = style.min_height.map(length);
    look.max_size.width = style.max_width.map(length);
    look.max_size.height = style.max_height.map(length);

    look.text.color = tint(&style.color);
    look.text.font_size = style.font_size.map(|size| px(size).into());
    look.text.line_height = style.line_height.map(|height| match height {
        // The host gives `1.5` and `1.5px` as the same number.
        factor if factor < 4. => relative(factor),
        height => px(height).into(),
    });
    look.text.font_weight = style.font_weight.map(FontWeight);
    look.text.text_align = style.text_align.map(|align| match align {
        TextAlign::Left => gpui::TextAlign::Left,
        TextAlign::Center => gpui::TextAlign::Center,
        TextAlign::Right => gpui::TextAlign::Right,
    });
    look.text.white_space = style.white_space.map(|space| match space {
        WhiteSpace::Normal => gpui::WhiteSpace::Normal,
        WhiteSpace::NoWrap => gpui::WhiteSpace::Nowrap,
    });

    let hidden = |_| gpui::Overflow::Hidden;
    look.overflow.x = style.overflow_x.or(style.overflow).map(hidden);
    look.overflow.y = style.overflow_y.or(style.overflow).map(hidden);
    if style.text_overflow.is_some() {
        look = look.text_ellipsis();
    }
    if let Some(lines) = style.line_clamp {
        look = look.line_clamp(lines as usize);
    }
    look
}

fn align(align: Align) -> gpui::AlignItems {
    match align {
        Align::Start => gpui::AlignItems::FlexStart,
        Align::End => gpui::AlignItems::FlexEnd,
        Align::Center => gpui::AlignItems::Center,
        Align::Baseline => gpui::AlignItems::Baseline,
        Align::Stretch => gpui::AlignItems::Stretch,
    }
}

fn length(length: Length) -> gpui::Length {
    match length {
        Length::Auto => gpui::Length::Auto,
        Length::Px(side) => px(side).into(),
        Length::Relative(part) => relative(part).into(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use ui::patterns::cards::CardFace;

    use super::*;
    use crate::launcher::cards::{Card, CardDescriptor};
    use crate::launcher::modules::config::edit_cards;

    type Log<T> = Rc<RefCell<Vec<T>>>;

    fn node(id: u64, kind: Kind) -> Element {
        Element {
            id,
            kind,
            style: Style::default(),
            click: false,
            label: None,
            children: Vec::new(),
        }
    }

    fn button(id: u64) -> Element {
        Element {
            click: true,
            ..node(id, Kind::Text(format!("Button {id}")))
        }
    }

    fn card(id: &str, root: u64, children: Vec<Element>) -> State {
        let mut root = Element {
            children,
            ..node(root, Kind::Group)
        };
        // The host gives each root these.
        root.style.display = Some(Display::Flex);
        root.style.flex_direction = Some(FlexDirection::Column);
        root.style.width = Some(Length::Relative(1.));
        root.style.height = Some(Length::Relative(1.));
        State {
            id: id.into(),
            view: Some(Arc::new(root)),
            error: None,
        }
    }

    fn cards() -> Vec<State> {
        let mut gone = button(11);
        gone.style.display = Some(Display::None);
        let mut failed = card("failed", 30, vec![button(31)]);
        failed.error = Some("It broke".into());
        vec![
            card("one", 10, vec![gone, button(12)]),
            failed,
            card("two", 20, vec![button(21)]),
        ]
    }

    struct Home<'a> {
        launcher: Entity<Launcher>,
        shows: Log<Option<Show>>,
        clicks: Log<u64>,
        cx: &'a mut VisualTestContext,
    }

    /// The real launcher at its home. No module and no service is there.
    fn home(cards: Vec<State>, cx: &mut TestAppContext) -> Home<'_> {
        with_input("", cards, cx)
    }

    fn with_input<'a>(input: &str, cards: Vec<State>, cx: &'a mut TestAppContext) -> Home<'a> {
        with_places(input, extensions(&cards), cards, cx)
    }

    fn extensions(cards: &[State]) -> Vec<Place> {
        let place = |card: &State| {
            let widget = widget(&card.id);
            Place::Extension(widget, card.id.clone().into())
        };
        cards.iter().map(place).collect()
    }

    fn widget(id: &str) -> Widget {
        Widget {
            id: id.into(),
            file: format!("/{id}/W.svelte").into(),
        }
    }

    fn with_places<'a>(
        input: &str,
        places: Vec<Place>,
        cards: Vec<State>,
        cx: &'a mut TestAppContext,
    ) -> Home<'a> {
        let (launcher, _, cx) = super::super::tests::open(cx);
        let (shows, clicks) = (Log::default(), Log::default());
        launcher.update(cx, |this, cx| {
            this.metas.clear();
            this.modules.clear();
            this.searched.clear();
            let (show, click) = (shows.clone(), clicks.clone());
            let host = Host::new(
                cards,
                Rc::new(move |value| show.borrow_mut().push(value)),
                Rc::new(move |id| click.borrow_mut().push(id)),
                cx,
            );
            this.widgets = (!places.is_empty()).then_some(Widgets {
                places,
                host: Some(host),
                started: false,
            });
            this.modules_first = false;
            this.pop_to_root(cx);
            this.set_input(input.into(), cx);
        });
        cx.run_until_parked();
        Home {
            launcher,
            shows,
            clicks,
            cx,
        }
    }

    impl Home<'_> {
        fn has_row(&mut self) -> bool {
            self.cx.run_until_parked();
            self.cx.debug_bounds("launcher-widgets").is_some()
        }

        fn input(&mut self, input: &str) {
            self.launcher
                .update(self.cx, |this, cx| this.set_input(input.into(), cx));
        }
    }

    #[gpui::test]
    fn the_cards_show_at_home_with_no_query(cx: &mut TestAppContext) {
        let mut home = home(cards(), cx);
        assert!(home.has_row());

        home.cx.simulate_input("x");
        assert!(!home.has_row());
        home.cx.simulate_keystrokes("ctrl-1");
        assert!(home.clicks.borrow().is_empty());

        home.cx.simulate_keystrokes("escape");
        assert!(home.has_row());
        home.input("?");
        assert!(!home.has_row());
        assert_eq!(home.shows.borrow().len(), 1);
    }

    #[gpui::test]
    fn a_narrow_launcher_needs_no_host_for_a_card_that_it_cuts(cx: &mut TestAppContext) {
        for (width, hosts) in [(1100., 1), (500., 0)] {
            let mut row = places(&["clock".into()], Vec::new());
            row.extend(extensions(&cards()[..1]));
            let mut home = with_places("x", row, cards(), cx);
            home.cx.simulate_resize(size(px(width), px(600.)));
            home.input("");
            assert!(home.has_row());
            assert_eq!(home.shows.borrow().len(), hosts, "{width} px");
        }
    }

    #[gpui::test]
    fn the_cards_start_when_the_home_shows(cx: &mut TestAppContext) {
        let mut home = with_input("x", cards(), cx);
        home.cx.update(|_, cx| Theme::set(Theme::default(), cx));
        assert!(!home.has_row());
        assert!(home.shows.borrow().is_empty());

        home.input("");
        assert!(home.has_row());
        assert_eq!(home.shows.borrow().len(), 1);
    }

    #[gpui::test]
    fn the_setting_chooses_the_row(cx: &mut TestAppContext) {
        let mut home = home(Vec::new(), cx);
        assert!(!home.has_row());
        // Without an `AppState`, an access to the service panics.
        for (show, row) in [
            (vec![], false),
            (vec!["extensions"], false),
            (vec!["clock"], true),
        ] {
            home.launcher.update(home.cx, |this, cx| {
                let show = show.into_iter().map(String::from).collect();
                cx.global_mut::<Config>().launcher.cards.show = show;
                this.widgets = Widgets::open(cx);
                cx.notify();
            });
            assert_eq!(home.has_row(), row);
            assert_eq!(home.cx.debug_bounds("clock-matrix").is_some(), row);
        }
    }

    #[test]
    fn the_order_and_the_choice_come_from_show() {
        let row = |show: &str| {
            let show: Vec<String> = show.split_whitespace().map(String::from).collect();
            let extensions = ["a", "b", "c"].map(|id| (widget(id), id.into())).to_vec();
            let places = places(&show, extensions);
            let ids = places.iter().map(|place| match place {
                Place::Builtin(kind, _) => kind.meta.id.to_string(),
                Place::Extension(widget, _) => format!("ext:{}", widget.id),
            });
            ids.collect::<Vec<_>>().join(" ")
        };
        for (show, shown) in [
            ("", ""),
            ("clock", "clock"),
            ("calendar ext:b clock", "calendar ext:b clock"),
            ("extensions", "ext:a ext:b ext:c"),
            ("extensions clock ext:a", "ext:b ext:c clock ext:a"),
            ("no-card ext:none clock a", "clock"),
            ("clock calendar extensions", "clock calendar ext:a ext:b"),
            (
                "clock ext:a clock ext:a extensions",
                "clock ext:a ext:b ext:c",
            ),
        ] {
            assert_eq!(row(show), shown, "{show}");
        }
    }

    #[gpui::test]
    fn a_card_opens_its_settings(cx: &mut TestAppContext) {
        let home = home(Vec::new(), cx);
        home.launcher.update_in(home.cx, |this, window, cx| {
            this.run(&edit_cards(), window, cx);
        });
        home.cx.run_until_parked();
        home.launcher.read_with(home.cx, |this, _| {
            assert_eq!(this.breadcrumb().last().unwrap(), "Cards");
        });
    }

    struct Pair;

    impl Card for Pair {
        const DESCRIPTOR: CardDescriptor = CardDescriptor {
            id: "pair",
            name: "Pair",
            icon: IconName::Clock,
            description: "Two presses",
        };

        fn new(_: &mut Context<Self>) -> Self {
            Self
        }

        fn actions(&self, _: &App) -> Vec<Action> {
            vec![
                Action::new("Hold", |_, _| Outcome::Stay),
                Action::new("Leave", |_, _| Outcome::Close),
            ]
        }

        fn draw(&self, _: CardFace, buttons: Vec<CardButton>, _: &App) -> AnyElement {
            let buttons = buttons.into_iter().map(|button| button.size(px(20.)));
            div().flex().children(buttons).into_any_element()
        }
    }

    static PAIR: CardKind = CardKind::of::<Pair>();

    /// A card of an extension, [`Pair`], then another one.
    fn mixed(cx: &mut TestAppContext) -> Home<'_> {
        let cards = vec![
            card("one", 1, vec![button(2)]),
            card("two", 10, (11..20).map(button).collect()),
        ];
        let mut places = extensions(&cards);
        places.insert(1, Place::Builtin(&PAIR, None));
        with_places("", places, cards, cx)
    }

    #[gpui::test]
    fn the_digits_count_over_both_kinds_of_cards(cx: &mut TestAppContext) {
        let home = mixed(cx);
        home.cx.simulate_modifiers_change(Modifiers::control());
        home.cx.run_until_parked();
        for (key, element) in [
            ("widget-key-1", "widget-2"),
            ("widget-key-2", "card-button-Hold"),
            ("widget-key-3", "card-button-Leave"),
            ("widget-key-4", "widget-11"),
            ("widget-key-9", "widget-16"),
        ] {
            let element = home.cx.debug_bounds(element).unwrap();
            let key = home.cx.debug_bounds(key).unwrap();
            assert!(key.contains(&element.top_right()), "{key:?} {element:?}");
        }
        assert!(home.cx.debug_bounds("widget-key-10").is_none());

        home.cx.simulate_keystrokes("ctrl-1 ctrl-4 ctrl-9");
        assert_eq!(*home.clicks.borrow(), [2, 11, 16]);
        assert_eq!(home.shows.borrow().len(), 1);
    }

    #[gpui::test]
    fn a_press_of_a_builtin_card_stays_or_closes(cx: &mut TestAppContext) {
        let mut home = mixed(cx);
        home.cx.simulate_keystrokes("ctrl-2");
        assert!(home.has_row());
        let at = home.cx.debug_bounds("card-button-Hold").unwrap().center();
        home.cx.simulate_click(at, Modifiers::none());
        assert!(home.has_row());

        let at = home.cx.debug_bounds("card-button-Leave").unwrap().center();
        home.cx.simulate_click(at, Modifiers::none());
        home.cx.run_until_parked();
        assert!(home.cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_control_digit_clicks_the_element_with_that_number(cx: &mut TestAppContext) {
        let home = home(cards(), cx);
        home.cx.simulate_keystrokes("ctrl-2 ctrl-2");
        assert_eq!(*home.clicks.borrow(), [21], "a held key clicks once");

        let keystroke = Keystroke::parse("ctrl-2").unwrap();
        home.cx.simulate_event(gpui::KeyUpEvent { keystroke });
        home.cx
            .simulate_keystrokes("ctrl-2 ctrl-1 ctrl-3 ctrl-0 ctrl-shift-2 2");
        assert_eq!(*home.clicks.borrow(), [21, 21, 12]);
    }

    #[gpui::test]
    fn an_azerty_digit_needs_no_shift(cx: &mut TestAppContext) {
        let home = home(vec![card("one", 1, (2..20).map(button).collect())], cx);
        home.launcher.read_with(home.cx, |this, cx| {
            let widgets = this.widgets.as_ref().unwrap();
            let click = |key: &str, layout| {
                let keystroke = Keystroke {
                    modifiers: Modifiers::control(),
                    key: key.into(),
                    key_char: None,
                };
                widgets.shortcut(&keystroke, layout, cx).is_some()
            };
            for key in AZERTY {
                assert!(click(key, "French"), "{key}");
                assert!(!click(key, "English (US)"), "{key}");
            }
        });
    }

    #[gpui::test]
    fn the_digits_show_while_control_is_down(cx: &mut TestAppContext) {
        let home = home(cards(), cx);
        let digit = |cx: &mut VisualTestContext, digit| {
            cx.run_until_parked();
            cx.debug_bounds(digit)
        };
        assert!(digit(home.cx, "widget-key-1").is_none());

        home.cx.simulate_modifiers_change(Modifiers::control());
        for (key, element) in [("widget-key-1", "widget-12"), ("widget-key-2", "widget-21")] {
            let element = home.cx.debug_bounds(element).unwrap();
            let key = digit(home.cx, key).unwrap();
            assert!(key.contains(&element.top_right()), "{key:?} {element:?}");
        }
        assert!(digit(home.cx, "widget-key-3").is_none());

        home.cx.simulate_modifiers_change(Modifiers::none());
        assert!(digit(home.cx, "widget-key-1").is_none());
    }

    #[gpui::test]
    fn a_mouse_click_keeps_the_launcher_and_the_query(cx: &mut TestAppContext) {
        let mut home = home(cards(), cx);
        let at = home.cx.debug_bounds("widget-21").unwrap().center();
        home.cx.simulate_click(at, Modifiers::none());
        assert_eq!(*home.clicks.borrow(), [21]);
        assert!(home.has_row());
        home.cx.simulate_input("x");
        let query = |this: &Launcher, _: &App| this.query().to_string();
        assert_eq!(home.launcher.read_with(home.cx, query), "x");
    }

    #[gpui::test]
    fn the_service_runs_as_long_as_the_launcher(cx: &mut TestAppContext) {
        let Home {
            launcher,
            shows,
            cx,
            ..
        } = home(cards(), cx);
        let first = shows.borrow()[0].clone().unwrap();
        assert_eq!(first.widgets[0].id, "one");
        assert_eq!(first.theme.len(), 15);
        assert_eq!(first.theme["font"], "13px");
        for color in ["text", "muted", "accent", "card", "info"] {
            let color = &first.theme[color];
            assert!(color.len() == 9 && parse_color(color).is_ok(), "{color}");
        }

        cx.update(|_, cx| {
            let mut theme = Theme::default();
            theme.colors.text = gpui::red();
            Theme::set(theme, cx);
        });
        cx.run_until_parked();
        let last = shows.borrow().last().unwrap().clone().unwrap();
        assert_eq!(last.theme["text"], "#ff0000ff");
        assert!(shows.borrow().iter().all(Option::is_some));

        drop(launcher);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert_eq!(shows.borrow().last(), Some(&None));
    }

    #[test]
    fn an_icon_takes_the_colours_of_its_parents() {
        let of = |color: &str| Style {
            color: Some(color.into()),
            ..Style::default()
        };
        let (red, blue) = (tint(&Some("#f00".into())), tint(&Some("#00f".into())));
        let (outer, inner) = ("outer".into(), "inner".into());
        let button = Style {
            hover: Some(Box::new(of("#00f"))),
            ..of("#f00")
        };
        let ink = Ink {
            color: gpui::white(),
            hover: None,
            active: None,
        };
        let ink = ink.within(&button, &outer);
        assert_eq!(Some(ink.color), red);

        // An icon with no colour of its own has a copy of that of the button.
        for style in [Style::default(), of("#f00"), of("no color")] {
            let icon = ink.clone().within(&style, &inner);
            assert_eq!(Some(icon.color), red);
            assert_eq!(icon.hover, blue.map(|blue| (outer.clone(), blue)));
        }
        let own = ink.within(&of("#0f0"), &inner);
        assert_eq!(own.hover, None);
    }

    #[test]
    fn an_image_is_a_file_or_a_link_and_no_svg() {
        for source in ["/a/b.png", "/a/b", "https://a.b/c.png?d=e.svg", "http://a"] {
            assert!(picture(source).is_some(), "{source}");
        }
        for source in [
            "",
            "b.png",
            "file:///a.png",
            "data:image/png;base64,AA==",
            "/a/b.SVG",
            "/a/b.svgz",
            "https://a.b/c.svg?d#e",
            "https://a.b/c.svg#e",
        ] {
            assert!(picture(source).is_none(), "{source}");
        }
    }

    #[gpui::test]
    fn an_element_has_the_box_of_its_style(cx: &mut TestAppContext) {
        let mut image = node(2, Kind::Image("/no/such.png".into()));
        image.style = Style {
            width: Some(Length::Px(40.)),
            height: Some(Length::Px(30.)),
            margin: Some(2.),
            margin_left: Some(7.),
            ..Style::default()
        };
        let icon = node(3, Kind::Icon("play".into()));
        let unknown = node(4, Kind::Icon("no such icon".into()));
        let mut bad = node(5, Kind::Text("Text".into()));
        bad.style = Style {
            color: Some("url(x)".into()),
            background_color: Some("nonsense".into()),
            font_size: Some(40.),
            line_height: Some(50.),
            ..Style::default()
        };
        let mut factor = node(6, Kind::Text("Text".into()));
        factor.style = Style {
            line_height: Some(1.5),
            font_size: Some(20.),
            ..Style::default()
        };
        let elements = vec![image, icon, unknown, bad, factor];
        let home = home(vec![card("one", 1, elements)], cx);
        let mut bounds = |name| home.cx.debug_bounds(name).unwrap();
        let (root, image) = (bounds("widget-1"), bounds("widget-2"));
        assert_eq!(image.size, size(px(40.), px(30.)));
        assert_eq!(image.left() - root.left(), px(7.));
        assert_eq!(image.top() - root.top(), px(2.));
        let side = IconSize::Medium.pixels();
        assert_eq!(bounds("widget-3").size, size(side, side));
        assert_eq!(bounds("widget-4").size, size(side, side));
        assert_eq!(bounds("widget-5").size.height, px(50.));
        assert_eq!(bounds("widget-6").size.height, px(30.));
    }
}
