use std::time::{Duration, UNIX_EPOCH};

use gpui::{AnyElement, App, Context, prelude::*};
use services::{Notification, NotificationCommand, NotificationData};
use ui::patterns::cards::{self, CardButton, CardFace, NotificationLine, NotificationsBody};
use ui::{IconName, format};

use super::{Card, CardDescriptor};
use crate::launcher::action::{Action, Outcome};
use crate::state::{AppState, Watched};
use crate::task::{every, until_next};

const ROWS: usize = 3;
/// More than a card can show.
const TEXT_CHARS: usize = 120;

pub struct NotificationsCard {
    data: Watched<NotificationData>,
}

impl Card for NotificationsCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "notifications",
        name: "Notifications",
        icon: IconName::GlyphEye,
        description: "The last notifications, or do not disturb",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        // For the ages.
        let minute = || until_next(Duration::from_mins(1));
        every(cx, minute, |_, cx| cx.notify());
        Self {
            data: Watched::new(cx, AppState::notification, |this| &mut this.data),
        }
    }

    fn actions(&self, _: &App) -> Vec<Action> {
        press(&self.data)
            .map(|(title, command)| {
                Action::new(title, move |_, cx| {
                    AppState::notification(cx).dispatch(command.clone());
                    Outcome::Stay
                })
            })
            .into_iter()
            .collect()
    }

    fn draw(&self, face: CardFace, buttons: Vec<CardButton>, _: &App) -> AnyElement {
        look(face, &self.data, buttons.into_iter().next()).into_any_element()
    }
}

fn press(data: &NotificationData) -> Option<(&'static str, NotificationCommand)> {
    if data.dnd {
        Some(("Turn off", NotificationCommand::SetDnd(false)))
    } else if data.notifications.is_empty() {
        None
    } else {
        Some(("Clear all", NotificationCommand::DismissAll))
    }
}

fn look(
    face: CardFace,
    data: &NotificationData,
    button: Option<CardButton>,
) -> cards::NotificationsCard {
    let count = |word| match data.unread_count {
        0 => format!("Nothing {word}"),
        unread => format!("{unread} {word}"),
    };
    let (title, body) = if data.dnd {
        let waiting = count("waiting").into();
        ("Do not disturb".into(), NotificationsBody::Quiet(waiting))
    } else {
        let rows = data.notifications.iter().take(ROWS).map(|n| row(n));
        (count("new").into(), NotificationsBody::Rows(rows.collect()))
    };
    cards::NotificationsCard {
        face,
        title,
        body,
        button: press(data)
            .zip(button)
            .map(|((label, _), button)| (label.into(), button)),
    }
}

fn row(notification: &Notification) -> NotificationLine {
    let first_line = |text: &str| {
        let line = text.lines().map(str::trim).find(|line| !line.is_empty());
        line.map(|line| format::truncate(line, TEXT_CHARS))
    };
    let text = first_line(&notification.summary).or_else(|| first_line(&notification.body));
    let since = Duration::from_millis(notification.timestamp_ms.max(0) as u64);
    NotificationLine {
        app: format::truncate(&notification.app_name, TEXT_CHARS).into(),
        text: text.unwrap_or_default().into(),
        age: format::relative(UNIX_EPOCH + since).into(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn the_title_the_rows_and_the_press_follow_the_state() {
        let notification = |summary: &str, body: &str| {
            Arc::new(Notification {
                app_name: "mail".into(),
                summary: summary.into(),
                body: body.into(),
                ..Default::default()
            })
        };
        let some = || {
            vec![
                notification("One", "Two"),
                notification(" ", "\nBody\nMore"),
            ]
        };
        for (kept, unread, dnd, title, rows, label) in [
            (
                some(),
                2,
                false,
                "2 new",
                vec!["One", "Body"],
                Some("Clear all"),
            ),
            (
                some(),
                0,
                false,
                "Nothing new",
                vec!["One", "Body"],
                Some("Clear all"),
            ),
            (
                vec![notification("A", ""); 100],
                100,
                false,
                "100 new",
                vec!["A"; 3],
                Some("Clear all"),
            ),
            (Vec::new(), 0, false, "Nothing new", vec![], None),
            (
                some(),
                2,
                true,
                "Do not disturb",
                vec!["2 waiting"],
                Some("Turn off"),
            ),
            (
                Vec::new(),
                0,
                true,
                "Do not disturb",
                vec!["Nothing waiting"],
                Some("Turn off"),
            ),
        ] {
            let data = NotificationData {
                notifications: kept.into(),
                unread_count: unread,
                dnd,
                ..Default::default()
            };
            let card = look(CardFace::default(), &data, None);
            assert_eq!(&*card.title, title);
            let shown: Vec<_> = match &card.body {
                NotificationsBody::Rows(lines) => lines.iter().map(|line| &*line.text).collect(),
                NotificationsBody::Quiet(waiting) => vec![&**waiting],
            };
            assert_eq!(shown, rows);
            assert_eq!(press(&data).map(|(label, _)| label), label);
        }
    }
}
