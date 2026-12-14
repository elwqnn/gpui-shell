//! Latest-wins work: only the newest of several overlapping timers, loads or
//! runs may act on its result.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{Stream, StreamExt};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::lifecycle::RunToken;

/// Hands out tickets; only the last one handed out is current.
#[derive(Debug, Clone)]
pub struct Latest(Arc<watch::Sender<u64>>);

/// Proof of one [`Latest::begin`]; also a unique id among its siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);

impl Latest {
    pub fn new() -> Self {
        Self(Arc::new(watch::Sender::new(0)))
    }

    /// Start a new piece of work, superseding every earlier ticket.
    pub fn begin(&self) -> Ticket {
        let mut id = 0;
        self.0.send_modify(|current| {
            *current += 1;
            id = *current;
        });
        Ticket(id)
    }

    pub fn is_current(&self, ticket: Ticket) -> bool {
        *self.0.borrow() == ticket.0
    }

    /// Resolves once a newer ticket has been handed out.
    pub async fn superseded(&self, ticket: Ticket) {
        // The sender lives in `self`, so the wait cannot fail.
        let _ = self
            .0
            .subscribe()
            .wait_for(|current| *current != ticket.0)
            .await;
    }
}

impl Default for Latest {
    fn default() -> Self {
        Self::new()
    }
}

/// Ends a scan: `expire` runs once `dur` has passed, or at once when the run
/// ends, unless a newer `timed` (or [`Latest::begin`]) on `latest` took over.
pub fn timed<F>(latest: &Latest, dur: Duration, token: &RunToken, expire: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    let ticket = latest.begin();
    let latest = latest.clone();
    let token = token.clone();
    tokio::spawn(async move {
        token.run_until_cancelled(tokio::time::sleep(dur)).await;
        if latest.is_current(ticket) {
            expire.await;
        }
    });
}

/// Waits out a burst: after `first`, takes what `events` yields until
/// `window` passes with nothing new, the stream ends, or five windows have
/// passed in all, so a source that never pauses still gets through.
pub async fn debounce<S>(first: S::Item, events: &mut S, window: Duration) -> Vec<S::Item>
where
    S: Stream + Unpin,
{
    let deadline = Instant::now() + window * 5;
    let mut burst = vec![first];
    loop {
        let quiet = (Instant::now() + window).min(deadline);
        match tokio::time::timeout_at(quiet, events.next()).await {
            Ok(Some(event)) => burst.push(event),
            _ => return burst,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lifecycle, ServiceMode};

    #[test]
    fn a_new_ticket_supersedes_the_old_one() {
        let latest = Latest::new();
        let first = latest.begin();
        assert!(latest.is_current(first));

        let second = latest.begin();
        assert!(!latest.is_current(first));
        assert!(latest.is_current(second));
        assert_ne!(first, second);
    }

    #[tokio::test(start_paused = true)]
    async fn only_the_latest_scan_timeout_fires() {
        let lifecycle = Lifecycle::new(ServiceMode::Eager);
        let token = lifecycle.begin();
        let latest = Latest::new();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let scan = |n| {
            let tx = tx.clone();
            timed(&latest, Duration::from_secs(20), &token, async move {
                let _ = tx.send(n);
            });
        };

        scan(1);
        scan(2);
        let started = Instant::now();
        assert_eq!(rx.recv().await, Some(2));
        assert_eq!(started.elapsed(), Duration::from_secs(20));

        // A stop ends the scan at once.
        scan(3);
        tokio::task::yield_now().await;
        lifecycle.stop();
        assert_eq!(rx.recv().await, Some(3));
        assert_eq!(started.elapsed(), Duration::from_secs(20));
    }

    #[tokio::test(start_paused = true)]
    async fn debounce_ends_after_a_quiet_window() {
        let window = Duration::from_millis(200);
        // 1 at 0 ms, 2 at 150 ms, then 3 only after a 300 ms gap.
        let mut events = futures_util::stream::iter([(2, 150), (3, 300)])
            .then(|(n, gap)| async move {
                tokio::time::sleep(Duration::from_millis(gap)).await;
                n
            })
            .boxed();

        assert_eq!(debounce(1, &mut events, window).await, [1, 2]);
        assert_eq!(events.next().await, Some(3));
    }

    #[tokio::test(start_paused = true)]
    async fn debounce_ends_a_burst_that_never_pauses() {
        let window = Duration::from_millis(200);
        let mut events = futures_util::stream::repeat(())
            .then(|()| tokio::time::sleep(Duration::from_millis(150)))
            .boxed();

        let started = Instant::now();
        assert_eq!(debounce((), &mut events, window).await.len(), 7);
        assert_eq!(started.elapsed(), window * 5);
    }
}
