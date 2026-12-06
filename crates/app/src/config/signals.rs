//! Config sections as signals, so a window reacts to its own section only.

use futures_signals::signal::Mutable;
use gpui::{App, Global};

use super::{ActiveConfig, BarConfig, DockConfig, FrameConfig, PanelsConfig, State};

/// Effective config values, republished with `set_neq` after every reload or
/// state write, so an edit to one section wakes only that section's watchers.
pub struct ConfigSignals {
    pub bar: Mutable<BarConfig>,
    pub dock: Mutable<DockConfig>,
    pub frame: Mutable<FrameConfig>,
    pub panels: Mutable<PanelsConfig>,
    /// [`State::pinned`]: the UI's list, else `dock.pinned`.
    pub pinned: Mutable<Vec<String>>,
    /// Bumped on every publish, for pages that show the whole config.
    pub revision: Mutable<u64>,
}

impl Global for ConfigSignals {}

impl ConfigSignals {
    pub(super) fn init(cx: &mut App) {
        let signals = Self {
            bar: Mutable::new(cx.config().bar.clone()),
            dock: Mutable::new(cx.config().dock.clone()),
            frame: Mutable::new(cx.config().frame.clone()),
            panels: Mutable::new(cx.config().panels.clone()),
            pinned: Mutable::new(State::pinned(cx).to_vec()),
            revision: Mutable::new(0),
        };
        cx.set_global(signals);
        cx.observe_global::<ui::Theme>(Self::resend).detach();
    }

    #[inline(always)]
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// Wake the layout watchers after a theme change: their deduped keys
    /// read token sizes, so only a size that moved reopens a window.
    fn resend(cx: &mut App) {
        let signals = Self::global(cx);
        signals.bar.set(cx.config().bar.clone());
        signals.dock.set(cx.config().dock.clone());
        signals.frame.set(cx.config().frame.clone());
        signals.panels.set(cx.config().panels.clone());
    }

    pub(super) fn publish(cx: &App) {
        let signals = Self::global(cx);
        signals.bar.set_neq(cx.config().bar.clone());
        signals.dock.set_neq(cx.config().dock.clone());
        signals.frame.set_neq(cx.config().frame.clone());
        signals.panels.set_neq(cx.config().panels.clone());
        signals.pinned.set_neq(State::pinned(cx).to_vec());
        signals.revision.set(signals.revision.get() + 1);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use futures::{FutureExt, StreamExt};
    use futures_signals::signal::SignalExt;

    use super::*;

    /// What `resend` does to a layout watcher such as the bar's: the same
    /// config sent again wakes it, and its deduped key passes only a size
    /// that moved. `size` stands in for the token store.
    #[test]
    fn a_resend_reaches_a_watcher_only_when_its_size_moved() {
        let size = Rc::new(Cell::new(36.0_f32));
        let bar = Mutable::new(BarConfig::default());
        let mut layout = {
            let size = size.clone();
            Box::pin(
                bar.signal_ref(move |bar| (bar.position, size.get()))
                    .dedupe()
                    .to_stream(),
            )
        };
        assert!(layout.next().now_or_never().is_some(), "the first layout");

        bar.set(bar.get_cloned());
        assert!(
            layout.next().now_or_never().is_none(),
            "an unrelated theme change"
        );

        size.set(40.0);
        bar.set(bar.get_cloned());
        let moved = layout.next().now_or_never().flatten().map(|(_, size)| size);
        assert_eq!(moved, Some(40.0));
    }
}
