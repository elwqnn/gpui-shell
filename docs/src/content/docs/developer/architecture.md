---
title: Architecture
description: How GPUi Shell's crates, services and windows fit together.
---

GPUi Shell is a single process. `crates/services` talks to the system
(D-Bus, compositor IPC, PulseAudio, PipeWire) and exposes plain reactive
state. `crates/app` turns that state into GPUI layer-shell windows built from
`crates/ui`.

<a href="../../architecture.svg" target="_blank">
  <img src="../../architecture.svg" alt="GPUi Shell architecture: outside systems, crates/services, crates/app with its windows, and crates/ui" />
</a>

> **Why services don't depend on GPUI.** GPUi Shell came after earlier shells
> built with iced and Tauri + Svelte. Keeping the system integrations
> framework-agnostic means they survive a change of UI framework. That's a
> preference, not a rule: if tying them closer to GPUI's state model would
> help performance or stability, open an issue or PR.

## Crates

| Crate      | Owns                                                                               |
| ---------- | ---------------------------------------------------------------------------------- |
| `services` | One module per integration: state, listener, commands, lifecycle. No UI.            |
| `app`      | The binary: windows, widgets, keybindings, config, IPC.                             |
| `ui`       | `components` (`use ui::*`), shell `patterns` (`ui::patterns::X`), theme. No IO.     |
| `assets`   | Embedded Lucide SVG icons.                                                          |
| `story`    | `cargo run -p story`: a gallery of every component and pattern. Not shipped.        |

## State flow

Every service works the same way (the strip at the bottom of the diagram):

- **Read:** a view holds `state::Watched<T>`
  (`Watched::new(cx, AppState::audio, |this| &mut this.audio)`), which keeps
  the snapshot current and calls `cx.notify()` on a change. Use `.get()` for a
  one-off read.
- **Write:** widgets call `dispatch(Command)`, never mutate state. It queues
  the command on the service's `JobQueue` (`services/src/jobs.rs`), whose
  worker runs commands one at a time; the result comes back through the same
  signal. `request(Command)` awaits the outcome instead, and the queue's
  in-flight list drives progress indicators.
- **Failure:** a command that nobody awaits, a launch, an open or a power
  action that fails calls `jobs::report("Launch")`. One observer
  (`app/src/status/failure.rs`) posts it as a card. Who calls `request` shows
  the error itself.
- **Lifecycle:** `ManagedService` (`services/src/lifecycle.rs`). Each
  `start()` gets a fresh `RunToken`; the run, and its command worker, end
  the moment it is stopped or restarted (`token.run_until_cancelled`), not at
  the next event. Startup mode per service is `eager`, `lazy` or
  `off` (`[services]` in config), and the `;svc` launcher module controls them
  at runtime. What a service holds for its state lives in a task of the run,
  so a stop releases it: `session` holds the night light child and the logind
  inhibitor this way (`hold` in `services/src/session/mod.rs`), and `widgets`
  its node child (`process::host`).

The compositor is the exception: it connects at startup, can't be stopped,
and picks its backend (Hyprland, Niri or Mango) at runtime.

## Windows

Every surface is its own layer-shell window, but a tooltip is a popup on one:

| Surface             | Layer   | Instances                                              |
| ------------------- | ------- | ------------------------------------------------------ |
| Bar, Dock           | Top     | One per display                                        |
| Panels              | Overlay | One at a time (control center, calendar, tray, media, notifications) |
| Launcher            | Overlay | Singleton                                              |
| OSD, notifications  | Overlay | Transient; the shell is the notification daemon        |
| Frame               | Top     | One per display: draws `bar.style = "frame"` and, while a panel is open, catches clicks outside it to close it |
| Frame exclusion     | Overlay | Three invisible strips per display that keep windows inside the frame |
| Recording pulse     | Overlay | One per display while a recording runs: a clear pixel that redraws each second, because `wf-recorder` takes a frame and sees a stop only when the screen changes |
| Tooltip             | Popup of the bar or dock | One at a time; takes no input                |

Windows are matched to compositor monitors by output name
(`state::monitor_for_display`), never by position or order.

## Config and IPC

- The shell writes `config.toml` only from the `;cfg` editor, through
  `config::store`: only the edited keys change (`toml_edit`), so comments and
  formatting survive. What it persists on its own (dock pins, service modes,
  keep awake) goes to `state.toml`, which overrides config. Theme saves merge into
  `theme.toml` the same way (`config/theme/persistence.rs`).
- Both files hot-reload. A broken file keeps the last good value and raises a
  notification, and `gpuishell --validate` shows the error.
- A second `gpuishell` invocation talks to the running one over
  `$XDG_RUNTIME_DIR/gpuishell.sock` (it toggles the launcher).

## Concepts

