use std::path::PathBuf;
use std::rc::Rc;

use gpui::{ScrollHandle, div};
use ui::patterns::Handler;
use ui::patterns::media::{MediaPanel, MediaPlayer, PANEL_WIDTH, PlayerControls, PlayerStatus};

use crate::prelude::*;

const SECOND: i64 = 1_000_000;

fn noop() -> Handler {
    Rc::new(|_, _| {})
}

fn controls() -> Option<PlayerControls> {
    Some(PlayerControls {
        on_previous: noop(),
        on_play_pause: noop(),
        on_next: noop(),
        on_volume_down: noop(),
        on_volume_up: noop(),
    })
}

fn player(
    source: &'static str,
    title: &'static str,
    artist: &'static str,
    status: PlayerStatus,
    (position, duration): (i64, i64),
) -> MediaPlayer {
    MediaPlayer {
        id: source.into(),
        title: title.into(),
        artist: Some(artist.into()),
        source: source.into(),
        status,
        cover: None,
        position_us: position * SECOND,
        duration_us: duration * SECOND,
        volume: None,
        controls: controls(),
    }
}

fn two_players() -> Vec<MediaPlayer> {
    vec![
        player(
            "Firefox",
            "Roygbiv",
            "Boards of Canada",
            PlayerStatus::Paused,
            (72, 151),
        ),
        MediaPlayer {
            cover: Some(
                PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/assets/demo/media_cover.svg"
                ))
                .into(),
            ),
            volume: Some(64.),
            ..player(
                "Spotify",
                "Contact",
                "Daft Punk",
                PlayerStatus::Playing,
                (161, 381),
            )
        },
    ]
}

fn no_controls() -> Vec<MediaPlayer> {
    vec![MediaPlayer {
        controls: None,
        ..player(
            "Chromium",
            "Big Buck Bunny",
            "Blender Foundation",
            PlayerStatus::Playing,
            (185, 596),
        )
    }]
}

struct MediaState {
    scroll: ScrollHandle,
    players: fn() -> Vec<MediaPlayer>,
}

impl Render for MediaState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(PANEL_WIDTH)).child(MediaPanel {
            scroll: self.scroll.clone(),
            opacity: None,
            players: (self.players)(),
        })
    }
}

fn media(players: fn() -> Vec<MediaPlayer>, cx: &mut App) -> AnyView {
    cx.new(|_| MediaState {
        scroll: ScrollHandle::new(),
        players,
    })
    .into()
}

pub fn two_players_story(_: &mut Window, cx: &mut App) -> AnyView {
    media(two_players, cx)
}

pub fn no_controls_story(_: &mut Window, cx: &mut App) -> AnyView {
    media(no_controls, cx)
}

pub fn empty(_: &mut Window, cx: &mut App) -> AnyView {
    media(Vec::new, cx)
}
