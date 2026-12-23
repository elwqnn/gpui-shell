# Roadmap to 1.0

GPUi Shell is at **v0.1.3**. This document is the public plan for getting to
**1.0**: what "1.0" means, the milestones on the way there, and where help is
most welcome.

It is a living document. Items move, get split, or get dropped as we learn.
If you think something is missing or mis-prioritised, open a
[discussion or issue](https://github.com/andre-brandao/gpui-shell/issues) -
that is exactly the feedback this file exists to collect.

## What 1.0 means

1.0 is a promise about **stability**, not about feature count. When we tag it:

1. **Your config keeps working.** `config.toml` and `theme.toml` keys are
   documented and stable. Breaking changes before 2.0 come with a deprecation
   period and a warning from `gpuishell --validate`.
2. **It survives a day of real use.** Services recover on their own from
   D-Bus hiccups, daemon restarts and compositor reloads, and nothing leaks
   threads, memory or file handles over a long session.
3. **It works on every supported compositor.** Hyprland, Niri and Mango each
   have the same bar, launcher and control-center features, including
   multi-monitor setups.
4. **It is easy to install.** Nix is first-class, and there are packages or
   build instructions for other common distros.
5. **It is easy to contribute to.** CI checks every PR, the architecture is
   documented, and there is a clear path from "I want to help" to a merged PR.

Out of scope for 1.0: X11 support, bar extensions and a scripting API (see
[After 1.0](#after-10)), and compositors other than the three above.
[Launcher extensions](docs/src/content/docs/reference/extensions.md) exist
already, with manifest schema 1.

## How to read this

- Milestones are roughly ordered. Items inside a milestone can mostly be done
  in parallel.
- This file is the tracker. Only items that need a discussion get a GitHub
  issue, and those are linked from their item.

---

## v0.2: Contributor foundations

_Goal: make outside contributions safe and pleasant before asking for them._

- [ ] Add a LICENSE (GPL-3.0 proposed in #41, replacing #40).
- [x] CI workflow on every PR: `cargo fmt --check`, `cargo clippy -- -D warnings`,
      `cargo test`, `nix build`.
- [x] Expand `CONTRIBUTING.md`: dev setup (`nix develop`), crate layout, how to
      run the story gallery (`cargo run -p story`), commit style, and how to
      pick an issue.
- [x] Developer section on the docs site: development setup, and an
      architecture page with a hand-drawn diagram.
- [x] Temporary guides for the current Rust API:
      [adding a bar module](docs/src/content/docs/developer/unstable/bar-module.md)
      and [adding a launcher module](docs/src/content/docs/developer/unstable/launcher-module.md).
      They get rewritten once the module APIs settle (v0.4).
- [x] Issue templates: add a "compositor + version" field to the bug report.

## v0.3: Reliability

_Goal: the shell runs for days without a restart._

Services lifecycle (do these in order):

- [x] Service cancellation: stop/restart actually stops the old run.
- [x] Service supervision: retry with backoff instead of dying on the first
      error, replacing the hand-rolled retry loops in tray/mpris.
- [x] Command dispatch through a per-service job queue instead of a mix of
      inline calls, foreground `cx.spawn` and a thread per command.
- [x] Compositor as a managed service, with a `RunToken` and a supervised
      reconnect after a compositor reload kills the IPC socket.

Known bugs:

- [x] Workspaces widget doesn't scope to its own monitor (#33).
- [x] Wallpaper picker decodes every wallpaper at full resolution and never
      frees them (#39).

Hardening:

- [x] Remove `.expect`/`unwrap` panics on startup paths, and fail with a
      readable error instead (e.g. no compositor detected).
- [ ] Long-session soak test: script that runs the shell for 24h while
      sampling RSS, threads and fds (builds on the existing profiling
      scripts).

## v0.4: Bar modules & launcher

_Goal: a stable way to extend the bar and launcher, and a launcher good
enough to replace rofi/walker as a daily driver._

Module APIs. The design discussion is open now, and the code lands here:

- [ ] Bar module API: registration without editing a central enum,
      per-module config tables, the monitor a module is on, and a shape a
      post-1.0 plugin system (Lua, TypeScript or Rust, to be decided) can
      target unchanged.
- [x] Launcher module API: a config table per module, `&mut self` and a real
      `Context`, so stateful modules drop their interior-mutability
      workarounds, and one path for click and Enter.
- [x] Port the built-in bar modules and launcher modules to the new APIs.
- [x] [Launcher extensions](docs/src/content/docs/reference/extensions.md): a
      folder with a manifest and a program that prints JSON adds a module.
- [ ] Rewrite the "Adding a bar module" and "Adding a launcher module" guides
      against the new APIs, and move them out of `developer/unstable/`.

Launcher quality:

- [x] Fuzzy matching with ranking and match highlighting (`nucleo-matcher`)
      to replace per-module `contains` filters, except the shell history.
- [x] Render path: a virtual list (`VariableList`) instead of measure-all, and
      parse the query once per change instead of once per row.
- [x] Unify the launcher and panel window registries so only one surface is
      open at a time.
- [x] Universal search: text with no prefix searches apps, commands,
      settings, windows, the clipboard and modules at the same time.

Input:

- [x] Shared key contexts, so navigation and text editing are bound once
      instead of copied across the launcher, control center and dock:
      `TextField` for every text field, `Panel` for every panel and menu.
      The launcher list keeps its own keys.
- [ ] User-configurable keybindings in `config.toml`.

New launcher modules, written against the new API (propose yours):

- [x] Calculator, clipboard history, power/session commands.
- [x] Emoji picker.
- [x] Passwords from the `pass` store.
- [x] Region screenshots and a QR code reader.
- [x] Text from the screen and a colour picker.

## v0.5: Polish, performance & consistency

_Goal: every module feels finished, on every compositor._

Code health (each item independent):

- [x] Registry macro for `Services`, so adding a service touches one list
      instead of five.
- [ ] Split hot fields (network throughput, sysinfo) out of whole-struct
      signals so they stop re-rendering every subscriber.
- [x] Shared launcher row (`ui::patterns::IndexRow`), so the shell and web
      modules are no longer near line-for-line copies.
- [x] Rethink `memory_bytes()`: the `heap_size!` macro replaces the
      hand-written size arithmetic in 12 services.

Parity & UX:

- [ ] Compositor feature matrix in the docs (Hyprland / Niri / Mango × every
      bar module and launcher module), with gaps filed as issues.
- [ ] Multi-monitor audit: bar, OSD, notifications and dock on hotplug and
      scale changes.
- [x] Accessibility pass: keyboard reachability of every control-center
      control, and contrast checks for the text and icons of built-in themes.
- [ ] Accessibility, the rest: keyboard access to the bar and the dock, and
      contrast checks for the status colours (success, warning, error).
- [x] Every `ui::patterns` surface and bar module has a story in
      `cargo run -p story`.

## v0.6: Configuration

_Goal: change settings without opening an editor._

- [x] Config module: browse and change settings (bar layout, modules,
      launcher, services) from the launcher instead of editing
      `config.toml` by hand. It writes only the edited keys of
      `config.toml`, and keeps the user's comments and formatting. The
      dock pins and the service modes from `;svc` go to `state.toml`.

## v0.9: Release candidate

_Goal: freeze the surface and get it in front of as many users as possible._

- [ ] Config schema audit: rename or remove anything we don't want to support
      for years, and document every key with its default.
- [ ] Deprecation mechanism: old keys still load, and `--validate` and a
      notification say what to change.
- [ ] Packaging beyond Nix: AUR package, and a static/portable release tarball.
      Fedora/Debian would be welcome too.
- [ ] aarch64-linux release builds (already stubbed in `release.yml`).
- [ ] Changelog generated from conventional commits.
- [ ] Replace the README's "early development" notice with a stability
      statement.

## 1.0

- [ ] All of the above are done or explicitly deferred.
- [ ] Two weeks on an RC with no release-blocking bugs.
- [ ] Tag, announce, celebrate.

---

## After 1.0

Ideas we're interested in but won't block 1.0 on. Discussion welcome:

- Bar extensions, and a scripting API for third-party bar modules and launcher
  modules, built on the bar module and launcher module APIs from v0.4
- Lock screen and idle integration
- More compositors (Sway, river)
- Theme sharing / importing from other ecosystems (base16, matugen)

## How to get involved

1. Pick an unchecked item. If it links an issue, read the discussion there
   first.
2. For anything bigger than a small fix, open an issue to sketch your
   approach before writing code.
3. Open a PR against `dev`.

Not sure where to start? Open an issue describing what you use GPUi Shell for
and what bothers you most. That feedback shapes this roadmap too.
