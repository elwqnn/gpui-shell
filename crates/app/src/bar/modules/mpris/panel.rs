//! MPRIS panel with a list of players and transport controls.

use std::time::Duration;

use gpui::{Context, ScrollHandle, Window, prelude::*};
use services::{
    MprisCommand, MprisData, MprisPlayerData, MprisSubscriber, Percent, PlaybackStatus,
    PlayerCommand,
};
use ui::image_source;
use ui::patterns::Handler;
use ui::patterns::media::{MediaPanel, MediaPlayer, PlayerControls};

use crate::config::ActiveConfig;
use crate::state::{AppState, Command, Watched};
use crate::status::media::NowPlaying;

/// Panel content for controlling media players exposed via MPRIS.
pub struct MprisPanel {
    subscriber: MprisSubscriber,
    data: Watched<MprisData>,
    scroll: ScrollHandle,
}

impl MprisPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        tick_while_playing(cx, |this| &this.data);
        Self {
            subscriber: AppState::mpris(cx).clone(),
            data: Watched::new(cx, AppState::mpris, |this| &mut this.data),
            scroll: ScrollHandle::new(),
        }
    }

    fn command(&self, player: &MprisPlayerData, command: PlayerCommand) -> Handler {
        self.subscriber.command(MprisCommand {
            service_name: player.service.clone(),
            command,
        })
    }

    fn player(&self, player: &MprisPlayerData, show_cover: bool) -> MediaPlayer {
        let now = NowPlaying::new(player);
        MediaPlayer {
            id: player.service.clone().into(),
            title: now.heading().into(),
            artist: now.artist.clone().map(Into::into),
            source: player.name().into(),
            playing: now.playing(),
            status: now.status(),
            cover: player
                .art_url
                .as_deref()
                .filter(|_| show_cover)
                .map(image_source),
            position_us: player.position_us().unwrap_or(0),
            duration_us: player.duration_us.unwrap_or(0),
            volume: player.volume.map(Percent::get),
            controls: player.can_control.then(|| PlayerControls {
                on_previous: self.command(player, PlayerCommand::Prev),
                on_play_pause: self.command(player, PlayerCommand::PlayPause),
                on_next: self.command(player, PlayerCommand::Next),
                on_volume_down: self.command(player, PlayerCommand::Volume(now.volume(false))),
                on_volume_up: self.command(player, PlayerCommand::Volume(now.volume(true))),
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
    crate::task::every(
        cx,
        || Duration::from_secs(1),
        move |this, cx| {
            let playing = data(this)
                .players
                .iter()
                .any(|p| p.state == PlaybackStatus::Playing && p.position.is_some());
            if playing {
                cx.notify();
            }
        },
    );
}

impl Render for MprisPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show_cover = cx.config().bar.modules.mpris.show_cover;
        let mut players: Vec<_> = self.data.players.iter().collect();
        players.sort_by_key(|player| player.state);
        MediaPanel {
            scroll: self.scroll.clone(),
            players: players
                .into_iter()
                .map(|player| self.player(player, show_cover))
                .collect(),
        }
    }
}
