---
title: Adding a bar module
description: Write a bar module against the current, unstable Rust API.
---

> **Temporary guide.** This describes the bar module API as it is today. It
> will change: [#TBD](https://github.com/andre-brandao/gpui-shell/issues)
> tracks stabilizing it ahead of a plugin system. Until then, modules live
> in-tree and are written in Rust.

We'll build an `Uptime` module that shows how long the machine has been up,
with a configurable prefix:

```toml
[bar]
end = ["Uptime", "Clock"]

[bar.modules.uptime]
prefix = "up"
```

## 1. Create the module

Each module is a directory in `crates/app/src/bar/modules/` with a
`config.rs` and a `mod.rs`.

```rust
// crates/app/src/bar/modules/uptime/config.rs
use serde::{Deserialize, Serialize};

/// `[bar.modules.uptime]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UptimeConfig {
    /// Text shown before the uptime in a horizontal bar.
    pub prefix: String,
}

impl Default for UptimeConfig {
    fn default() -> Self {
        Self {
            prefix: "up".into(),
        }
    }
}
```

A module is a GPUI entity, not a view. `new` sets up whatever keeps it fresh,
`BarWidget` renders the content in both orientations, and `descriptor()` is
what the registry lists. The bar hands every render a `BarCtx`: the
orientation, the ink to draw with, and the sizes to lay out with. Take
colours and sizes from it, never from the theme or a literal `px()`, so the
widget looks right in every bar style and follows the theme's radius scale.

```rust
// crates/app/src/bar/modules/uptime/mod.rs
//! Uptime widget that shows how long the system has been running.

mod config;
pub use config::UptimeConfig;

use gpui::{AnyElement, Context, Window, prelude::*};
use std::time::Duration;
use ui::IconName;

use ui::patterns::Chrome;
use ui::patterns::bar::parts;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed};
use crate::config::ActiveConfig;

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "Uptime",          // what config.toml says
            aliases: &[],            // older spellings that should keep working
            label: "Uptime",         // what the config editor shows
            description: "How long the machine has been up.",
            icon: IconName::Timer,
        },
        |cx| boxed(cx, Uptime::new),
    )
}

pub struct Uptime {
    secs: u64,
}

impl Uptime {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                let alive = this.update(cx, |this, cx| {
                    this.secs = read_uptime();
                    cx.notify();
                });
                // The entity is gone (bar closed or reloaded): stop the timer.
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        Uptime {
            secs: read_uptime(),
        }
    }

    fn label(&self) -> String {
        format!("{}h{:02}", self.secs / 3600, self.secs / 60 % 60)
    }
}

fn read_uptime() -> u64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split('.').next()?.parse().ok())
        .unwrap_or(0)
}

impl BarWidget for Uptime {
    fn chrome(&self) -> Chrome {
        Chrome::CLOCK
    }

    fn render_horizontal(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let prefix = &cx.config().bar.modules.uptime.prefix;
        parts::value(ctx, format!("{prefix} {}", self.label()), ctx.ink.text).into_any_element()
    }

    fn render_vertical(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        parts::value(ctx, self.label(), ctx.ink.text).into_any_element()
    }
}
```

`ui::patterns::bar::parts` has the shared building blocks: `stack` (a row
or column for the orientation), `icon`, `value`, `stat` (an icon and a
value), `icon_row`, `chip` and the parts of the stock widgets. The stories
draw the same parts, so a widget built from them can get a story with
fixture data. For a status colour past a threshold use `ctx.ink.status`;
the rest of the time draw with `ctx.ink.text` and `ctx.ink.muted`.

Use `cx.background_executor().timer(..)` for timers, never
`tokio::time::sleep`. GPUI tasks don't run on tokio.

### Chrome

The bar wraps the content in its island (or its chip in the `attached` and
`floating` styles); the widget only says which kind. `chrome()` returns a
`ui::patterns::bar::Chrome`, usually one of its constants (`CLOCK`,
`STATUS`, `WORKSPACES`, ...), which the stories read too. Its `shell` is
`Shell::Group` for a strip of items (workspaces, tray), `Shell::Bare` for a
widget that draws its own shape or `Shell::Standard`; `.hidden(true)` takes
no island when there is nothing to show. Each constant also fixes whether
the widget takes clicks (the hover style), the island padding at its two
ends and whether it is drawn as a chip, which needs no divider when it
shares an island; `.with_chips(..)` marks a chip at the start or end.

### Data from a service

If your module shows system state, read it from a service instead of polling.
Subscribe in `new` and keep a copy of the data
(from `bar/modules/battery/mod.rs`):

```rust
let upower = AppState::upower(cx).clone();
let initial = upower.get();

watch(cx, upower.subscribe(), |this, data, cx| {
    this.data = data;
    cx.notify();
});
```

If your module changes something, call
`AppState::x(cx).dispatch(Command)` from a click handler. Don't mutate
the state yourself.

## 2. Register it

1. **`bar/modules/mod.rs`**: `mod uptime;`, `pub use uptime::UptimeConfig;`
   and one line in `REGISTRY`:

   ```rust
   pub static REGISTRY: [BarWidgetDescriptor; 12] = [
       // ...
       uptime::descriptor(),
   ];
   ```

   The config parser, the layout editor and the "add widget" list all read
   `REGISTRY`, so nothing else has to know the name.
2. **`bar/config.rs`**: add `pub uptime: UptimeConfig` to `ModulesConfig`,
   which makes `[bar.modules.uptime]` load. To edit it from the launcher's
   config module, add an `Editable` impl and a `"Uptime"` arm to
   `widget_field` in `launcher/modules/config/sections.rs`.

## 3. Try it

```bash
cargo run
```

Add `"Uptime"` to one of `start`, `center` or `end` in your `config.toml`.
Config hot-reloads, so you can try both orientations by changing
`bar.position` while it runs.

Before the PR:

- Give every config field a doc comment. You don't need to edit
  `reference/bar.md`: the Claude Docs workflow (`claude-docs.yml`) updates
  the reference pages from changed `config.rs` files when `dev` merges into
  `main`. Keep the config in a file named `config.rs` so it's picked up.
- Add a story in `crates/story` if the module has states worth looking at
  (empty, error, long text). Draw it with the same `parts` and `Chrome` on
  `bar_states::spec(cx)`, with fixture data only; see "Stories follow the
  shell" in the architecture page.
- Interactive modules open panels through `ShellWindows::toggle_panel` so
  only one is open at a time.
