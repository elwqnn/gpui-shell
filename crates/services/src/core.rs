//! Shared reactive state, lifecycle and command queue owned by a service,
//! and the run shapes its listener is built from.

use std::fmt::Debug;
use std::future::Future;

use futures_signals::signal::{Mutable, MutableSignalCloned, Signal};
use futures_util::stream::BoxStream;
use futures_util::{Stream, StreamExt};
use tracing::debug;

use crate::{JobQueue, Lifecycle, RunToken, ServiceMode};

#[derive(Debug, Clone)]
pub struct ServiceCore<D, C> {
    pub(crate) data: Mutable<D>,
    pub(crate) lifecycle: Lifecycle,
    pub(crate) jobs: JobQueue<C>,
}

impl<D: Default, C> Default for ServiceCore<D, C> {
    fn default() -> Self {
        Self {
            data: Mutable::default(),
            lifecycle: Lifecycle::default(),
            jobs: JobQueue::default(),
        }
    }
}

impl<D: Default, C> ServiceCore<D, C> {
    pub fn with_jobs(jobs: JobQueue<C>) -> Self {
        Self {
            jobs,
            ..Self::default()
        }
    }
}

impl<D: Clone, C> ServiceCore<D, C> {
    pub fn subscribe(&self) -> MutableSignalCloned<D> {
        self.data.signal_cloned()
    }

    pub fn get(&self) -> D {
        self.data.get_cloned()
    }
}

impl<D, C: Clone + Debug + Send + Sync + 'static> ServiceCore<D, C> {
    /// Queue `command`. The user turned an `off` service off, so a command for
    /// it is dropped, and is no failure.
    pub fn dispatch(&self, command: C) {
        if self.lifecycle.mode() == ServiceMode::Off && self.lifecycle.is_stopped() {
            debug!(?command, "the service is off, command dropped");
            return;
        }
        self.jobs.send(command);
    }

    pub fn request(&self, command: C) -> impl Future<Output = anyhow::Result<()>> + use<D, C> {
        self.jobs.request(command)
    }

    pub fn pending(&self) -> Vec<C> {
        self.jobs.in_flight()
    }

    pub fn pending_signal(&self) -> impl Signal<Item = Vec<C>> + Unpin + use<D, C> {
        self.jobs.in_flight_signal()
    }

    /// Start a run whose commands go to `execute(this, command, token)`;
    /// chain the listener on the returned token.
    pub(crate) fn begin<S, F, Fut>(&self, this: S, execute: F) -> RunToken
    where
        S: Clone + Send + 'static,
        F: Fn(S, C, RunToken) -> Fut + Send + 'static,
        Fut: Future<Output = anyhow::Result<()>> + Send + 'static,
    {
        let token = self.lifecycle.begin();
        let run = token.clone();
        self.jobs.run(token.clone(), move |command| {
            execute(this.clone(), command, run.clone())
        });
        token
    }
}

/// The one write-if-changed: `lock_mut` wakes every subscriber even when
/// nothing changed.
pub(crate) trait MutableExt<T> {
    /// Apply `f` to a copy and store it only if it differs. True if it did.
    fn update_if_changed(&self, f: impl FnOnce(&mut T)) -> bool;
}

impl<T: Clone + PartialEq> MutableExt<T> for Mutable<T> {
    fn update_if_changed(&self, f: impl FnOnce(&mut T)) -> bool {
        let mut guard = self.lock_mut();
        let mut next = (*guard).clone();
        f(&mut next);
        // Only the assignment goes through `DerefMut`, which is what notifies.
        if next == *guard {
            return false;
        }
        *guard = next;
        true
    }
}

/// Publish a snapshot, go active, then listen. `listen` returning `Ok`
/// means the topology changed, so snapshot and subscriptions are rebuilt.
pub(crate) async fn snapshot_then_listen<T, F, L>(
    data: &Mutable<T>,
    token: &RunToken,
    mut fetch: impl FnMut() -> F,
    mut listen: impl FnMut() -> L,
) -> anyhow::Result<()>
where
    T: Clone + PartialEq,
    F: Future<Output = anyhow::Result<T>>,
    L: Future<Output = anyhow::Result<()>>,
{
    loop {
        let snapshot = fetch().await?;
        data.update_if_changed(|d| *d = snapshot);
        token.active();
        listen().await?;
    }
}

/// Apply each value of a D-Bus property stream to `data`, notifying only on
/// a real change. Yields once per value, for merging with other streams.
pub(crate) fn watch_property<T, V, F>(
    data: &Mutable<T>,
    changes: impl Stream<Item = zbus::proxy::PropertyChanged<'static, V>> + Send + 'static,
    apply: F,
) -> BoxStream<'static, ()>
where
    T: Clone + PartialEq + Send + Sync + 'static,
    V: TryFrom<zbus::zvariant::OwnedValue> + Send + Sync + 'static,
    V::Error: Into<zbus::Error>,
    F: Fn(&mut T, V) + Clone + Send + Sync + 'static,
{
    let data = data.clone();
    changes
        .then(move |change| {
            let data = data.clone();
            let apply = apply.clone();
            async move {
                if let Ok(value) = change.get().await {
                    data.update_if_changed(|data| apply(data, value));
                }
            }
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use futures_signals::signal::SignalExt;
    use futures_util::FutureExt;

    use super::*;

    #[test]
    fn only_a_command_for_a_service_that_is_off_is_dropped() {
        let mut failures = crate::jobs::failures();
        let core = ServiceCore::<(), u8>::with_jobs(JobQueue::new("off-test"));
        let mut reports = |mode| {
            core.lifecycle.set_mode(mode);
            core.dispatch(1);
            std::iter::from_fn(|| failures.try_recv().ok())
                .filter(|what| *what == "off-test")
                .count()
        };
        assert_eq!(reports(ServiceMode::Off), 0);
        assert_eq!(reports(ServiceMode::Eager), 1, "stopped");
        // Started by hand, then failed.
        core.lifecycle.begin().error("gone");
        assert_eq!(reports(ServiceMode::Off), 1, "failed");
    }

    #[test]
    fn an_equal_write_does_not_notify() {
        let data = Mutable::new((1, 2));
        let mut changes = data.signal_ref(|_| ()).to_stream();
        let mut notified = || changes.next().now_or_never().is_some();
        assert!(notified());

        assert!(!data.update_if_changed(|d| d.0 = 1));
        assert!(!notified());
        assert!(data.update_if_changed(|d| d.1 = 3));
        assert!(notified());
        assert_eq!(data.get(), (1, 3));
    }

    #[tokio::test]
    async fn a_topology_change_refetches_and_an_error_ends_the_run() {
        let lifecycle = Lifecycle::default();
        let token = lifecycle.begin();
        let data = Mutable::new(0);
        let (fetches, listens) = (Cell::new(0), Cell::new(0));

        let result = snapshot_then_listen(
            &data,
            &token,
            || async {
                fetches.set(fetches.get() + 1);
                Ok(fetches.get())
            },
            || async {
                listens.set(listens.get() + 1);
                anyhow::ensure!(listens.get() < 3, "gone");
                Ok(())
            },
        )
        .await;

        assert!(result.is_err());
        assert_eq!((fetches.get(), listens.get()), (3, 3));
        assert_eq!(data.get(), 3);
        assert!(lifecycle.is_up());
    }
}
