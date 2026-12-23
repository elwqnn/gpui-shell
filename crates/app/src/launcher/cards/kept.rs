//! What a card loads, kept in memory while the launcher is closed.

use std::future::Future;
use std::time::{Duration, SystemTime};

use gpui::{App, Global};
use services::Latest;

use crate::task::spawn_latest;

/// One for each type `T`, for the last `key`.
pub struct Kept<T> {
    key: String,
    pub last: Option<(SystemTime, T)>,
    /// The newest load gave nothing. `last` is older.
    pub failed: bool,
    loading: bool,
    latest: Latest,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            key: String::new(),
            last: None,
            failed: false,
            loading: false,
            latest: Latest::new(),
        }
    }
}

impl<T: 'static> Global for Kept<T> {}

impl<T: 'static> Kept<T> {
    /// What there is for `key`.
    pub fn get<'a>(key: &str, cx: &'a App) -> Option<&'a Self> {
        cx.try_global::<Self>().filter(|kept| kept.key == key)
    }

    /// Runs `load` for `key`, unless it runs or its last value is younger than
    /// `keep`. The reason of an error goes to the log.
    pub fn refresh(
        key: &str,
        keep: Duration,
        load: impl Future<Output = Result<T, &'static str>> + 'static,
        cx: &mut App,
    ) {
        let kept = cx.default_global::<Self>();
        if kept.key != key {
            *kept = Self {
                key: key.into(),
                latest: kept.latest.clone(),
                ..Self::default()
            };
        }
        // An age is an error after the clock went back.
        let young = |(at, _): &(SystemTime, T)| at.elapsed().is_ok_and(|age| age < keep);
        if kept.loading || !kept.failed && kept.last.as_ref().is_some_and(young) {
            return;
        }
        kept.loading = true;
        let latest = kept.latest.clone();
        spawn_latest(cx, &latest, load, |result, cx| {
            let kept = cx.global_mut::<Self>();
            kept.loading = false;
            kept.failed = result.is_err();
            match result {
                Ok(value) => kept.last = Some((SystemTime::now(), value)),
                Err(reason) => tracing::warn!("A card did not load: {reason}"),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    const KEEP: Duration = Duration::from_mins(5);

    fn load(key: &str, result: Result<u32, &'static str>, cx: &mut TestAppContext) {
        cx.update(|cx| Kept::refresh(key, KEEP, async move { result }, cx));
        cx.run_until_parked();
    }

    fn kept(key: &str, cx: &mut TestAppContext) -> Option<(Option<u32>, bool)> {
        cx.update(|cx| {
            let kept = Kept::<u32>::get(key, cx)?;
            Some((kept.last.map(|(_, value)| value), kept.failed))
        })
    }

    fn set_time(at: SystemTime, cx: &mut TestAppContext) {
        cx.update(|cx| cx.global_mut::<Kept<u32>>().last.as_mut().unwrap().0 = at);
    }

    #[gpui::test]
    fn a_value_stays_until_it_is_old(cx: &mut TestAppContext) {
        assert_eq!(kept("a", cx), None);
        load("a", Ok(1), cx);
        load("a", Ok(2), cx);
        assert_eq!(kept("a", cx), Some((Some(1), false)));

        set_time(SystemTime::now() - KEEP, cx);
        load("a", Err("offline"), cx);
        assert_eq!(kept("a", cx), Some((Some(1), true)));

        // An error is tried again at once, and so is a value of the future.
        load("a", Ok(3), cx);
        assert_eq!(kept("a", cx), Some((Some(3), false)));
        set_time(SystemTime::now() + KEEP, cx);
        load("a", Ok(4), cx);
        assert_eq!(kept("a", cx), Some((Some(4), false)));

        load("b", Err("offline"), cx);
        assert_eq!(kept("a", cx), None);
        assert_eq!(kept("b", cx), Some((None, true)));
    }

    #[gpui::test]
    fn one_load_runs_and_the_last_key_wins(cx: &mut TestAppContext) {
        cx.update(|cx| {
            for (key, value) in [("a", 1_u32), ("a", 2), ("b", 3), ("b", 4)] {
                Kept::refresh(key, KEEP, async move { Ok(value) }, cx);
            }
        });
        cx.run_until_parked();
        assert_eq!(kept("b", cx), Some((Some(3), false)));
    }
}
