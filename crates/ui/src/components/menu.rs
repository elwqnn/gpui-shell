//! Menu - vertical list of clickable items, separators, and headers,
//! rendered as the body of a [`Popover`](super::popover::Popover).
//!
//! An entity rather than a `RenderOnce` builder: it owns the keyboard
//! cursor, a focus handle, and emits [`gpui::DismissEvent`]. Build it inside
//! `cx.new` and render the entity directly.
//!
//! While focused: Down/Up move, Home/End jump, Enter confirms (runs the
//! entry handler, then dismisses), Escape dismisses. Bindings are installed
//! by [`crate::init`] under the `Menu` key context. No submenus, no filter.
use std::rc::Rc;

use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole, dimension, motion};
use gpui::{
    AnyElement, App, ClickEvent, Context, DismissEvent, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable, IntoElement, ParentElement, Pixels, Render, RenderOnce, SharedString,
    Window, actions, div, prelude::*,
};
use smallvec::SmallVec;

use crate::components::divider::Divider;
use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::popover::Popover;
use crate::components::section_label::SectionLabel;
use crate::components::stack::{h_flex, v_flex};
use crate::traits::{ClickHandler, DismissHandler, ToggleState};

// -----------------------------------------------------------------------
// Actions
// -----------------------------------------------------------------------
//
// Namespaced `ui_menu` to stay out of the `menu::*` namespace a host app
// (or zed's own `ContextMenu`) may already use.

actions!(
    ui_menu,
    [
        SelectFirst,
        SelectNext,
        SelectPrevious,
        SelectLast,
        Confirm,
        Cancel
    ]
);

/// One row inside a [`Menu`].
pub enum MenuItem {
    /// A clickable entry with a label, optional leading icon, and an optional
    /// trailing keybinding hint.
    Entry {
        id: ElementId,
        label: SharedString,
        icon: Option<IconName>,
        keybinding: Option<Vec<SharedString>>,
        disabled: bool,
        on_click: Option<DismissHandler>,
    },
    /// A non-interactive header row, used to title a group of entries.
    Header(SharedString),
    /// A 1-pixel divider between groups.
    Separator,
}

impl MenuItem {
    fn is_selectable(&self) -> bool {
        matches!(
            self,
            MenuItem::Entry {
                disabled: false,
                on_click: Some(_),
                ..
            }
        )
    }
}

/// A vertical menu, rendered as the body of a popover.
pub struct Menu {
    focus_handle: FocusHandle,
    items: SmallVec<[MenuItem; 6]>,
    min_width: Option<Pixels>,
    selected_index: Option<usize>,
}

