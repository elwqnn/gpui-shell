//! Launcher button widget for opening the application launcher.

mod config;
pub use config::LauncherBtnConfig;

use crate::launcher;
use gpui::{AnyElement, Context, Window, prelude::*};
use ui::patterns::Chrome;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, IconName};

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::ActiveConfig;

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "LauncherBtn",
            aliases: &["Launcher"],
            label: "Launcher button",
            description: "Opens the command launcher.",
            icon: IconName::MagnifyingGlass,
        },
        |cx| boxed(cx, LauncherBtn::new),
    )
}

/// A button widget that opens the launcher when clicked.
pub struct LauncherBtn;

impl LauncherBtn {
    /// Create a new launcher button.
    pub fn new(_cx: &mut Context<Self>) -> Self {
        LauncherBtn
    }
}

impl BarWidget for LauncherBtn {
    fn render(&mut self, ctx: &BarCtx, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let icon = cx.config().bar.modules.launcher_btn.icon();

        style::button(
            "launcher-btn",
            cx.listener(move |_, _, _, cx| {
                launcher::toggle(None, cx);
            }),
        )
        .aria_label("Launcher")
        .child(parts::launcher_button(ctx, icon))
        .into_any_element()
    }

    fn chrome(&self) -> Chrome {
        Chrome::LAUNCHER
    }
}
