//! MPRIS widget showing active media state and opening a players panel.

mod config;
pub use config::MprisConfig;

use gpui::{AnyElement, App, ClickEvent, Context, Pixels, Point, Window, prelude::*, px};
use services::{MprisData, PlaybackStatus};
use ui::patterns::IslandEnds;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, ButtonLike, ButtonStyle, Clickable, IconName};

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, BarWidgetShell, boxed};
use crate::config::{ActiveConfig, Config};
use crate::state::AppState;
use crate::state::watch;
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
    subscriber: services::MprisSubscriber,
    data: MprisData,
}

impl Mpris {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let subscriber = AppState::mpris(cx).clone();
        let data = subscriber.get();

        watch(cx, subscriber.subscribe(), |this, data, cx| {
            this.data = data;
            cx.notify();
        });

        Self { subscriber, data }
    }

    fn toggle_panel(&self, at: Point<Pixels>, window: &Window, cx: &mut App) {
        let subscriber = self.subscriber.clone();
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

        ShellWindows::toggle_panel(cx, window, "mpris", config, move |cx| {
            MprisPanel::new(subscriber, cx)
        });
    }

    fn primary_player(&self) -> Option<&services::MprisPlayerData> {
        self.data
            .players
            .iter()
            .find(|p| p.state == PlaybackStatus::Playing)
            .or_else(|| self.data.players.first())
    }

    fn icon(&self) -> IconName {
        match self.primary_player().map(|p| p.state) {
            Some(PlaybackStatus::Playing) => IconName::Play,
            Some(PlaybackStatus::Paused) => IconName::Pause,
            Some(PlaybackStatus::Stopped) => IconName::Stop,
            None => IconName::Stop,
        }
    }

    /// The track as `(title, artist)`: the title in full ink, the artist
    /// muted after it. A player with no metadata shows its name alone.
    fn label(&self) -> (String, Option<String>) {
        let Some(player) = self.primary_player() else {
            return ("No media".to_string(), None);
        };

        if let Some(metadata) = &player.metadata {
            let artist = metadata
                .artists
                .as_ref()
                .map(|artists| artists.join(", "))
                .filter(|artist| !artist.is_empty());
            match (&metadata.title, artist) {
                (Some(title), artist) if !title.is_empty() => return (title.clone(), artist),
                (_, Some(artist)) => return (artist, None),
                _ => {}
            }
        }

        (player.name(), None)
    }

    fn render(&self, ctx: &BarCtx, cx: &mut Context<Self>) -> AnyElement {
        let config = &cx.config().bar.modules.mpris;
        let (title, artist) = self.label();

        ButtonLike::new("mpris-widget")
            .style(ButtonStyle::Transparent)
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                this.toggle_panel(event.position(), window, cx);
            }))
            .child(parts::media(
                ctx,
                config.show_cover,
                Some(title.into()),
                artist.map(Into::into),
                self.icon(),
                px(config.max_width),
            ))
            .into_any_element()
    }
}

impl BarWidget for Mpris {
    fn is_interactive(&self) -> bool {
        true
    }

    fn shell(&self) -> BarWidgetShell {
        if self.data.players.is_empty() {
            BarWidgetShell::Hidden
        } else {
            BarWidgetShell::Standard
        }
    }

    fn ends(&self) -> IslandEnds {
        IslandEnds::MEDIA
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
