//! Status bar using layer shell for Wayland.
//!
//! This module provides a configurable shell bar for any screen edge.

use futures::StreamExt;
use futures_signals::map_ref;
use futures_signals::signal::SignalExt;
use gpui::{AnyElement, App, Context, DisplayId, Pixels, Size, Task, Window, prelude::*, px};
use ui::ActiveTheme;
use ui::patterns::bar::parts;

use super::config::{BarItem, BarStyle};
use super::modules::{self, BarCtx, Widget};
use crate::config::{ActiveConfig, ConfigSignals};
use crate::state::watch;
use crate::windows::{Placement, ShellWindows, SurfaceKind, edge_anchor};
use ui::patterns::BarEdge;

/// One of the bar's three widget lists, kept with the entries it was built from.
struct Section {
    items: Vec<BarItem>,
    /// One list per entry: what shares a bubble.
    groups: Vec<Vec<Widget>>,
}

impl Section {
    fn new(items: &[BarItem], ctx: &BarCtx, cx: &mut Context<Bar>) -> Self {
        let groups: Vec<Vec<Widget>> = items
            .iter()
            .map(|item| modules::build_many(item.names(), ctx, cx))
            .filter(|group| !group.is_empty())
            .collect();
        for widget in groups.iter().flatten() {
            widget.observe_in(cx);
        }
        Self {
            items: items.to_vec(),
            groups,
        }
    }

    /// Rebuild only when the list changed, so untouched widgets keep their state.
    fn sync(&mut self, items: &[BarItem], ctx: &BarCtx, cx: &mut Context<Bar>) {
        if self.items != items {
            *self = Self::new(items, ctx, cx);
        }
    }

    /// Hand every widget its current placement.
    fn place(&self, ctx: &BarCtx, cx: &mut Context<Bar>) {
        for widget in self.groups.iter().flatten() {
            widget.set_ctx(ctx, cx);
        }
    }

    /// One segment per entry, in every style; the style only decides what
    /// the segment paints.
    fn render(&self, ctx: &BarCtx, shrink: bool, cx: &App) -> Vec<AnyElement> {
        let entries = self
            .groups
            .iter()
            .map(|group| group.iter().map(|widget| widget.member(cx)).collect())
            .collect();
        parts::section(ctx, entries, shrink)
    }
}

/// The main bar view.
struct Bar {
    position: BarEdge,
    start: Section,
    center: Section,
    end: Section,
}

impl Bar {
    /// Create a bar with configuration.
    fn new(cx: &mut Context<Self>) -> Self {
        let config = cx.config().bar.clone();
        let ctx = config.spec().ctx(cx.theme());
        let bar = ConfigSignals::global(cx).bar.signal_cloned();
        watch(cx, bar, |this, bar, cx| {
            let ctx = bar.spec().ctx(cx.theme());
            this.start.sync(&bar.start, &ctx, cx);
            this.center.sync(&bar.center, &ctx, cx);
            this.end.sync(&bar.end, &ctx, cx);
            cx.notify();
        });

        Self {
            position: config.position,
            start: Section::new(&config.start, &ctx, cx),
            center: Section::new(&config.center, &ctx, cx),
            end: Section::new(&config.end, &ctx, cx),
        }
    }
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(cx.theme().font_size());

        // Config and theme changes both land here, so this is where every
        // widget learns about its new placement.
        let spec = cx.config().bar_spec();
        let ctx = spec.ctx(cx.theme());
        for section in [&self.start, &self.center, &self.end] {
            section.place(&ctx, cx);
        }

        // The window keeps its edge until the layout signal reopens it.
        let edge = self.position;
        ui::patterns::BarSpec { edge, ..spec }
            .surface(&ctx, cx.theme().tokens())
            .start(self.start.render(&ctx, false, cx))
            .center(self.center.render(&ctx, true, cx))
            .end(self.end.render(&ctx, false, cx))
    }
}

