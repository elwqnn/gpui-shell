use gpui::{AnyElement, App, Context, SharedString, prelude::*};
use services::{MprisCommand, MprisData, MprisPlayerData, PlayerCommand, applications};
use ui::patterns::cards::{self, CardButton, CardFace, NowPlayingTrack};
use ui::{IconName, format, image_source};

use super::{Card, CardDescriptor};
use crate::bar::modules::mpris::tick_while_playing;
use crate::launcher::action::{Action, Outcome};
use crate::state::{AppState, Watched, launch};
use crate::status::media::NowPlaying;

pub struct NowPlayingCard {
    data: Watched<MprisData>,
}

impl Card for NowPlayingCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "now-playing",
        name: "Now playing",
        icon: IconName::GlyphTarget,
        description: "The track of the media player, and its controls",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        tick_while_playing(cx, |this| &this.data);
        Self {
            data: Watched::new(cx, AppState::mpris, |this| &mut this.data),
        }
    }

    fn actions(&self, cx: &App) -> Vec<Action> {
        match NowPlaying::primary(&self.data) {
            Some(now) if now.player.can_control => vec![
                control(now.player, PlayerCommand::Prev, "Previous Track"),
                control(now.player, PlayerCommand::PlayPause, now.toggle().0),
                control(now.player, PlayerCommand::Next, "Next Track"),
            ],
            Some(_) => Vec::new(),
            None => self.start_last(cx).into_iter().collect(),
        }
    }

    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, _: &App) -> AnyElement {
        look(face, &self.data, buttons).into_any_element()
    }
}

impl NowPlayingCard {
    fn start_last(&self, cx: &App) -> Option<Action> {
        let entry = self.data.last.as_ref()?.desktop_entry.as_deref()?;
        let app = applications::match_app_id(AppState::applications(cx).all(), entry)?;
        let id = app.desktop_id();
        Some(Action::new(format!("Start {}", app.name), move |_, cx| {
            launch(services::Target::App(id.clone()), cx);
            Outcome::Stay
        }))
    }
}

fn control(player: &MprisPlayerData, command: PlayerCommand, title: &'static str) -> Action {
    let command = MprisCommand {
        service_name: player.service.clone(),
        command,
    };
    Action::new(title, move |_, cx| {
        AppState::mpris(cx).dispatch(command.clone());
        Outcome::Stay
    })
}

fn look(face: CardFace, data: &MprisData, buttons: Vec<CardButton>) -> cards::NowPlayingCard {
    let Some(now) = NowPlaying::primary(data) else {
        let last = data.last.as_ref();
        return cards::NowPlayingCard {
            face,
            title: "Nothing playing".into(),
            detail: last
                .map(|last| format!("Last played: {}", last.title))
                .unwrap_or_default()
                .into(),
            track: None,
            buttons,
        };
    };
    let (played, time) = match now.progress() {
        Some((played, position, length)) => (played, format!("{position} / {length}").into()),
        None => {
            let position = now.player.position_us().filter(|position| *position > 0);
            let time = position.map(format::track_time).unwrap_or_default();
            (0., SharedString::from(time))
        }
    };
    cards::NowPlayingCard {
        face,
        title: now.heading().into(),
        detail: now.artist.clone().unwrap_or_default().into(),
        track: Some(NowPlayingTrack {
            cover: now.player.art_url.as_deref().map(image_source),
            playing: now.playing(),
            played,
            time,
        }),
        buttons,
    }
}

#[cfg(test)]
mod tests {
    use services::{LastPlayer, MprisPlayerMetadata, PlaybackPosition};

    use super::*;

    #[test]
    fn a_track_shows_its_time_and_an_empty_card_the_last_title() {
        let player = |duration_us| MprisPlayerData {
            metadata: Some(MprisPlayerMetadata {
                title: Some("Contact".into()),
                artists: Some(vec!["Daft Punk".into()]),
            }),
            duration_us,
            position: Some(PlaybackPosition {
                position_us: 161_000_000,
                observed_ms: 0,
            }),
            ..Default::default()
        };
        for (duration, played, time) in [
            (Some(322_000_000), 0.5, "2:41 / 5:22"),
            // A stream has no length.
            (None, 0., "2:41"),
        ] {
            let data = MprisData {
                players: vec![player(duration)],
                last: None,
            };
            let card = look(CardFace::default(), &data, Vec::new());
            assert_eq!((&*card.title, &*card.detail), ("Contact", "Daft Punk"));
            let track = card.track.unwrap();
            assert_eq!((track.played, &*track.time), (played, time));
        }

        for (last, detail) in [(None, ""), (Some("Contact"), "Last played: Contact")] {
            let last = last.map(|title| LastPlayer {
                title: title.into(),
                desktop_entry: None,
            });
            let data = MprisData {
                players: Vec::new(),
                last,
            };
            let card = look(CardFace::default(), &data, Vec::new());
            assert!(card.track.is_none());
            assert_eq!(&*card.detail, detail);
        }
    }
}
