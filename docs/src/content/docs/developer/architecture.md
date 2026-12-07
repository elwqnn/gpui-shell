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

- **Read:** `AppState::audio(cx).subscribe()`, passed to `state::watch`, which
  updates the widget and calls `cx.notify()`. Use `.get()` for a one-off read.
- **Write:** widgets call `dispatch(Command)`, never mutate state. It queues
  the command on the service's `JobQueue` (`services/src/jobs.rs`), whose
  worker runs commands one at a time; the result comes back through the same
  signal. `request(Command)` awaits the outcome instead, and the queue's
  in-flight list drives progress indicators.
- **Lifecycle:** `ManagedService` (`services/src/lifecycle.rs`). Each
  `start()` gets a fresh `RunToken`; the run, and its command worker, end
  the moment it is stopped or restarted (`token.run_until_cancelled`), not at
  the next event. Startup mode per service is `eager`, `lazy` or
  `off` (`[services]` in config), and the `;s` launcher module controls them
  at runtime.

The compositor is the exception: it connects at startup, can't be stopped,
and picks its backend (Hyprland, Niri or Mango) at runtime.

## Windows

Every surface is its own layer-shell window:

| Surface             | Layer   | Instances                                              |
| ------------------- | ------- | ------------------------------------------------------ |
| Bar, Dock           | Top     | One per display                                        |
| Panels              | Overlay | One at a time (control center, tray, media, sysinfo)   |
| Launcher            | Overlay | Singleton                                              |
| OSD, notifications  | Overlay | Transient; the shell is the notification daemon        |
| Frame               | Top     | One per display: draws `bar.style = "frame"` and, while a panel is open, catches clicks outside it to close it |
| Frame exclusion     | Overlay | Three invisible strips per display that keep windows inside the frame |

Windows are matched to compositor monitors by output name
(`state::monitor_for_display`), never by position or order.

## Config and IPC

- The shell writes `config.toml` only from the `;cfg` editor, through
  `config::store`: only the edited keys change (`toml_edit`), so comments and
  formatting survive. What it persists on its own (dock pins, service modes)
  goes to `state.toml`, which overrides config. The theme module also saves
  `theme.toml`.
- Both files hot-reload. A broken file keeps the last good value and raises a
  notification, and `gpuishell --validate` shows the error.
- A second `gpuishell` invocation talks to the running one over
  `$XDG_RUNTIME_DIR/gpuishell.sock` (it toggles the launcher).

## Adding things

- **Bar module:** a directory in `app/src/bar/modules/` exposing a
  `BarWidgetDescriptor`, listed once in `modules/mod.rs`.
- **Launcher module:** a directory in `app/src/launcher/modules/` implementing
  `LauncherPage`, registered in `modules/mod.rs`.
- **Service:** a module in `services/src/` implementing `ManagedService`,
  registered in `app/src/state.rs` and the `[services]` config.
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
