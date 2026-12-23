---
title: Adding a bar module
description: Write a bar module against the current, unstable Rust API.
---

> **Temporary guide.** This describes the bar module API as it is today. It
> will change before a plugin system can target it. Until then, bar modules
> live in-tree and are written in Rust.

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
use crate::launcher::modules::config::schema::Field;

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
    // Its `;cfg` row; leave it out for a widget without settings.
    .settings(|label| Field::nested("uptime", label, |m| &m.uptime, |m| &mut m.uptime))
}

pub struct Uptime {
    secs: u64,
}

impl Uptime {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // Stops by itself when the entity is gone (bar closed or reloaded).
        crate::task::every(cx, || Duration::from_secs(60), |this, cx| {
            this.secs = read_uptime();
            cx.notify();
        });

        Uptime {
            secs: read_uptime(),
        }
    }

    fn label(&self) -> String {
        // "3h 12m", or "42m" under an hour.
        ui::format::duration(Duration::from_secs(self.secs))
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

    fn render(&mut self, ctx: &BarCtx, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let prefix = &cx.config().bar.modules.uptime.prefix;
        parts::value(ctx, format!("{prefix} {}", self.label()), ctx.ink.text).into_any_element()
    }

    // Leave it out when both orientations look the same.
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
fixture data. For a status colour use `ctx.ink.level(level)` with a
`ui::Level` (from `app/src/status/` for service state); the rest of the time
draw with `ctx.ink.text` and `ctx.ink.muted`. Numbers become text through
`ui::format`.

Use `crate::task::{every, after}` for timers, never `tokio::time::sleep`.
GPUI tasks don't run on tokio.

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
Hold a `Watched` copy of the data, which re-renders on each change
(from `bar/modules/battery/mod.rs`):

```rust
pub struct Battery {
    data: Watched<UPowerData>,
}

impl Battery {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Battery {
            data: Watched::new(cx, AppState::upower, |this| &mut this.data),
        }
    }
}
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
   which makes `[bar.modules.uptime]` load. The `.settings(..)` row in the
   descriptor shows it in `;cfg`; it needs an `Editable` impl for
   `UptimeConfig` in `launcher/modules/config/sections.rs` (see
   `ClockConfig`).

## 3. Try it

```bash
cargo run
```

Add `"Uptime"` to one of `start`, `center` or `end` in your `config.toml`.
Config hot-reloads, so you can try both orientations by changing
`bar.position` while it runs.

Before the PR:

- Add a row for the module to the table in `reference/bar.md`: the test
  `the_bar_table_lists_every_widget` fails without it.
- Give every config field a doc comment, and keep the config in a file named
  `config.rs`. On a pull request to `main`, the Claude Docs workflow
  (`claude-docs.yml`) updates the reference pages from the changed
  `config.rs` files.
- Add a story in `crates/story` if the module has states worth looking at
  (empty, error, long text). Draw it with the same `parts` and `Chrome` on
  `bar_states::spec(cx)`, with fixture data only; see "Stories follow the
  shell" in the architecture page.
- Interactive modules open panels through `ShellWindows::toggle_panel` so
  only one is open at a time.
