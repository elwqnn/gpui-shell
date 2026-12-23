//! List and ListItem - the workhorse of sidebars, command palettes, and settings panes.

use std::rc::Rc;

use crate::theme::{
    ActiveTheme, Color, Radius, Spacing, TextRole, border_width, dimension, motion,
};
use gpui::{
    AnyElement, AnyView, App, ClickEvent, CursorStyle, Div, ElementId, Hsla, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, RenderOnce, Role, SharedString, Stateful,
    Window, div, prelude::*, relative,
};
use smallvec::SmallVec;

use crate::components::empty_state::EmptyState;
use crate::components::focus;
use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::section_label::SectionLabel;
use crate::components::stack::{h_flex, v_flex};
use crate::traits::{
    ClickHandler, Clickable, Disableable, HoverHandler, MouseDownHandler, ToggleState, Toggleable,
    TooltipBuilder,
};

/// Vertical density of a [`ListItem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ListItemSpacing {
    /// The panel row: 36px minimum, 6px vertical padding.
    #[default]
    Sparse,
    /// 2px vertical padding.
    Dense,
    /// 0px vertical padding.
    ExtraDense,
}

/// Controls when a [`ListItem`]'s end slot is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EndSlotVisibility {
    /// End slot is always painted.
    #[default]
    Always,
    /// End slot is only painted while the row is hovered.
    OnHover,
}

/// Group name attached to the inner row so [`EndSlotVisibility::OnHover`] and
/// [`swap_on_row_hover`] can target it via `group_hover`.
const HOVER_GROUP: &str = "ui_list_item";

/// A single row inside a [`List`].
#[derive(IntoElement)]
#[must_use = "ListItem does nothing unless rendered"]
pub struct ListItem {
    id: ElementId,
    icon: Option<IconName>,
    label: Option<SharedString>,
    sublabel: Option<SharedString>,
    disabled: bool,
    selected: bool,
    pressed: bool,
    instant: bool,
    spacing: ListItemSpacing,
    indent_level: usize,
    indent_step_size: Pixels,
    inset: bool,
    flush: bool,
    outlined: bool,
    rounded: bool,
    end_slot_visibility: EndSlotVisibility,
    start_slot: Option<AnyElement>,
    end_slot: Option<AnyElement>,
    children: SmallVec<[AnyElement; 2]>,
    cursor_style: CursorStyle,
    keep_focus: bool,
    on_click: Option<ClickHandler>,
    on_hover: Option<HoverHandler>,
    on_secondary_mouse_down: Option<MouseDownHandler>,
    tooltip: Option<TooltipBuilder>,
}

