//! MPRIS widget showing active media state and opening a players panel.

mod config;
pub use config::MprisConfig;

use gpui::{AnyElement, App, ClickEvent, Context, Pixels, Point, Window, prelude::*, px};
use services::MprisData;
use ui::IconName;
use ui::patterns::Chrome;
use ui::patterns::bar::parts;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::ActiveConfig;
use crate::launcher::modules::config::schema::Field;
use crate::state::{AppState, Watched};
use crate::status::Status;
use crate::status::media::NowPlaying;
use crate::windows::{PanelAnchor, PanelId, ShellWindows};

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
    .settings(|label| Field::nested("mpris", label, |m| &m.mpris, |m| &mut m.mpris))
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
        ShellWindows::toggle_panel(
            cx,
            window,
            PanelId::Mpris,
            PanelAnchor::Click(at),
            ui::patterns::media::panel_size,
            MprisPanel::new,
        );
    }
}

impl BarWidget for Mpris {
    fn render(&mut self, ctx: &BarCtx, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let config = &cx.config().bar.modules.mpris;
        // Hidden when there is no player.
        let Some(now) = NowPlaying::primary(&self.data) else {
            return gpui::Empty.into_any_element();
        };

        style::button(
            "mpris-widget",
            cx.listener(|this, event: &ClickEvent, window, cx| {
                this.toggle_panel(event.position(), window, cx);
            }),
        )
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

    fn chrome(&self) -> Chrome {
        Chrome::MEDIA.hidden(self.data.players.is_empty())
    }
}
