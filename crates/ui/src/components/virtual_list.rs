//! VirtualList - lazy-rendered scrollable list of uniform-height items.
//!
//! Thin wrapper around [`gpui::uniform_list`], adding a builder surface,
//! one-call scrollbar attachment through [`UniformListDecoration`], and a
//! [`VirtualListScrollHandle`] that bundles the gpui scroll handle with the
//! drag state and padded bounds the scrollbar needs.
//!
//! Variable-height rows belong in [`VariableList`](super::variable_list::VariableList).
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Stateful, Styled, UniformListDecoration, UniformListScrollHandle,
    Window, div, uniform_list,
};

use super::scroll_metrics::{ScrollTarget, on_drag_end, on_drag_move, scrollbar_thickness, track};

pub use gpui::ScrollStrategy;

/// Scroll handle for a [`VirtualList`]. Clones share state.
#[derive(Clone, Default)]
pub struct VirtualListScrollHandle {
    inner: UniformListScrollHandle,
    /// `Some(offset_from_thumb_top)` while a scrollbar drag is in progress.
    drag_offset: Rc<Cell<Option<Pixels>>>,
    /// Padded viewport bounds (where items are drawn), captured each frame by
    /// the scrollbar decoration.
    viewport: Rc<Cell<Bounds<Pixels>>>,
    /// Content height of the last drawn frame. Zero means "unknown".
    content_height: Rc<Cell<Pixels>>,
}

impl VirtualListScrollHandle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Scroll the list so that the given item index is visible.
    pub fn scroll_to_item(&self, ix: usize, strategy: ScrollStrategy) {
        self.inner.scroll_to_item(ix, strategy);
    }

    /// Access the underlying gpui handle (e.g. for less-common methods like
    /// `scroll_to_item_strict`).
    pub fn as_uniform(&self) -> &UniformListScrollHandle {
        &self.inner
    }
}

/// Lazy-rendered list of uniform-height items.
#[must_use = "VirtualList does nothing unless rendered"]
pub struct VirtualList {
    inner: gpui::UniformList,
    scroll_handle: Option<VirtualListScrollHandle>,
    show_scrollbar: bool,
}

impl VirtualList {
    /// Build a new virtual list.
    pub fn new<R>(
        id: impl Into<ElementId>,
        item_count: usize,
        render_items: impl 'static + Fn(Range<usize>, &mut Window, &mut App) -> Vec<R>,
    ) -> Self
    where
        R: IntoElement,
    {
        Self {
            inner: uniform_list(id, item_count, render_items),
            scroll_handle: None,
            show_scrollbar: false,
        }
    }

    /// Attach a scroll handle.
    pub fn track_scroll(mut self, handle: VirtualListScrollHandle) -> Self {
        self.inner = self.inner.track_scroll(&handle.inner);
        self.scroll_handle = Some(handle);
        self
    }

    /// Overlay a themed scrollbar on the right edge of the list.
    pub fn scrollbar(mut self) -> Self {
        if self.scroll_handle.is_none() {
            let handle = VirtualListScrollHandle::default();
            self.inner = self.inner.track_scroll(&handle.inner);
            self.scroll_handle = Some(handle);
        }
        let handle = self.scroll_handle.clone().unwrap();
        self.inner = self
            .inner
            .pr(scrollbar_thickness())
            .with_decoration(VirtualListScrollbar { handle });
        self.show_scrollbar = true;
        self
    }

    /// Pick which item is measured to determine uniform row height.
    pub fn width_from_item(mut self, item_index: Option<usize>) -> Self {
        self.inner = self.inner.with_width_from_item(item_index);
        self
    }
}

impl Styled for VirtualList {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.inner.style()
    }
}

impl IntoElement for VirtualList {
    type Element = Stateful<Div>;

    fn into_element(self) -> Self::Element {
        let Self {
            inner,
            scroll_handle,
            show_scrollbar,
        } = self;

        let wrapper = div().id("virtual-list-wrapper").size_full();

        if show_scrollbar {
            let handle = scroll_handle.expect("scrollbar attaches a handle");
            wrapper
                .on_mouse_move(on_drag_move(handle.clone()))
                .on_mouse_up(MouseButton::Left, on_drag_end(handle))
                .child(inner)
        } else {
            wrapper.child(inner)
        }
    }
}

impl ScrollTarget for VirtualListScrollHandle {
    fn viewport(&self) -> Bounds<Pixels> {
        self.viewport.get()
    }

    fn content_height(&self) -> Pixels {
        self.content_height.get()
    }

    fn set_scroll(&self, scroll: Pixels) {
        let base = self.inner.0.borrow().base_handle.clone();
        let mut off = base.offset();
        off.y = -scroll;
        base.set_offset(off);
    }

    fn drag(&self) -> &Cell<Option<Pixels>> {
        &self.drag_offset
    }
}

struct VirtualListScrollbar {
    handle: VirtualListScrollHandle,
}

impl UniformListDecoration for VirtualListScrollbar {
    fn compute(
        &self,
        _visible_range: Range<usize>,
        bounds: Bounds<Pixels>,
        scroll_offset: Point<Pixels>,
        item_height: Pixels,
        item_count: usize,
        _window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let content_px = item_height * item_count as f32;
        self.handle.viewport.set(Bounds {
            origin: Point::new(bounds.origin.x, bounds.top() - scroll_offset.y),
            size: bounds.size,
        });
        self.handle.content_height.set(content_px);

        let Some(track) = track(self.handle.clone(), -scroll_offset.y, cx) else {
            return div().size_0().into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(track.top(-scroll_offset.y).h(bounds.size.height))
            .into_any_element()
    }
}