Each shared idea has one home. Reach for it before writing a local copy.

### Level

`ui::Level` (`ui/src/theme/level.rs`): Neutral, Accent, Success, Warning,
Error, Muted. Colour comes from `colors.level(l)` (`fg`, `bg`, `border`) or
`Color::Level(l)`; a dot is `LevelDot(l)`, a meter `ProgressBar::meter` with
`Thresholds` (`USAGE`, `TEMPERATURE`, `METER`). Rule: never pick a status
colour by hand.

### Status

`app/src/status/`: the `Status` trait gives label, icon and level for each
service state (`meta()` and `fact()` for launcher rows), `battery()` and
`urgency()` map domain levels to `Level`, and `identity.rs` is the one
name→icon table. Rule: domain → `Level` only happens here.

### Task

`services::Latest` (`services/src/latest.rs`) drops stale async results;
`crate::task::{spawn_latest, after, every}` (`app/src/task.rs`) run loads and
timers; launcher pages use `Content::load`/`load_once`. Rule: no bare
`cx.spawn` timer loop.

### Service

`ServiceCore<T, C>` (`services/src/core.rs`) holds state and commands, with
`snapshot_then_listen`, `watch_property` and `update_if_changed`; views read
through `state::Watched<T>`. Rule: write only on a real change
(`update_if_changed`, `token.write`), never `lock_mut` in a handler.

### Recent

`services::Recent<T, CAP>` (`services/src/recent.rs`): newest first, capped,
`push_by` to keep an item once. Launches, shell and calculator history,
clips, emoji, notifications and sysinfo samples use it; the owner decides
persistence (launches and used emoji in `state.toml`). Rule: one history type for every
bounded list.

### Launch

`state::launch(Target)` starts an app and records it in Recent, from any
surface; `state::focus_or_launch` focuses an open window first. Other
processes go through `services::process::{spawn, output}`
(`services/src/process.rs`), images and files through
`services::cache::{dir, write_private, store_image}`. Rule: `ui` spawns
nothing, and the cache never falls back to `/tmp`.

### Registry

Launcher modules: `impl Module { const DESCRIPTOR }` (`launcher/page.rs`),
listed in `launcher/modules/mod.rs::REGISTRY`, opened by id with
`launcher::open(M::DESCRIPTOR.id, cx)` or `Outcome::open::<M>(query)`. Bar
widgets: `REGISTRY` in `bar/modules/mod.rs`. Services: the `services!` table
in `state.rs`, named by `ManagedService::name()`. Rule: one list, one name;
`app/src/docs.rs` checks the reference tables against them.

[Extensions](/gpui-shell/reference/extensions/) join the launcher modules at
each open: `services::extensions` (`services/src/extensions.rs`) reads the
folders and checks what their programs print, `launcher/modules/extension`
shows it. Rule: a manifest and an output are untrusted; one bad value refuses
the whole list, and nothing from it goes to the log.

An extension can also have a widget, a Svelte card. `services::widgets`
(`services/src/widgets/`) runs one node process for all cards, from the
first home of an open launcher to 5 seconds after it closes. `host.mjs` mounts
the cards and prints batches of element operations. The service builds a tree of
plain `Element`s from them, and the app draws it. Rule: the output is untrusted,
so a bad operation is skipped and the lines, the elements and the depth have
limits.
The stderr of the process goes to `host.log` in the cache folder.

### Setting

`Field`/`Editor` (`launcher/modules/config/schema.rs`) describe the `;cfg`
rows; number editors take `Tokens::range`/`step`
(`ui/src/theme/tokens/model.rs`). Moved and retired keys are data
(`config/legacy.rs`, `[retired ...]` in the token families). Rule: no
hand-written editor or range table.

### Text input

`ui::TextField` (`ui/src/components/text_field.rs`) is the one editor:
`.bare()`, `.query()`, `.masked(char)`, `committed()`. Its keys are bound
once by `ui::init`. Rule: no second input buffer.

### Focus

`focus::control` (`ui/src/components/focus.rs`) makes a control a tab stop with
a ring, a role and a name. `ButtonLike`, `ToggleTile`, `ListItem`, `MenuRow`,
`Slider` and the notification card call it, so a panel does nothing for its
focus; a button with no text sets `aria_label`. `PanelHost` binds the keys and
holds the focus when no control does. A click never moves the focus, so a text
field keeps it. Rule: no focus handle and no ring by hand.

### Shell window

`app/src/windows.rs`: a `SurfaceKind` const holds layer, namespace, displays,
singleton and click-through; `window_options` builds it, `ShellWindows`
opens and syncs every window, and `PanelId` with `toggle_panel` keeps one
panel at a time. Rule: a new surface is a `SurfaceKind`, not a builder.
`tooltip_zone` in the same file is the one tooltip outside a window: a child of
a bar or dock item that opens an xdg popup, which the compositor places. gpui
destroys a window before its popups, so `close_views` hides the tooltip first.