impl ListItem {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            icon: None,
            label: None,
            sublabel: None,
            disabled: false,
            selected: false,
            pressed: false,
            instant: false,
            spacing: ListItemSpacing::default(),
            indent_level: 0,
            indent_step_size: Spacing::Large.pixels(),
            inset: false,
            flush: false,
            outlined: false,
            // Rows are rounded by default.
            rounded: true,
            end_slot_visibility: EndSlotVisibility::default(),
            start_slot: None,
            end_slot: None,
            children: SmallVec::new(),
            cursor_style: CursorStyle::PointingHand,
            keep_focus: false,
            on_click: None,
            on_hover: None,
            on_secondary_mouse_down: None,
            tooltip: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A tab stop with no click too, so a row that gets busy keeps the focus.
    pub fn keep_focus(mut self) -> Self {
        self.keep_focus = true;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn sublabel(mut self, sublabel: impl Into<SharedString>) -> Self {
        self.sublabel = Some(sublabel.into());
        self
    }

    pub fn start_slot(mut self, slot: impl IntoElement) -> Self {
        self.start_slot = Some(slot.into_any_element());
        self
    }

    pub fn end_slot(mut self, slot: impl IntoElement) -> Self {
        self.end_slot = Some(slot.into_any_element());
        self
    }

    /// Set the row's vertical density.
    pub fn spacing(mut self, spacing: ListItemSpacing) -> Self {
        self.spacing = spacing;
        self
    }

    /// Set the indentation depth in steps of [`ListItem::indent_step_size`].
    pub fn indent_level(mut self, indent_level: usize) -> Self {
        self.indent_level = indent_level;
        self
    }

    /// Customize the per-step indent width. Defaults to 12px.
    pub fn indent_step_size(mut self, indent_step_size: Pixels) -> Self {
        self.indent_step_size = indent_step_size;
        self
    }

    /// Draw the indent gutter outside the row background, so the hover chrome
    /// shifts right with the indent instead of spanning the full width.
    pub fn inset(mut self, inset: bool) -> Self {
        self.inset = inset;
        self
    }

    /// Show the selection at once: for a selection that the keyboard moves,
    /// not for a state such as "connected".
    pub fn instant(mut self) -> Self {
        self.instant = true;
        self
    }

    /// Draw the press without a pointer.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    /// Draw a 1px border around the row. Useful for cards-as-list-items.
    pub fn outlined(mut self) -> Self {
        self.outlined = true;
        self
    }

    /// Toggle rounded corners on the row's hover/selected chrome.
    pub fn rounded(mut self, rounded: bool) -> Self {
        self.rounded = rounded;
        self
    }

    /// Hide the end slot until the row is hovered.
    pub fn show_end_slot_on_hover(mut self) -> Self {
        self.end_slot_visibility = EndSlotVisibility::OnHover;
        self
    }

    /// Bind a callback to mouse hover-enter / hover-leave.
    pub fn on_hover(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(handler));
        self
    }

    /// Bind a callback to right-click events.
    pub fn on_secondary_mouse_down(
        mut self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_secondary_mouse_down = Some(Rc::new(handler));
        self
    }

    /// Attach a tooltip builder.
    pub fn tooltip(mut self, tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.tooltip = Some(Rc::new(tooltip));
        self
    }
}

impl Clickable for ListItem {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    fn cursor_style(mut self, cursor_style: CursorStyle) -> Self {
        self.cursor_style = cursor_style;
        self
    }
}

impl Disableable for ListItem {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Toggleable for ListItem {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.selected = state.into().selected();
        self
    }
}

impl ParentElement for ListItem {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ListItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let interactive = !self.disabled;
        let pressable = interactive && self.on_click.is_some();
        let held = self
            .pressed
            .then(|| motion::pressed(colors.element_hover, colors));
        let indent = self.indent_level as f32 * self.indent_step_size;
        let group_name: SharedString = HOVER_GROUP.into();

        let sparse = self.spacing == ListItemSpacing::Sparse;
        let py = match self.spacing {
            ListItemSpacing::ExtraDense => Spacing::None.pixels(),
            ListItemSpacing::Dense => Spacing::XXSmall.pixels(),
            ListItemSpacing::Sparse => Spacing::Medium.pixels(),
        };

        let (fill, accent) = (colors.element_hover, colors.accent);
        let (label_color, sublabel_color) = if self.disabled {
            (Color::Disabled, Color::Disabled)
        } else {
            (Color::Default, Color::Muted)
        };
        let has_text = self.label.is_some() || self.sublabel.is_some();
        let (name, detail) = (self.label.clone(), self.sublabel.clone());
        let on_click = self.on_click.filter(|_| interactive);
        let is_control =
            self.keep_focus || on_click.is_some() || self.on_secondary_mouse_down.is_some();
        let text = has_text.then(|| {
            v_flex()
                .flex_1()
                .min_w_0()
                .when_some(self.label, |this, label| {
                    this.child(
                        Label::new(label)
                            .size(TextRole::Body)
                            .color(label_color)
                            .truncate(),
                    )
                })
                .when_some(self.sublabel, |this, sublabel| {
                    this.child(
                        Label::new(sublabel)
                            .size(TextRole::Tag)
                            .color(sublabel_color)
                            .truncate(),
                    )
                })
        });
        // Grows from its centre as the row is selected.
        let accent_bar = move |on: f32| {
            div()
                .absolute()
                .left_0()
                .top(relative(0.5))
                .mt(dimension(|s| s.accent_bar) * (-0.5 * on))
                .w(dimension(|s| s.accent_line))
                .h(dimension(|s| s.accent_bar) * on)
                .rounded(Radius::XSmall.pixels() / 2.)
                .bg(accent)
        };