/// Where the bar window goes on `display_id`.
fn placement(display_id: Option<DisplayId>, cx: &App) -> Placement {
    // The bar spans the screen on its long axis, so it needs the real
    // logical screen extent. `PlatformDisplay::bounds()` does not give it:
    // gpui derives those from the integer `wl_output.scale`, and Wayland's
    // core output protocol carries no fractional scale, so a screen at 1.5
    // advertises 2 and gpui reports two thirds of the true size - which
    // left the bar covering 75% of the screen.
    //
    // Requesting 0 on the spanned axis and letting the compositor stretch
    // between the anchors would be the protocol-blessed alternative, but
    // gpui sets a `wp_viewport` destination from these bounds before the
    // configure arrives, and a zero there is a protocol error.
    let extent = crate::state::display_extent(display_id, cx);
    let bar = &cx.config().bar;
    let half = f32::from(crate::state::max_zone(display_id, bar.is_vertical(), cx));
    // A floating bar keeps `gap` from every edge, so it is that much shorter at both ends.
    let (gap, thickness) = bar.fit(half);
    let thickness = px(thickness);
    let length = |extent: Pixels| (extent - px(gap * 2.)).max(px(1.));
    Placement {
        size: if bar.is_vertical() {
            Size::new(thickness, length(extent.height))
        } else {
            Size::new(length(extent.width), thickness)
        },
        anchor: edge_anchor(bar.position, None),
        margin: (gap > 0.).then_some((px(gap), px(gap), px(gap), px(gap))),
        // Compositors add the margin on the anchored edge to this zone.
        exclusive_zone: Some(thickness),
    }
}

/// What reopens the frame, bar and dock windows: their anchors, exclusive
/// zones, margins and outputs. Each window applies the rest in place.
#[derive(PartialEq)]
struct EdgeLayout {
    frame: crate::frame::Layout,
    bar: (BarEdge, f32, f32, Option<f32>),
    dock: crate::dock::Layout,
}

impl EdgeLayout {
    fn new(config: &crate::config::Config) -> Self {
        let bar = &config.bar;
        let spec = bar.spec();
        let gap = (bar.style == BarStyle::Floating).then(|| spec.floating_gap());
        Self {
            frame: crate::frame::Layout::new(config),
            bar: (bar.position, spec.size(), spec.depth(), gap),
            dock: crate::dock::Layout::new(&config.dock),
        }
    }
}

/// Open the frame, bar and dock, and reopen them when their layout changes.
pub fn init(cx: &mut App) {
    let signals = ConfigSignals::global(cx);
    let changes = map_ref! {
        let _bar = signals.bar.signal_cloned(),
        let _dock = signals.dock.signal_cloned(),
        let _frame = signals.frame.signal_cloned(),
        let _panels = signals.panels.signal_cloned() => ()
    }
    .to_stream();

    cx.spawn(async move |cx| {
        // Small delay to allow Wayland to enumerate displays
        cx.background_executor()
            .timer(std::time::Duration::from_millis(100))
            .await;

        tracing::info!("Opening the edge windows");
        let (opening, mut current) =
            cx.update(|cx| (open_frame_and_bar(cx), EdgeLayout::new(cx.config())));
        opening.await;
        // The dock opens whether the bar did or not.
        cx.update(crate::dock::reload);

        let mut changes = Box::pin(changes.skip(1));
        while changes.next().await.is_some() {
            cx.update(|cx| {
                let next = EdgeLayout::new(cx.config());
                if next.frame != current.frame || next.bar != current.bar {
                    tracing::info!("Bar layout changed; reopening the edge windows");
                    reload(cx);
                } else if next.dock != current.dock {
                    tracing::info!("Dock layout changed; reopening dock windows");
                    crate::dock::reload(cx);
                }
                current = next;
            });
        }
    })
    .detach();
}

/// Reopen the shell's edge windows in layout order. Compositors hand out
/// exclusive zones in creation order (niri) or by layer (Hyprland), so the
/// frame's strips go first, then the bar, then the dock: each is laid out
/// inside what came before it.
pub fn reload(cx: &mut App) {
    let opening = open_frame_and_bar(cx);
    cx.spawn(async move |cx| {
        if opening.await {
            cx.update(crate::dock::reload);
        }
    })
    .detach();
}

/// Whether a bar opened.
fn open_frame_and_bar(cx: &mut App) -> Task<bool> {
    crate::frame::reopen(cx);
    let kind = SurfaceKind::BAR;
    ShellWindows::sync(cx, kind, kind.displays, placement, |_, cx| Bar::new(cx))
}