impl Menu {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            items: SmallVec::new(),
            min_width: None,
            selected_index: None,
        }
    }

    /// Convenience constructor that mirrors the old `RenderOnce` API: build
    /// the menu inside a `cx.new` block in one call.
    pub fn build(cx: &mut App, f: impl FnOnce(&mut Context<Self>) -> Self) -> Entity<Self> {
        cx.new(f)
    }

    /// Override the popover's minimum width.
    pub fn min_width(mut self, width: Pixels) -> Self {
        self.min_width = Some(width);
        self
    }

    /// Append a clickable entry.
    pub fn entry(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.items.push(MenuItem::Entry {
            id: id.into(),
            label: label.into(),
            icon: None,
            keybinding: None,
            disabled: false,
            on_click: Some(Rc::new(on_click)),
        });
        self
    }

    /// Append an entry with a leading icon.
    pub fn entry_with_icon(
        mut self,
        id: impl Into<ElementId>,
        icon: IconName,
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.items.push(MenuItem::Entry {
            id: id.into(),
            label: label.into(),
            icon: Some(icon),
            keybinding: None,
            disabled: false,
            on_click: Some(Rc::new(on_click)),
        });
        self
    }

    /// Append an entry with a trailing key chip strip (e.g. `["Cmd", "S"]`).
    pub fn keybinding_entry<I, S>(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        keys: I,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<SharedString>,
    {
        self.items.push(MenuItem::Entry {
            id: id.into(),
            label: label.into(),
            icon: None,
            keybinding: Some(keys.into_iter().map(Into::into).collect()),
            disabled: false,
            on_click: Some(Rc::new(on_click)),
        });
        self
    }

    /// Append a disabled (non-clickable, muted) entry.
    pub fn disabled_entry(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
    ) -> Self {
        self.items.push(MenuItem::Entry {
            id: id.into(),
            label: label.into(),
            icon: None,
            keybinding: None,
            disabled: true,
            on_click: None,
        });
        self
    }

    /// Append a non-interactive header that titles the next group of entries.
    pub fn header(mut self, label: impl Into<SharedString>) -> Self {
        self.items.push(MenuItem::Header(label.into()));
        self
    }

    /// Append a 1px divider between groups.
    pub fn separator(mut self) -> Self {
        self.items.push(MenuItem::Separator);
        self
    }

    /// Read the keyboard cursor position. `None` means nothing is selected.
    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index
    }

    /// Borrow the focus handle so the parent overlay can route focus to it
    /// when the menu opens.
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    // ------------------------------------------------------------------
    // Selection helpers
    // ------------------------------------------------------------------

    fn first_selectable(&self) -> Option<usize> {
        self.items.iter().position(MenuItem::is_selectable)
    }

    fn last_selectable(&self) -> Option<usize> {
        self.items
            .iter()
            .enumerate()
            .rev()
            .find(|(_, item)| item.is_selectable())
            .map(|(ix, _)| ix)
    }

    // ------------------------------------------------------------------
    // Action handlers
    // ------------------------------------------------------------------

    pub fn select_first(&mut self, _: &SelectFirst, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.first_selectable() {
            self.selected_index = Some(ix);
            cx.notify();
        }
    }

    pub fn select_last(&mut self, _: &SelectLast, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.last_selectable() {
            self.selected_index = Some(ix);
            cx.notify();
        }
    }

    pub fn select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        let start = self.selected_index.map(|i| i + 1).unwrap_or(0);
        let next = (start..self.items.len()).find(|&i| {
            self.items
                .get(i)
                .map(MenuItem::is_selectable)
                .unwrap_or(false)
        });
        if let Some(ix) = next.or_else(|| self.first_selectable()) {
            self.selected_index = Some(ix);
            cx.notify();
        }
    }

    pub fn select_previous(
        &mut self,
        _: &SelectPrevious,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prev = self.selected_index.and_then(|cur| {
            (0..cur).rev().find(|&i| {
                self.items
                    .get(i)
                    .map(MenuItem::is_selectable)
                    .unwrap_or(false)
            })
        });
        if let Some(ix) = prev.or_else(|| self.last_selectable()) {
            self.selected_index = Some(ix);
            cx.notify();
        }
    }

    pub fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected_index else {
            return;
        };
        let handler = match self.items.get(ix) {
            Some(MenuItem::Entry {
                on_click: Some(handler),
                disabled: false,
                ..
            }) => handler.clone(),
            _ => return,
        };
        handler(window, cx);
        cx.emit(DismissEvent);
    }

    pub fn cancel(&mut self, _: &Cancel, _window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
    }
}

impl EventEmitter<DismissEvent> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Menu {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let min_width = self
            .min_width
            .unwrap_or_else(|| dimension(|s| s.menu_min_width));
        let popover = Popover::new().min_width(min_width);

        let selected = self.selected_index;
        let rows: Vec<AnyElement> = self
            .items
            .iter()
            .enumerate()
            .map(|(ix, item)| match item {
                MenuItem::Separator => div()
                    .py(Spacing::XSmall.pixels())
                    .child(Divider::horizontal())
                    .into_any_element(),
                MenuItem::Header(text) => SectionLabel::new(text.clone()).into_any_element(),
                MenuItem::Entry {
                    id,
                    label,
                    icon,
                    keybinding,
                    disabled,
                    on_click,
                } => {
                    let mut row = MenuRow::new(id.clone(), label.clone())
                        .disabled(*disabled)
                        .selected(selected == Some(ix));
                    if let Some(icon) = icon {
                        row = row.icon(*icon);
                    }
                    if let Some(keys) = keybinding {
                        row = row.shortcut(keys.join(" "));
                    }
                    if let Some(handler) = on_click.clone().filter(|_| !*disabled) {
                        let menu = cx.entity().downgrade();
                        row = row.on_click(move |_, window, cx| {
                            menu.update(cx, |menu, _| menu.selected_index = Some(ix))
                                .ok();
                            handler(window, cx);
                            menu.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                        });
                    }
                    row.into_any_element()
                }
            })
            .collect();

        // Outer interactive root: tracks focus, owns the key context, and
        // hosts the action listeners.
        div()
            .id("ui-menu")
            .key_context("Menu")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_first))
            .on_action(cx.listener(Self::select_last))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .child(popover.child(v_flex().gap(Spacing::None.pixels()).children(rows)))
    }
}

