//! MPRIS panel with a list of players and transport controls.

use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, ScrollHandle, Window, prelude::*};
use services::{
    MprisCommand, MprisData, MprisPlayerData, MprisSubscriber, PlaybackStatus, PlayerCommand,
};
use ui::image_source;
use ui::patterns::Handler;
use ui::patterns::media::{MediaPanel, MediaPlayer, PlayerControls, PlayerStatus};

use crate::config::{ActiveConfig, Config};
use crate::state::watch;

/// Panel content for controlling media players exposed via MPRIS.
pub struct MprisPanel {
    subscriber: MprisSubscriber,
    data: MprisData,
    scroll: ScrollHandle,
}

impl MprisPanel {
    pub fn new(subscriber: MprisSubscriber, cx: &mut Context<Self>) -> Self {
        let data = subscriber.get();

        watch(cx, subscriber.subscribe(), |this, data, cx| {
            this.data = data;
            cx.notify();
        });
        tick_while_playing(cx, |this| &this.data);

        Self {
            subscriber,
            data,
            scroll: ScrollHandle::new(),
        }
    }

    fn command(&self, service: &str, command: PlayerCommand) -> Handler {
        let subscriber = self.subscriber.clone();
        let service_name = service.to_string();
        Rc::new(move |_, _| {
            subscriber.dispatch(MprisCommand {
                service_name: service_name.clone(),
                command,
            })
        })
    }

    fn player(&self, player: &MprisPlayerData, show_cover: bool) -> MediaPlayer {
        let metadata = player.metadata.as_ref();
        let title = metadata
            .and_then(|m| m.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| player.name());
        let artist = metadata
            .and_then(|m| m.artists.as_ref())
            .map(|a| a.join(", "))
            .filter(|a| !a.is_empty());
        let (position_us, duration_us) = match (player.position_us(), player.duration_us) {
            (Some(position), Some(duration)) if duration > 0 => (position, duration),
            _ => (0, 0),
        };
        let volume = player.volume.unwrap_or(0.0);
        let service = player.service.as_str();
        MediaPlayer {
            id: player.service.clone().into(),
            title: title.into(),
            artist: artist.map(Into::into),
            source: player.name().into(),
            status: match player.state {
                PlaybackStatus::Playing => PlayerStatus::Playing,
                PlaybackStatus::Paused => PlayerStatus::Paused,
                PlaybackStatus::Stopped => PlayerStatus::Stopped,
            },
            cover: player
                .art_url
                .as_deref()
                .filter(|_| show_cover)
                .map(image_source),
            position_us,
            duration_us,
            volume: player.volume,
            controls: player.can_control.then(|| PlayerControls {
                on_previous: self.command(service, PlayerCommand::Prev),
                on_play_pause: self.command(service, PlayerCommand::PlayPause),
                on_next: self.command(service, PlayerCommand::Next),
                on_volume_down: self.command(service, PlayerCommand::Volume(volume - 5.0)),
                on_volume_up: self.command(service, PlayerCommand::Volume(volume + 5.0)),
            }),
        }
    }
}

/// Redraw once a second while a player with a known position is playing,
/// so the progress line moves between service updates.
pub(crate) fn tick_while_playing<V: 'static>(
    cx: &mut Context<V>,
    data: impl Fn(&V) -> &MprisData + 'static,
) {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let alive = this.update(cx, |this, cx| {
                let playing = data(this)
                    .players
                    .iter()
                    .any(|p| p.state == PlaybackStatus::Playing && p.position.is_some());
                if playing {
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        }
    })
    .detach();
}

impl Render for MprisPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show_cover = cx.config().bar.modules.mpris.show_cover;
        MediaPanel {
            scroll: self.scroll.clone(),
            opacity: Config::global(cx).panels.opacity,
            players: self
                .data
                .players
                .iter()
                .map(|player| self.player(player, show_cover))
                .collect(),
        }
    }
}
