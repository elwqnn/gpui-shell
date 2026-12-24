//! Timers and background loads for UI code, on the gpui executors.

use std::future::Future;
use std::time::Duration;

use chrono::Local;
use gpui::{App, Context};
use services::Latest;
use tokio::task::JoinSet;

/// Await `work`, then hand its output to `then`, unless a newer
/// `spawn_latest` (or [`Latest::begin`]) on `latest` started meanwhile.
pub fn spawn_latest<T: 'static>(
    cx: &mut App,
    latest: &Latest,
    work: impl Future<Output = T> + 'static,
    then: impl FnOnce(T, &mut App) + 'static,
) {
    let ticket = latest.begin();
    let latest = latest.clone();
    cx.spawn(async move |cx| {
        let output = work.await;
        if latest.is_current(ticket) {
            cx.update(|cx| then(output, cx));
        }
    })
    .detach();
}

/// Run `work` on tokio. It ends when this future drops.
pub async fn on_tokio<T: Send + 'static>(
    work: impl Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
    let mut tasks = JoinSet::new();
    tasks.spawn(work);
    match tasks.join_next().await {
        Some(Ok(done)) => done,
        _ => Err("the task ended".into()),
    }
}

/// Run `f` on the entity after `delay`, if it still exists.
pub fn after<V: 'static>(
    cx: &mut Context<V>,
    delay: Duration,
    f: impl FnOnce(&mut V, &mut Context<V>) + 'static,
) {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(delay).await;
        this.update(cx, f).ok();
    })
    .detach();
}

/// Time left in the current `unit` of the wall clock, so ticks do not drift.
pub fn until_next(unit: Duration) -> Duration {
    let unit = unit.as_millis() as i64;
    let past = Local::now().timestamp_millis().rem_euclid(unit);
    Duration::from_millis((unit - past) as u64)
}

/// Run `tick` on the entity after each `interval()` wait, for as long as the
/// entity lives.
pub fn every<V: 'static>(
    cx: &mut Context<V>,
    interval: impl Fn() -> Duration + 'static,
    mut tick: impl FnMut(&mut V, &mut Context<V>) + 'static,
) {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(interval()).await;
            if this.update(cx, &mut tick).is_err() {
                break;
            }
        }
    })
    .detach();
}