        let end_slot_visibility = self.end_slot_visibility;
        let end_slot_group = group_name.clone();

        // Inner row carries all of the interactive chrome (background,
        // hover/active, click, tooltip, etc.). When `inset` is set the outer
        // wrapper supplies the indent margin so the chrome shifts right;
        // otherwise the inner row does, and the chrome spans the full width.
        let inner = h_flex()
            .id(self.id)
            .group(group_name)
            .relative()
            .w_full()
            .when(sparse, |this| this.min_h(dimension(|s| s.control_xlarge)))
            .gap(Spacing::Medium.pixels())
            .when(!self.flush, |this| this.px(Spacing::Large.pixels()))
            .py(py)
            .when(!self.inset && self.indent_level > 0, |this| this.ml(indent))
            .when(self.rounded, |this| this.rounded(Radius::Large.pixels()))
            .when(self.outlined, |this| {
                this.border(border_width())
                    .border_color(colors.border)
                    .overflow_hidden()
            })
            .when(interactive, |this| this.cursor(self.cursor_style))
            .when_some(self.icon, |this, icon| {
                this.child(Icon::new(icon).size(IconSize::Medium).color(label_color))
            })
            .when_some(self.start_slot, |this, slot| this.child(slot))
            .children(text)
            .when(!has_text || !self.children.is_empty(), |this| {
                this.child(
                    h_flex()
                        .flex_grow(1.)
                        .min_w_0()
                        .overflow_hidden()
                        .gap(Spacing::Medium.pixels())
                        .children(self.children),
                )
            })
            .when_some(self.end_slot, |this, slot| {
                let wrapped = h_flex().flex_shrink_0().child(slot);
                this.child(match end_slot_visibility {
                    EndSlotVisibility::Always => wrapped,
                    // Mirror zed's `VisibleOnHover` trait inline: start
                    // invisible, become visible while the parent group is
                    // hovered.
                    EndSlotVisibility::OnHover => wrapped
                        .invisible()
                        .group_hover(end_slot_group, |s| s.visible()),
                })
            })
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when_some(self.tooltip, |this, builder| {
                this.tooltip(move |window, cx| builder(window, cx))
            })
            .when_some(self.on_secondary_mouse_down, |this, handler| {
                this.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    handler(event, window, cx)
                })
            });
        let inner = if is_control {
            focus::control(inner, Role::ListItem, name, window, cx)
                .aria_selected(self.selected)
                .when_some(detail, |this, detail| this.aria_description(detail))
        } else {
            inner
        };
        let inner = RowLook {
            selected: self.selected,
            instant: self.instant,
            fill,
            interactive,
            pressable,
            on_hover: self.on_hover,
        }
        .apply_with(inner, window, cx, move |this, on| {
            this.when(on > 0., |this| this.child(accent_bar(on)))
                .when_some(held, |this, held| this.bg(held))
        });

        div()
            .when(self.inset && self.indent_level > 0, |this| this.ml(indent))
            .child(inner)
    }
}

/// The one selected and hover look of a row ([`ListItem`], [`MenuRow`](super::menu::MenuRow),
/// [`TreeViewItem`](super::tree_view_item::TreeViewItem)): `fill` eases in with
/// selection, or shows at once if `instant`, `element_hover` eases in on
/// hover unless the row is inert, and a `pressable` row shows its press.
pub(crate) struct RowLook {
    pub selected: bool,
    pub instant: bool,
    pub fill: Hsla,
    pub interactive: bool,
    pub pressable: bool,
    pub on_hover: Option<HoverHandler>,
}

impl RowLook {
    pub fn apply(self, row: Stateful<Div>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.apply_with(row, window, cx, |this, _| this)
    }

