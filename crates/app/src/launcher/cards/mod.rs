//! The builtin cards of the home. The looks are in [`ui::patterns::cards`].

mod battery;
mod calendar;
mod clipboard;
mod clock;
mod commits;
mod focus;
mod kept;
mod network;
mod notifications;
mod now_playing;
mod system;
mod weather;
mod workspaces;

use std::rc::Rc;

use gpui::{AnyElement, App, AppContext, Context, Entity};
use ui::IconName;
use ui::patterns::cards::{CardButton, CardFace};

use super::Launcher;
use super::action::Action;

/// In `show`: each card of an extension that `show` does not name.
pub const EXTENSIONS: &str = "extensions";

/// Every builtin card. A new one is a file here and a line below.
pub static REGISTRY: [CardKind; 12] = [
    CardKind::of::<clock::ClockCard>(),
    CardKind::of::<calendar::CalendarCard>(),
    CardKind::of::<weather::WeatherCard>(),
    CardKind::of::<now_playing::NowPlayingCard>(),
    CardKind::of::<notifications::NotificationsCard>(),
    CardKind::of::<clipboard::ClipboardCard>(),
    CardKind::of::<workspaces::WorkspacesCard>(),
    CardKind::of::<system::SystemCard>(),
    CardKind::of::<network::NetworkCard>(),
    CardKind::of::<battery::BatteryCard>(),
    CardKind::of::<focus::FocusCard>(),
    CardKind::of::<commits::CommitsCard>(),
];

pub struct CardDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: IconName,
    pub description: &'static str,
}

/// A card of the home, built when the home first shows. A change that it
/// notifies draws the launcher again.
pub trait Card: Sized + 'static {
    const DESCRIPTOR: CardDescriptor;

    fn new(cx: &mut Context<Self>) -> Self;

    /// The presses, in the order of the digits.
    fn actions(&self, _cx: &App) -> Vec<Action> {
        Vec::new()
    }

    /// `buttons` has one button for each of [`Card::actions`], in that order.
    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, cx: &App) -> AnyElement;
}

pub trait CardHandle {
    fn actions(&self, cx: &App) -> Vec<Action>;
    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, cx: &App) -> AnyElement;
}

impl<C: Card> CardHandle for Entity<C> {
    fn actions(&self, cx: &App) -> Vec<Action> {
        self.read(cx).actions(cx)
    }

    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, cx: &App) -> AnyElement {
        self.read(cx).draw(face, buttons, cx)
    }
}

/// A line of [`REGISTRY`].
pub struct CardKind {
    pub meta: CardDescriptor,
    pub build: fn(&mut Context<Launcher>) -> Rc<dyn CardHandle>,
}

impl CardKind {
    pub const fn of<C: Card>() -> Self {
        Self {
            meta: C::DESCRIPTOR,
            build: |cx| {
                let card = cx.new(C::new);
                cx.observe(&card, |_, _, cx| cx.notify()).detach();
                Rc::new(card)
            },
        }
    }
}