### Surface

`ui::patterns::SurfaceChrome` (`ui/src/patterns/surface.rs`: `shell`,
`popover`, `card`, `inner_card`) paints fill, border, radius and shadow;
`motion::enter(el, id, Enter::..)` (`ui/src/theme/motion.rs`) is the one
enter, lifted by `size.panel_enter`; `TextRole` (`ui/src/theme/typography.rs`)
the one text scale; bar inks come from `BarInk` (`[tokens.state] bar_*`).
The one toast is `patterns::NotificationPopup`. Rule: never style a surface
or text size by hand.

### Format

`ui::format` (`ui/src/components/format.rs`): `percent`, `rate`, `bytes`
(base 1024, one decimal), `duration`, `clock`, `relative`, `plural`,
`truncate` and more, called as `format::bytes(n)`. Rule: services hand out
raw numbers; only `ui::format` turns them into text.

### Lists

`ui::step_selection(current, len, forward, selectable)`
(`ui/src/components/list.rs`) moves every keyboard selection, with wrap and
skip; `RowLook` gives `ListItem`, `MenuRow` and `TreeViewItem` one hover and
selected look, and `scroll_metrics` (`ThumbMetrics`, `track`) is the one
scrollbar geometry and drag. Rule: no local step, row styling or thumb maths.

### Motion

`ui::motion` (`ui/src/theme/motion.rs`) holds every transition, timed by
`[tokens.motion]`. `crates/ui/tests/tokens.rs` holds each profile to the
budget of `max_duration_ms` (300 ms). A new surface follows these rules:

1. Nothing moves on a keyboard selection, on typing, or when the launcher or
   a panel closes: 0 ms.
2. A press shows in the next frame (`motion::pressed`). If no answer comes
   within 100 ms, a pending state shows.
3. A state change (toggle, level, hover) looks done in 100 to 200 ms:
   `snappy` covers 90% of the way in 100 ms, `smooth` in 150 ms.
4. An enter (`motion::enter`) is 90% done by 100 ms, travels 8 px or less
   (`size.panel_enter`) and stays in the 300 ms budget: `slow_ms` is 260.
5. An exit is shorter than its enter, 90 to 150 ms (`fast_ms`), or there is
   none.
6. Each surface has one owner of its enter and exit: the shell. The `no_anim`
   layer rule of the [install guide](/gpui-shell/guides/installation/#layer-rule)
   turns the compositor's off.
7. A dragged control stays on the pointer: 0 ms.
8. Only work in progress moves without end (`spin`, `pulse`), and a new state
   can interrupt every transition.

## Adding things

- **Bar module:** a directory in `app/src/bar/modules/` with a
  `descriptor()` returning a `BarWidgetDescriptor`, listed once in
  `REGISTRY` (`modules/mod.rs`).
- **Launcher module:** a directory in `app/src/launcher/modules/` with
  `impl Module for X { const DESCRIPTOR: Descriptor }`, listed once in
  `REGISTRY` (`modules/mod.rs`).
- **Service:** a module in `services/src/` implementing `ManagedService`,
  one row in the `services!` table (`app/src/state.rs`).
- **Component or pattern:** in `crates/ui`, with a story in `crates/story`.

## Stories follow the shell

The stories, the workbench (`cargo run -p story --bin workbench`) and the
`;cfg` previews draw shell surfaces through the same `ui::patterns` builders
the shell uses: `BarSpec` for the bar's size, shape, surface and ctx,
`parts::section` and `Chrome` for its islands, `surface_for` and the surface
chrome for panels, `ui::patterns::preview` for the `;cfg` miniatures. A
profile picked in the workbench therefore changes a story exactly as it
changes the shell.

To add a surface story without drift:

- Build it from the shell's builder and `BarSpec`; keep only data in the
  story (labels, numbers, icons, which state is shown).
- Never size, colour or round it yourself. `crates/ui/tests/token_audit.rs`
  covers `crates/story` too: a new literal fails the ratchet, and
  `shell_stories_use_the_shell_builders` fails any `stories/*_states.rs`,
  `bar.rs`, `shell_parts.rs` or `workbench/pages.rs` whose code (comments
  aside) names `BarCtx`, `BarChip`, `BarSegment`, `ChipGeometry`,
  `surface_for(`, `theme.surface(`, `().surface(`, `surface_background` or
  `element_background`.
- A literal that is truly fixture data gets a `# why` line above its entry in
  `token_audit.baseline`.

If you add or remove a service or window, update
`docs/public/architecture.svg` in the same PR. It's plain SVG written by
Claude, so ask an AI agent to update it or edit it by hand. The header comment
documents the grid.
