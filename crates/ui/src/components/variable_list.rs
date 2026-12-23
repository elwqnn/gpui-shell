//! VariableList - lazy-rendered scrollable list of variable-height rows.
//!
//! Thin wrapper around [`gpui::list`]. Companion to [`VirtualList`], which
//! wraps [`gpui::uniform_list`]: uniform rows give gpui the content size for
//! free, variable rows have to be laid out to be measured. They stay separate
//! types because the scroll-state shapes ([`ListState`] vs
//! [`UniformListScrollHandle`]) are incompatible.
//!
//! The scrollbar overlay is [`super::scroll_metrics`], driving [`ListState`]'s
//! scrollbar hooks.
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, InteractiveElement, IntoElement, ListAlignment, ListState,
    MouseButton, ParentElement, Pixels, Point, RenderOnce, StyleRefinement, Styled, Window, div,
    list, px,
};

use super::scroll_metrics::{ScrollTarget, on_drag_end, on_drag_move, scrollbar_thickness, track};

pub use gpui::ListAlignment as VariableListAlignment;

type RenderItemFn = dyn FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static;

/// Scroll handle for a [`VariableList`].
#[derive(Clone)]
pub struct VariableListScrollHandle {
    state: ListState,
    /// `Some(offset_from_thumb_top)` while a scrollbar drag is in progress.
    drag_offset: Rc<Cell<Option<Pixels>>>,
}

impl Default for VariableListScrollHandle {
    /// Empty list, [`ListAlignment::Top`], no overdraw.
    fn default() -> Self {
        Self::new(0)
    }
}

impl VariableListScrollHandle {
    /// Build a new handle.
    pub fn new(item_count: usize) -> Self {
        Self {
            state: ListState::new(item_count, ListAlignment::Top, px(0.0)),
            drag_offset: Rc::new(Cell::new(None)),
        }
    }

    /// Build a new handle with explicit alignment and overdraw.
    pub fn with_config(item_count: usize, alignment: ListAlignment, overdraw: Pixels) -> Self {
        Self {
            state: ListState::new(item_count, alignment, overdraw),
            drag_offset: Rc::new(Cell::new(None)),
        }
    }

    /// Measure every row after each [`Self::reset`], instead of only the rows
    /// currently on screen.
    #[must_use]
    pub fn measure_all(self) -> Self {
        Self {
            state: self.state.measure_all(),
            drag_offset: self.drag_offset,
        }
    }

    /// Reset to a new item count.
    pub fn reset(&self, item_count: usize) {
        self.state.reset(item_count);
    }

    /// Scroll so the item at `ix` is fully visible.
    pub fn scroll_to_item(&self, ix: usize) {
        self.state.scroll_to_reveal_item(ix);
    }

    /// Access the underlying [`ListState`] for less-common operations
    /// (splicing, scroll handlers, follow-tail mode).
    pub fn as_list_state(&self) -> &ListState {
        &self.state
    }
}

/// Lazy-rendered list of variable-height rows.
#[derive(IntoElement)]
#[must_use = "VariableList does nothing unless rendered"]
pub struct VariableList {
    scroll_handle: VariableListScrollHandle,
    render_item: Option<Box<RenderItemFn>>,
    show_scrollbar: bool,
    style: StyleRefinement,
}

impl VariableList {
    /// Build a new variable-height list.
    pub fn new(
        handle: VariableListScrollHandle,
        render_item: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            scroll_handle: handle,
            render_item: Some(Box::new(render_item)),
            show_scrollbar: false,
            style: StyleRefinement::default(),
        }
    }

    /// Overlay a themed scrollbar on the right edge of the list.
    pub fn scrollbar(mut self) -> Self {
        self.show_scrollbar = true;
        self
    }
}

impl Styled for VariableList {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for VariableList {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let render_item = self.render_item.take().expect("VariableList::render_item");
        let mut inner = list(self.scroll_handle.state.clone(), render_item);
        *inner.style() = self.style;

        if !self.show_scrollbar {
            return div().size_full().child(inner).into_any_element();
        }
        inner = inner.pr(scrollbar_thickness());

        let handle = self.scroll_handle;
        let scroll = -handle.state.scroll_px_offset_for_scrollbar().y;
        div()
            .id("variable-list-wrapper")
            .size_full()
            .relative()
            .on_mouse_move(on_drag_move(handle.clone()))
            .on_mouse_up(MouseButton::Left, on_drag_end(handle.clone()))
            .child(inner)
            .children(track(handle, scroll, cx).map(|track| track.top(px(0.0)).h_full()))
            .into_any_element()
    }
}

impl ScrollTarget for VariableListScrollHandle {
    fn viewport(&self) -> Bounds<Pixels> {
        self.state.viewport_bounds()
    }

    fn content_height(&self) -> Pixels {
        self.state.viewport_bounds().size.height + self.state.max_offset_for_scrollbar().y
    }

    fn set_scroll(&self, scroll: Pixels) {
        self.state
            .set_offset_from_scrollbar(Point::new(px(0.0), -scroll));
    }

    fn drag(&self) -> &Cell<Option<Pixels>> {
        &self.drag_offset
    }

    fn drag_started(&self) {
        self.state.scrollbar_drag_started();
    }

    fn drag_ended(&self) {
        self.state.scrollbar_drag_ended();
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, FocusHandle, KeyDownEvent, Render, TestAppContext, prelude::*};

    use super::*;
    use crate::components::list::step_selection;

    const ROWS: usize = 52;

    struct Rows {
        list: VariableListScrollHandle,
        selected: usize,
        focus: FocusHandle,
    }

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let selected = self.selected;
            div()
                .w(px(400.0))
                .h(px(600.0))
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    let down = event.keystroke.key == "down";
                    this.selected = step_selection(Some(this.selected), ROWS, down, |_| true)
                        .expect("the list has rows");
                    this.list.scroll_to_item(this.selected);
                    cx.notify();
                }))
                .child(
                    VariableList::new(self.list.clone(), move |ix, _, _| {
                        div()
                            .h(px(36.0))
                            .when(ix == selected, |row| {
                                row.debug_selector(|| "selected".into())
                            })
                            .into_any_element()
                    })
                    .size_full(),
                )
        }
    }

    #[gpui::test]
    fn the_selected_row_stays_in_view(cx: &mut TestAppContext) {
        let list = VariableListScrollHandle::new(ROWS);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            Rows {
                list: list.clone(),
                selected: 0,
                focus,
            }
        });
        let mut assert_in_view = |key: &str, row: usize| {
            cx.simulate_keystrokes(key);
            let view = list.viewport();
            let bounds = cx.debug_bounds("selected");
            assert!(
                bounds.is_some_and(|row| row.top() >= view.top() && row.bottom() <= view.bottom()),
                "row {row} at {bounds:?} is outside {view:?}"
            );
        };
        for row in 1..ROWS {
            assert_in_view("down", row);
        }
        assert_in_view("down", 0);
        assert_in_view("up", ROWS - 1);
    }
}