// -----------------------------------------------------------------------
// MenuRow
// -----------------------------------------------------------------------

/// A row's mark, in the [`ToggleState`] a `Checkbox` or `Radio` reads.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MenuCheck {
    #[default]
    None,
    Check(ToggleState),
    Radio(ToggleState),
}

/// The inset of a menu row's content; dividers between rows align to it.
pub fn menu_row_inset() -> Pixels {
    dimension(|s| s.menu_row_inset)
}

#[derive(IntoElement)]
#[must_use = "MenuRow does nothing unless rendered"]
pub struct MenuRow {
    id: ElementId,
    label: SharedString,
    check: MenuCheck,
    icon: Option<IconName>,
    shortcut: Option<SharedString>,
    submenu: Option<bool>,
    disabled: bool,
    dimmed: bool,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl MenuRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            check: MenuCheck::None,
            icon: None,
            shortcut: None,
            submenu: None,
            disabled: false,
            dimmed: false,
            selected: false,
            on_click: None,
        }
    }

    pub fn check(mut self, check: MenuCheck) -> Self {
        self.check = check;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Down when the submenu is open.
    pub fn submenu(mut self, open: bool) -> Self {
        self.submenu = Some(open);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The disabled tone on a row that still takes clicks.
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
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

impl RenderOnce for MenuRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let rest = if self.selected {
            colors.element_hover
        } else {
            gpui::transparent_black()
        };
        let hover = if self.disabled {
            rest
        } else {
            colors.element_hover
        };
        let disabled = self.disabled;
        let dimmed = disabled || self.dimmed;
        let tone = |color: Color| if dimmed { Color::Disabled } else { color };
        let mark = match self.check {
            MenuCheck::None => None,
            MenuCheck::Check(ToggleState::Selected) => Some((IconName::Check, Color::Accent)),
            MenuCheck::Check(ToggleState::Indeterminate) => Some((IconName::Dash, Color::Accent)),
            MenuCheck::Check(ToggleState::Unselected) => Some((IconName::Square, Color::Disabled)),
            MenuCheck::Radio(state) if state.selected() => {
                Some((IconName::CheckCircle, Color::Accent))
            }
            MenuCheck::Radio(_) => Some((IconName::Circle, Color::Muted)),
        };

        let row = h_flex()
            .id(self.id)
            .w_full()
            .h(dimension(|s| s.control_large))
            .gap(Spacing::Medium.pixels())
            .px(menu_row_inset())
            .rounded(Radius::Large.pixels())
            .when(!disabled, |this| this.cursor_pointer())
            .when_some(mark, |this, (icon, color)| {
                this.child(
                    h_flex()
                        .size(IconSize::Medium.pixels())
                        .flex_none()
                        .justify_center()
                        .child(Icon::new(icon).size(IconSize::Medium).color(tone(color))),
                )
            })
            .when_some(self.icon, |this, icon| {
                this.child(
                    Icon::new(icon)
                        .size(IconSize::Medium)
                        .color(tone(Color::Default)),
                )
            })
            .child(
                div().flex_1().min_w_0().child(
                    Label::new(self.label)
                        .role(TextRole::Body)
                        .color(tone(Color::Default))
                        .truncate(),
                ),
            )
            .when_some(self.shortcut, |this, shortcut| {
                this.child(
                    Label::new(shortcut)
                        .role(TextRole::DataSm)
                        .color(tone(Color::Muted)),
                )
            })
            .when_some(self.submenu, |this, open| {
                let icon = if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                };
                this.child(
                    Icon::new(icon)
                        .size(IconSize::Medium)
                        .color(tone(Color::Muted)),
                )
            })
            .when_some(self.on_click.filter(|_| !disabled), |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            });
        motion::hover(row, window, cx, move |this, t| {
            this.bg(motion::mix(rest, hover, t))
        })
    }
}

// -----------------------------------------------------------------------
// Keybinding registration
// -----------------------------------------------------------------------

/// Register the default keyboard navigation bindings for [`Menu`].
pub fn bind_menu_keys(cx: &mut App) {
    use gpui::KeyBinding;
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, Some("Menu")),
        KeyBinding::new("up", SelectPrevious, Some("Menu")),
        KeyBinding::new("home", SelectFirst, Some("Menu")),
        KeyBinding::new("end", SelectLast, Some("Menu")),
        KeyBinding::new("enter", Confirm, Some("Menu")),
        KeyBinding::new("escape", Cancel, Some("Menu")),
    ]);
}
