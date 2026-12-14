//! MPRIS widget showing active media state and opening a players panel.

mod config;
pub use config::MprisConfig;

use gpui::{AnyElement, App, ClickEvent, Context, Pixels, Point, Window, prelude::*, px};
use services::MprisData;
use ui::patterns::Chrome;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, ButtonLike, ButtonStyle, Clickable, IconName};

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed};
use crate::config::{ActiveConfig, Config};
use crate::state::{AppState, Watched};
use crate::status::Status;
use crate::status::media::NowPlaying;
use crate::windows::{PanelConfig, PanelSize, ShellWindows, panel_placement_from_event};

mod panel;
pub use panel::MprisPanel;
pub(crate) use panel::tick_while_playing;

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "Mpris",
            aliases: &["Media", "Player"],
            label: "Media",
            description: "Now-playing controls for media players.",
            icon: IconName::Music,
        },
        |cx| boxed(cx, Mpris::new),
    )
}

/// Bar widget for media status and controls.
pub struct Mpris {
    data: Watched<MprisData>,
}

impl Mpris {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            data: Watched::new(cx, AppState::mpris, |this| &mut this.data),
        }
    }

    fn toggle_panel(&self, at: Point<Pixels>, window: &Window, cx: &mut App) {
        let config = Config::global(cx);
        let size = PanelSize::fit_height(|| {
            gpui::size(
                ui::dimension(|s| s.media_width),
                ui::dimension(|s| s.media_max_height),
            )
        });
        let (anchor, margin) =
            panel_placement_from_event(config.bar.position, at, window, cx, size.initial());
        let config = PanelConfig {
            size,
            anchor,
            margin,
            namespace: "mpris-panel".to_string(),
        };

        ShellWindows::toggle_panel(cx, window, "mpris", config, MprisPanel::new);
    }

    fn render(&self, ctx: &BarCtx, cx: &mut Context<Self>) -> AnyElement {
        let config = &cx.config().bar.modules.mpris;
        // Hidden when there is no player.
        let Some(now) = NowPlaying::primary(&self.data) else {
            return gpui::Empty.into_any_element();
        };

        ButtonLike::new("mpris-widget")
            .style(ButtonStyle::Transparent)
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                this.toggle_panel(event.position(), window, cx);
            }))
            .child(parts::media(
                ctx,
                config.show_cover,
                Some(now.heading().into()),
                now.artist.clone().map(Into::into),
                now.player.state.icon(),
                px(config.max_width),
            ))
            .into_any_element()
    }
}

impl BarWidget for Mpris {
    fn chrome(&self) -> Chrome {
        Chrome::MEDIA.hidden(self.data.players.is_empty())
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
