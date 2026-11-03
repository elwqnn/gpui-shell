//! Active window widget displaying the title of the currently focused window.

mod config;
pub use config::ActiveWindowConfig;

use gpui::{AnyElement, Context, Window, prelude::*};
use services::CompositorState;
use ui::IconName;
use ui::patterns::IslandEnds;
use ui::patterns::bar::parts;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, BarWidgetShell, boxed, style};
use crate::config::ActiveConfig;
use crate::state::AppState;
use crate::state::watch;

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
    _compositor: services::CompositorSubscriber,
    state: CompositorState,
}

impl ActiveWindow {
    /// Create a new active window widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let compositor = AppState::compositor(cx).clone();
        let state = compositor.get();

        watch(cx, compositor.subscribe(), |this, new_state, cx| {
            this.state = new_state;
            cx.notify();
        });

        Self {
            _compositor: compositor,
            state,
        }
    }

    fn window_text(&self) -> &str {
        let Some(window) = self.state.active_window.as_ref() else {
            return "";
        };

        let title = window.title.trim();
        if !title.is_empty() {
            return title;
        }

        window.class.trim()
    }

    /// `com.mitchellh.ghostty` reads as `Ghostty`.
    fn app_name(&self) -> Option<String> {
        let class = self.state.active_window.as_ref()?.class.trim();
        let last = class.rsplit('.').next().filter(|last| !last.is_empty())?;
        let mut chars = last.chars();
        let first = chars.next()?;
        Some(first.to_uppercase().chain(chars).collect())
    }

    /// Substring to icon, in match order.
    ///
    /// Brand marks first, then the "what it *is*" fallbacks - an editor we
    /// don't have a logo for is still a `<>`, a terminal is still a prompt.
    /// Order carries real weight here: the haystack is class *and* title, so
    /// a generic needle like "code" would otherwise swallow any window whose
    /// title merely mentions it.
    const WINDOW_ICON_HINTS: &[(&str, IconName)] = &[
        ("firefox", IconName::Firefox),
        // "chromium" does not contain "chrome", so both spellings are needed.
        ("chrome", IconName::Chrome),
        ("chromium", IconName::Chrome),
        ("telegram", IconName::Telegram),
        ("discord", IconName::Discord),
        ("vesktop", IconName::Discord),
        ("slack", IconName::Slack),
        ("spotify", IconName::Spotify),
        ("thunderbird", IconName::Thunderbird),
        ("alacritty", IconName::Alacritty),
        ("wezterm", IconName::Wezterm),
        ("neovim", IconName::Neovim),
        ("nvim", IconName::Neovim),
        // Zed's app id, not a bare "zed": that is a substring of "optimized"
        // and "analyzed", which any editor could have in a window title.
        ("dev.zed", IconName::Zed),
        ("code", IconName::VisualStudioCode),
        ("kitty", IconName::SquareTerminal),
        ("ghostty", IconName::SquareTerminal),
        ("foot", IconName::SquareTerminal),
        ("terminal", IconName::SquareTerminal),
        ("nautilus", IconName::Folder),
        ("thunar", IconName::Folder),
        ("dolphin", IconName::Folder),
        ("files", IconName::Folder),
    ];

    /// Icon for the focused window, keyed off its class/title.
    ///
    /// Anything unrecognised falls back to a generic window.
    fn window_icon(&self) -> Option<IconName> {
        let window = self.state.active_window.as_ref()?;
        let haystack = format!(
            "{} {}",
            window.class.to_lowercase(),
            window.title.to_lowercase()
        );

        Some(
            Self::WINDOW_ICON_HINTS
                .iter()
                .find(|(needle, _)| haystack.contains(needle))
                .map_or(IconName::Globe, |&(_, icon)| icon),
        )
    }

    fn has_window_content(&self) -> bool {
        !self.window_text().is_empty()
    }
}

impl BarWidget for ActiveWindow {
    fn shell(&self) -> BarWidgetShell {
        if self.has_window_content() {
            BarWidgetShell::Standard
        } else {
            BarWidgetShell::Hidden
        }
    }

    fn ends(&self) -> IslandEnds {
        IslandEnds::TITLE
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
