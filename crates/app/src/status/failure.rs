//! Posts one card for each command, launch or open that fails.

use gpui::App;
use services::{LocalSlot, NotificationSubscriber, jobs};

use crate::state::AppState;

pub fn init(cx: &mut App) {
    let mut failures = jobs::failures();
    cx.spawn(async move |cx| {
        loop {
            // After a lag, the next one in the channel is the news.
            if let Ok(what) = failures.recv().await {
                cx.update(|cx| post(AppState::notification(cx), what));
            }
        }
    })
    .detach();
}

/// One slot, so a series of failures is one card.
fn post(notifications: &NotificationSubscriber, what: &'static str) {
    let body = "Set RUST_LOG=warn to see the reason.";
    notifications.post_local(
        LocalSlot::ActionFailed,
        format!("{what} failed"),
        body.into(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_failures_leave_one_card() {
        let notifications = NotificationSubscriber::new();
        post(&notifications, "Launch");
        post(&notifications, "Network");
        let cards = notifications.get().notifications;
        let summaries: Vec<_> = cards.iter().map(|card| card.summary.as_str()).collect();
        assert_eq!(summaries, ["Network failed"]);
    }
}
