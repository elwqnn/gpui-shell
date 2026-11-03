//! Workspaces widget for displaying and switching compositor workspaces.

mod config;
pub use config::WorkspacesConfig;

use gpui::{AnyElement, Context, Pixels, Window, prelude::*, px};
use services::{CompositorCommand, CompositorState};
use ui::IconName;
use ui::patterns::IslandEnds;
use ui::patterns::bar::parts;

/// What one scroll-wheel line counts as, and the jitter a trackpad may
/// send without switching workspace. Input thresholds, not layout.
const SCROLL_LINE: Pixels = px(1.0);
const SCROLL_DEADZONE: Pixels = px(0.5);

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, BarWidgetShell, boxed};
use crate::state::AppState;
use crate::state::watch;

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "Workspaces",
            aliases: &[],
            label: "Workspaces",
            description: "Workspace switcher for the compositor.",
            icon: IconName::Layers,
        },
        |cx| boxed(cx, Workspaces::new),
    )
}

/// Workspaces widget that displays workspace indicators and allows switching.
pub struct Workspaces {
    compositor: services::CompositorSubscriber,
    state: CompositorState,
}

impl Workspaces {
    /// Create a new Workspaces widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let compositor = AppState::compositor(cx).clone();
        let state = compositor.get();

        watch(cx, compositor.subscribe(), |this, new_state, cx| {
            this.state = new_state;
            cx.notify();
        });

        Self { compositor, state }
    }

    /// Handle clicking on a workspace to focus it.
    fn focus_workspace(&self, workspace_id: i32) {
        self.compositor
            .dispatch(CompositorCommand::FocusWorkspace(workspace_id));
    }

    /// Resolve the compositor monitor name for the display this widget's
    /// window is on, so we only show that monitor's workspaces.
    ///
    /// Neither `Window::display()` nor display bounds/position nor ordinal
    /// list position are reliable here: gpui_linux derives `Window::display()`
    /// from `primary_output_scale()` (whichever output has the highest scale
    /// factor, unrelated to which output this layer-shell window is actually
    /// anchored to); every display's `bounds().origin` comes back as (0, 0)
    /// regardless of its real position; and `cx.displays()` isn't guaranteed
    /// to enumerate outputs in the same order as the compositor's own monitor
    /// list (confirmed to differ on at least one real setup, which silently
    /// swapped which bar controlled which monitor). Instead we match by
    /// identity: gpui_linux's `PlatformDisplay::uuid()` is a deterministic
    /// hash of the Wayland output's name (`Uuid::new_v5(NAMESPACE_DNS,
    /// name)`), so we look up the `DisplayId` this bar window was opened
    /// with (`crate::state::display_id_for_window`), and compare its uuid
    /// against the same hash computed from each compositor monitor's name.
    fn current_monitor_name(&self, window: &Window, cx: &gpui::App) -> Option<String> {
        let display_id = crate::state::display_id_for_window(window, cx)?;
        crate::state::monitor_for_display(Some(display_id), &self.state, cx).map(|m| m.name.clone())
    }

    /// Handle scrolling to switch workspaces.
    fn scroll_workspace(&self, direction: i32) {
        self.compositor
            .dispatch(CompositorCommand::ScrollWorkspace(direction));
    }

    fn render_cell(
        &self,
        ws: &services::Workspace,
        active_workspace_id: Option<i32>,
        ctx: &BarCtx,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let workspace_id = ws.id;
        let active = active_workspace_id == Some(ws.id);
        let hover = ctx.ink.hover;
        parts::workspace_cell(ctx, ws.index, active, ws.has_urgent && !active)
            .id(format!("workspace-{}", ws.id))
            .cursor_pointer()
            .when(!active, |el| el.hover(move |s| s.bg(hover)))
            .on_click(cx.listener(move |this, _, _, _| {
                this.focus_workspace(workspace_id);
            }))
            .into_any_element()
    }

    fn render(&self, ctx: &BarCtx, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let monitor_name = self.current_monitor_name(window, cx);

        // Prefer this monitor's own active tag over the compositor-wide
        // `active_workspace_id`, which only ever reflects whichever monitor
        // currently has focus - on multi-monitor setups that's a different
        // monitor from this bar's as soon as focus moves elsewhere, which
        // would otherwise make this bar lose (or misreport) its highlight.
        let active_workspace_id = monitor_name
            .as_deref()
            .and_then(|name| self.state.monitors.iter().find(|m| m.name == name))
            .map(|m| m.active_workspace_id)
            .filter(|&id| id >= 0)
            .or(self.state.active_workspace_id);

        parts::workspace_strip(ctx)
            .id("workspaces")
            .on_scroll(
                cx.listener(|this, event: &gpui::ScrollEvent, _window, _cx| {
                    let delta = event.delta.pixel_delta(SCROLL_LINE);
                    if delta.y.abs() > SCROLL_DEADZONE {
                        let direction = if delta.y > Pixels::ZERO { -1 } else { 1 };
                        this.scroll_workspace(direction);
                    }
                }),
            )
            .children(
                self.state
                    .workspaces
                    .iter()
                    .filter(|ws| !ws.is_special)
                    .filter(|ws| {
                        monitor_name
                            .as_deref()
                            .is_none_or(|name| ws.monitor == name)
                    })
                    .map(|ws| self.render_cell(ws, active_workspace_id, ctx, cx)),
            )
            .into_any_element()
    }
}

impl BarWidget for Workspaces {
    fn shell(&self) -> BarWidgetShell {
        BarWidgetShell::Group
    }

    fn ends(&self) -> IslandEnds {
        IslandEnds::WORKSPACES
    }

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
}