    /// `decorate` gets the selection phase, 0 to 1.
    pub fn apply_with(
        self,
        row: Stateful<Div>,
        window: &mut Window,
        cx: &mut App,
        decorate: impl FnOnce(Stateful<Div>, f32) -> Stateful<Div> + 'static,
    ) -> AnyElement {
        let colors = cx.theme().colors();
        let hover_fill = colors.element_hover;
        let held = motion::pressed(hover_fill, colors);
        let Self {
            selected,
            instant,
            fill,
            interactive,
            pressable,
            on_hover,
        } = self;
        let row = row.when(pressable, |row| row.active(move |s| s.bg(held)));
        let look = move |this: Stateful<Div>, hovered: f32, on: f32| {
            let on = on.clamp(0., 1.);
            let rest = motion::mix(gpui::transparent_black(), fill, on);
            let hover = if interactive { hover_fill } else { rest };
            decorate(this.bg(motion::mix(rest, hover, hovered)), on)
        };
        if instant {
            let on = f32::from(u8::from(selected));
            motion::hover_with(row, on_hover, window, cx, move |this, hovered| {
                look(this, hovered, on)
            })
            .into_any_element()
        } else {
            motion::hover_toggle_with(row, on_hover, selected, window, cx, look).into_any_element()
        }
    }
}

/// The one keyboard selection step: the next (or previous) selectable index
/// after `current`, wrapping at the ends; from `None`, the first (or last).
pub fn step_selection(
    current: Option<usize>,
    len: usize,
    forward: bool,
    selectable: impl Fn(usize) -> bool,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let start = current.unwrap_or(if forward { len - 1 } else { 0 }) % len;
    (1..=len)
        .map(|k| (if forward { start + k } else { start + len - k }) % len)
        .find(|&ix| selectable(ix))
}

/// `rest`, swapped for `hovered` while its [`ListItem`] is hovered. The slot
/// keeps the room of `hovered`, and the swap happens at paint, so a scroll
/// under a still pointer shows the right row.
pub fn swap_on_row_hover(rest: impl IntoElement, hovered: impl IntoElement) -> Div {
    div()
        .relative()
        .flex_none()
        .child(
            h_flex()
                .id("row-hovered")
                .invisible()
                .group_hover(HOVER_GROUP, |s| s.visible())
                .child(hovered),
        )
        .child(
            h_flex()
                .id("row-rest")
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .justify_end()
                .group_hover(HOVER_GROUP, |s| s.invisible())
                .child(rest),
        )
}

/// A vertical container for [`ListItem`]s with an optional header label and a
/// message displayed when the list has no children.
#[derive(IntoElement)]
#[must_use = "List does nothing unless rendered"]
pub struct List {
    header: Option<SharedString>,
    empty_message: SharedString,
    children: SmallVec<[AnyElement; 2]>,
}

impl Default for List {
    fn default() -> Self {
        Self::new()
    }
}

impl List {
    pub fn new() -> Self {
        Self {
            header: None,
            empty_message: "No items".into(),
            children: SmallVec::new(),
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn empty_message(mut self, message: impl Into<SharedString>) -> Self {
        self.empty_message = message.into();
        self
    }
}

impl ParentElement for List {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for List {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let is_empty = self.children.is_empty();

        v_flex()
            .w_full()
            .when_some(self.header, |this, header| {
                this.child(SectionLabel::new(header))
            })
            .map(|this| {
                if is_empty {
                    this.child(EmptyState::new(self.empty_message))
                } else {
                    this.children(self.children)
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::step_selection;

    #[test]
    fn step_wraps_and_skips() {
        let odd = |ix: usize| ix % 2 == 1;
        assert_eq!(step_selection(None, 5, true, odd), Some(1));
        assert_eq!(step_selection(None, 5, false, odd), Some(3));
        assert_eq!(step_selection(Some(3), 5, true, odd), Some(1));
        assert_eq!(step_selection(Some(1), 5, false, odd), Some(3));
        assert_eq!(step_selection(Some(0), 3, false, |_| true), Some(2));
        assert_eq!(step_selection(Some(0), 0, true, |_| true), None);
        assert_eq!(step_selection(Some(0), 2, true, |_| false), None);
    }
}
