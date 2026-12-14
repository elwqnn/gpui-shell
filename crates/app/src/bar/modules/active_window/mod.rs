//! Active window widget displaying the title of the currently focused window.

mod config;
pub use config::ActiveWindowConfig;

use gpui::{AnyElement, Context, Window, prelude::*};
use services::CompositorState;
use ui::IconName;
use ui::patterns::Chrome;
use ui::patterns::bar::parts;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::ActiveConfig;
use crate::state::{AppState, Watched};
use crate::status::identity::{self, Kind};

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "ActiveWindow",
            aliases: &["WindowTitle"],
            label: "Active window",
            description: "Title of the focused window.",
            icon: IconName::Layout,
        },
        |cx| boxed(cx, ActiveWindow::new),
    )
}

/// Widget that displays the currently focused window's title.
pub struct ActiveWindow {
    state: Watched<CompositorState>,
}

impl ActiveWindow {
    /// Create a new active window widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: Watched::new(cx, AppState::compositor, |this| &mut this.state),
        }
    }

    fn window_text(&self) -> &str {
        let Some(window) = self.state.active_window() else {
            return "";
        };

        let title = window.title.trim();
        if !title.is_empty() {
            return title;
        }

        window.app_id.trim()
    }

    /// `com.mitchellh.ghostty` reads as `Ghostty`.
    fn app_name(&self) -> Option<String> {
        let class = self.state.active_window()?.app_id.trim();
        let last = class.rsplit('.').next().filter(|last| !last.is_empty())?;
        let mut chars = last.chars();
        let first = chars.next()?;
        Some(first.to_uppercase().chain(chars).collect())
    }

    /// Keyed off class and title; anything unrecognised is a generic window.
    fn window_icon(&self) -> Option<IconName> {
        let window = self.state.active_window()?;
        let haystack = format!("{} {}", window.app_id, window.title);
        Some(identity::icon(&[Kind::App], &[&haystack], IconName::Globe))
    }

    fn has_window_content(&self) -> bool {
        !self.window_text().is_empty()
    }
}

impl BarWidget for ActiveWindow {
    fn chrome(&self) -> Chrome {
        Chrome::TITLE.hidden(!self.has_window_content())
    }

    fn render_vertical(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, cx)
    }

    fn render_horizontal(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, cx)
    }
}

impl ActiveWindow {
    fn render(&self, ctx: &BarCtx, cx: &mut Context<Self>) -> AnyElement {
        let config = &cx.config().bar.modules.active_window;
        let app = self.app_name();
        let title = match config.max_length {
            0 => self.window_text().to_string(),
            max => style::fit_words(self.window_text(), max),
        };
        // A vertical bar shows the icon alone, so it always shows it.
        let icon = (config.show_app_icon || ctx.vertical)
            .then(|| self.window_icon())
            .flatten();
        parts::window_title(ctx, icon, app.map(Into::into), title.into())
            .id("active-window")
            .into_any_element()
    }
}
