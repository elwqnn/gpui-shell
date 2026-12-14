# AGENTS.md

AI agent guidance for working with GPUi Shell.

## What is GPUi Shell?

A Wayland desktop shell/status bar built with GPUI (Zed's UI framework) in Rust.
Provides a system bar, command launcher, and control center for Hyprland and Niri
compositors.

## Quick Start

```bash
nix develop        # Enter dev shell (or use direnv)
cargo run          # Run the app
cargo clippy       # Lint
nix build          # Release build
```

Binary: `gpuishell --input "text"` opens launcher with pre-filled text.

## Codebase Structure

```
crates/
├── app/         Main binary, UI components (bar, launcher, panels)
├── services/    System integration (D-Bus, compositor, audio, network, etc.)
├── ui/          Shared components and theme system
│   ├── components/  Primitives (Button, List, ...) - re-exported by `use ui::*`
│   └── patterns/    Composite shell surfaces (LauncherFrame) - always
│                    spelled `ui::patterns::X`, never in the root glob
└── assets/      Embedded SVG icons
```

## Key Patterns

### Services (Reactive State)

Each service derefs to a `ServiceCore<T, C>` (`crates/services/src/core.rs`):
a `Mutable<T>` of state, its `Lifecycle` and a `JobQueue<C>` (`C = ()` when it
takes no commands). Services add no `subscribe`/`get`/`dispatch` of their own:

```rust
let audio = AppState::audio(cx).subscribe();   // reactive updates
let network = AppState::network(cx).get();     // snapshot
AppState::compositor(cx).dispatch(CompositorCommand::FocusWorkspace(id));
```

Services are global singletons accessed via `AppState` (`crates/app/src/state.rs`).

Each one implements `ManagedService` (`crates/services/src/lifecycle.rs`).
`start()` calls `ServiceCore::begin`, which opens a fresh `RunToken` and the
command worker, then chains the listener on it; a stop or restart retires the
old run at once, not at its next event. Async listeners run on the shared tokio
runtime through `token.supervise(name, |token| run(..))` (never a thread with
its own runtime): one attempt returns `Err` on any failure and never retries
on its own; the supervisor backs off and runs it again. Blocking ones
(PulseAudio, PipeWire, compositor sockets) use `token.supervise_blocking` on
their own thread and wake their native loop with `token.wake_on_cancel`.

- Run shape: `snapshot_then_listen`. The listener returns `Ok` when the
  topology changed (refetch and resubscribe) and `Err` when the bus is lost.
- One `watch_property` per D-Bus property. Streams open with the current
  value, so a stream used as a trigger compares against the snapshot.
- `update_if_changed` (`MutableExt`) and `token.write` are the only writes, so
  subscribers wake only on a real change. Never `lock_mut` in a handler.
- inotify goes through `watcher::watch_path`, bus names through
  `bus::claim_bus_name`/`release_bus_name`.
- The `;s` size is `heap_size!(T { fields })` (`crates/services/src/memory.rs`).

Commands go through the `JobQueue` (`crates/services/src/jobs.rs`): `dispatch`
queues, one worker per run executes them in order, and `request` awaits a
result. UI code never `cx.spawn`s a command or blocks on one. Startup mode per
service lives in `config.toml` under `[services]` (`eager`, `lazy` or `off`);
lazy services start on first `AppState::x(cx)` access. The `;s` launcher module
shows status, retained state size and the restart/stop/mode actions.

### Config vs state

`config.toml` and `theme.toml` are hand-written, so the app never serializes
over `config.toml`: what the shell persists itself (dock pins, service modes set
from `;s`) goes to `state.toml` and overrides its `config.toml` counterpart
(`crates/app/src/config/state.rs`). The one writer of `config.toml` is the
launcher config editor, which goes through `config::store` (`apply` edits the
live config and remembers the key, `save` writes every pending key in one
`toml_edit` pass): only the edited keys change, so comments and formatting
survive, and a file that does not parse is never written. The theme writer
merges into `theme.toml` with `toml_edit`, so comments and untouched keys
survive, and a profile writes only the tokens that differ. `write_atomic`
records its bytes, and the config and theme watchers (`FileWatcher`) skip the
shell's own write. A file that stops parsing therefore costs
the session its settings but never the file - hot reload keeps the last good
value, a sticky notification names the file that failed (cleared when it parses
again), and `gpuishell --validate` prints where the parse gave up.

### UI Components

- **Bar** (`crates/app/src/bar/`) — Wayland layer shell status bar with pluggable
  modules
- **Launcher** (`crates/app/src/launcher/`) — Prefix-based command launcher
  (modules implement `LauncherModule` trait)
- **Control Center** (`crates/app/src/control_center/`) — Popup panels for
  system controls
- **Panel System** (`crates/app/src/panel.rs`) — Only one panel open at a time
- **OSD** (`crates/app/src/osd/`) — Volume/brightness on-screen indicators

Their chrome lives in `ui::patterns` (`LauncherFrame`, `BarSurface`/`BarChip`,
`OsdIndicator`, `PanelSurface`); state, keybindings and config stay in `app`.
Every pattern has a story under "Shell Patterns" in `cargo run -p story`.

### Compositor Support

`crates/services/src/compositor/` auto-detects Hyprland or Niri at runtime.
Commands use `CompositorCommand` enum with backend-specific implementations.

## Important Conventions

- **Comments**: small and concise. One line that says *why* when the code
  does not; no narration of what the code already shows, no essays in module
  docs
- **Async timers**: Use `cx.background_executor().timer(duration).await` (NOT
  `tokio::time::sleep`)
- **Theme colors**: Access via `cx.theme().colors()` and `cx.theme().status()`
  - Use `rems()` for text, `px()` for spacing
- **Icons**: SVGs in `crates/assets/icons/`, loaded via GPUI asset system
- **Logging**: `tracing` macros, enable with `RUST_LOG=debug`
- **Styling**: Pure GPUI builder patterns (no CSS)
- **Architecture diagram**: `docs/public/architecture.svg` is hand-maintained
  SVG. When a change adds, removes or renames a service, a window or a crate,
  update its box in the same change, following the layout grid and classes in
  the file's header comment, and keep
  `docs/src/content/docs/developer/architecture.md` in step

## Tech Stack

- **gpui** — UI framework (crates.io, repo zed-industries/gpui, wayland feature)
- **zbus** — D-Bus communication
- **futures-signals** — Reactive state primitives
- **tokio** — Async runtime
