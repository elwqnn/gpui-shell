//! The bar widget contract and the host that renders one.
//!
//! A widget is an entity that renders with the [`BarCtx`] the bar hands it,
//! per orientation if it needs to. It declares its [`Chrome`] and the
//! bar's section draws it: the widget never builds a chip.

use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, Window, div};
use ui::IconName;
use ui::patterns::{BarCtx, Chrome, IslandMember, Shell};

use crate::bar::config::ModulesConfig;
use crate::launcher::modules::config::schema::Field;

/// What a bar widget renders. `Self` is an entity, so handlers come from
/// `cx.listener`; it never implements `Render`, the host does.
pub(crate) trait BarWidget: Sized + 'static {
    fn render(&mut self, ctx: &BarCtx, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;

    fn render_vertical(
        &mut self,
        ctx: &BarCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, window, cx)
    }

    fn render_horizontal(
        &mut self,
        ctx: &BarCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, window, cx)
    }

    /// The box the bar draws the widget in.
    fn chrome(&self) -> Chrome;
}

/// What the config calls a widget, and how the editor shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarWidgetMeta {
    /// The spelling the default config uses.
    pub name: &'static str,
    /// Older or shorter spellings that still parse.
    pub aliases: &'static [&'static str],
    pub label: &'static str,
    pub description: &'static str,
    pub icon: IconName,
}

impl BarWidgetMeta {
    pub fn matches(&self, name: &str) -> bool {
        self.name == name || self.aliases.contains(&name)
    }
}

/// A widget's `;cfg` row under bar widgets, given its label.
pub type BarWidgetSettings = fn(&'static str) -> Field<ModulesConfig>;

/// A widget the bar can build by name.
pub struct BarWidgetDescriptor {
    pub meta: BarWidgetMeta,
    pub settings: Option<BarWidgetSettings>,
    build: fn(&mut App) -> Box<dyn DynWidget>,
}

impl BarWidgetDescriptor {
    /// `build` is the widget's `new`, wrapped: `|cx| Box::new(cx.new(Clock::new))`.
    pub(crate) const fn new(
        meta: BarWidgetMeta,
        build: fn(&mut App) -> Box<dyn DynWidget>,
    ) -> Self {
        Self {
            meta,
            settings: None,
            build,
        }
    }

    pub(crate) const fn settings(mut self, settings: BarWidgetSettings) -> Self {
        self.settings = Some(settings);
        self
    }

    pub(crate) fn build(&'static self, ctx: BarCtx, cx: &mut App) -> Widget {
        let widget = (self.build)(cx);
        let host = cx.new(|cx| {
            widget.observe(cx);
            WidgetHost { widget, ctx }
        });
        Widget { host }
    }
}

/// `Box::new(cx.new(W::new))` as a descriptor's `build`.
pub(crate) fn boxed<W: BarWidget>(
    cx: &mut App,
    new: fn(&mut Context<W>) -> W,
) -> Box<dyn DynWidget> {
    Box::new(cx.new(new))
}

/// A widget entity with its type erased, so one host type serves them all.
pub(crate) trait DynWidget {
    fn render(&self, ctx: &BarCtx, window: &mut Window, cx: &mut App) -> AnyElement;
    fn chrome(&self, cx: &App) -> Chrome;
    /// Re-render the host when the widget notifies; the widget is not a view.
    fn observe(&self, cx: &mut Context<WidgetHost>);
}

impl<W: BarWidget> DynWidget for Entity<W> {
    fn render(&self, ctx: &BarCtx, window: &mut Window, cx: &mut App) -> AnyElement {
        self.update(cx, |widget, cx| {
            if ctx.vertical {
                widget.render_vertical(ctx, window, cx)
            } else {
                widget.render_horizontal(ctx, window, cx)
            }
        })
    }

    fn chrome(&self, cx: &App) -> Chrome {
        self.read(cx).chrome()
    }

    fn observe(&self, cx: &mut Context<WidgetHost>) {
        cx.observe(self, |_, _, cx| cx.notify()).detach();
    }
}

/// The view the bar places: owns the widget's [`BarCtx`].
pub(crate) struct WidgetHost {
    widget: Box<dyn DynWidget>,
    ctx: BarCtx,
}

impl WidgetHost {
    fn set_ctx(&mut self, ctx: &BarCtx, cx: &mut Context<Self>) {
        if self.ctx != *ctx {
            self.ctx = ctx.clone();
            cx.notify();
        }
    }
}

impl gpui::Render for WidgetHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.widget.chrome(cx).shell == Shell::Hidden {
            return div().into_any_element();
        }
        let ctx = self.ctx.clone();
        self.widget.render(&ctx, window, cx)
    }
}

/// A placed widget: the host that renders it.
pub struct Widget {
    host: Entity<WidgetHost>,
}

impl Widget {
    pub fn render(&self) -> AnyElement {
        self.host.clone().into_any_element()
    }

    pub(crate) fn member(&self, cx: &App) -> IslandMember {
        let chrome = self.host.read(cx).widget.chrome(cx);
        IslandMember::new(self.render(), chrome)
    }

    /// Redraw `view` when this widget changes, as its island may come or go.
    pub(crate) fn observe_in<V: 'static>(&self, cx: &mut Context<V>) {
        cx.observe(&self.host, |_, _, cx| cx.notify()).detach();
    }

    /// Hand the widget a new placement; a no-op when nothing changed.
    pub fn set_ctx(&self, ctx: &BarCtx, cx: &mut App) {
        self.host.update(cx, |host, cx| host.set_ctx(ctx, cx));
    }
}
