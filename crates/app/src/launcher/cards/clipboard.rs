use std::time::Duration;

use gpui::{AnyElement, App, Context, SharedString, prelude::*};
use services::{ClipContent, ClipEntry, ClipboardData};
use ui::patterns::cards::{self, CLIPBOARD_ROWS, CardButton, CardFace, ClipKind, ClipLine};
use ui::{IconName, format};

use super::{Card, CardDescriptor};
use crate::launcher::action::Action;
use crate::launcher::modules::clipboard::{color, copy_action, title};
use crate::state::{AppState, Watched};
use crate::task::{every, until_next};

pub struct ClipboardCard {
    clips: Watched<ClipboardData>,
}

impl Card for ClipboardCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "clipboard",
        name: "Clipboard",
        icon: IconName::GlyphDash,
        description: "The last three clips, to copy one again",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        // For the ages.
        let minute = || until_next(Duration::from_mins(1));
        every(cx, minute, |_, cx| cx.notify());
        Self {
            clips: Watched::new(cx, AppState::clipboard, |this| &mut this.clips),
        }
    }

    fn actions(&self, _: &App) -> Vec<Action> {
        self.shown()
            .map(|entry| copy_action(entry.id).title(format!("Copy {}", title(entry))))
            .collect()
    }

    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, _: &App) -> AnyElement {
        let clips = self.shown().zip(buttons).map(|(entry, button)| {
            let (kind, text) = clip(entry);
            ClipLine {
                kind,
                text,
                age: format::relative(entry.copied_at).into(),
                button,
            }
        });
        cards::ClipboardCard {
            face,
            clips: clips.collect(),
        }
        .into_any_element()
    }
}

impl ClipboardCard {
    fn shown(&self) -> impl Iterator<Item = &ClipEntry> {
        self.clips.entries.iter().take(CLIPBOARD_ROWS)
    }
}

fn clip(entry: &ClipEntry) -> (ClipKind, SharedString) {
    let title = title(entry);
    match &entry.content {
        ClipContent::Text(text) => (color(text).map_or(ClipKind::Text, ClipKind::Color), title),
        ClipContent::Files(_) => (ClipKind::Files, title),
        ClipContent::Image { width: 0, .. } => (ClipKind::Image, title),
        ClipContent::Image { width, height, .. } => {
            let text = format!("{title}, {width} × {height}");
            (ClipKind::Image, text.into())
        }
    }
}
