---
title: Development setup
description: Build, run, test and profile GPUi Shell from source.
---

To run the shell, you need a Wayland session on Hyprland, Niri or Mango.
Building works anywhere.

## With Nix (recommended)

```bash
git clone https://github.com/andre-brandao/gpui-shell
cd gpui-shell
nix develop        # or `direnv allow`
cargo run
```

The dev shell provides the same toolchain (stable 1.100.0, from
`rust-toolchain.toml`) and system libraries that CI uses.

## Without Nix

Install Rust via rustup (`rust-toolchain.toml` pins stable 1.100.0 and selects
it automatically), plus the development headers for:

`wayland`, `libxkbcommon`, `vulkan-loader`, `fontconfig`, `freetype`,
`openssl`, `libpulseaudio`, `pipewire`, `systemd` (libudev), `libxcb`, and
`clang` (for bindgen).

[`nix/shell.nix`](https://github.com/andre-brandao/gpui-shell/blob/main/nix/shell.nix)
has the authoritative list.

## Useful commands

```bash
cargo run                         # run the shell
cargo run -- --input ";s"         # open the launcher on a view (here: services)
RUST_LOG=debug cargo run          # verbose logging
cargo run -p story                # component gallery
scripts/story-diff.sh HEAD~1      # stories that look different after the last commit
cargo run -- --validate           # check config.toml / theme.toml and exit
scripts/flamegraph.sh --launch    # CPU profile
scripts/heaptrack.sh              # heap profile
```

A running shell owns the IPC socket, so a second `cargo run` only toggles
the launcher of the first one. Stop your installed shell before running a
dev build.

## Sandbox

`scripts/sandbox.sh` runs the real shell in a nested Hyprland, isolated from
your session. Use it to test notifications, the tray, panels and the
launcher without stopping your own shell. Hyprland is required.

```bash
scripts/sandbox.sh start                  # build, start Hyprland on workspace 10, run the shell
scripts/sandbox.sh notify "Title" "Body"  # notify-send on the sandbox bus
scripts/sandbox.sh input ";s"             # gpuishell --input in the sandbox
scripts/sandbox.sh capture out.png        # grim the sandbox output (waits 1 s)
scripts/sandbox.sh run hyprctl layers     # any command inside the sandbox
scripts/sandbox.sh stop                   # kill everything, remove its files
```

The nested Hyprland opens as a window on workspace 10, which keeps rendering
while hidden. The sandbox has its own `XDG_RUNTIME_DIR`
(`/tmp/gpuishell-sb-$UID`), its own session bus with D-Bus activation off,
and a copy of your `gpuishell` config, so no socket, bus name or config
write reaches your session. The system bus is shared, so Wi-Fi, Bluetooth
and power actions still apply to the machine. Audio and PipeWire are not
reachable from it.

`start` builds with `nix develop --command cargo build -p gpuishell`, the
same build as `cargo run`, and runs it with the dev shell's libraries and the
flake's mesa, because the host's Vulkan drivers need a newer glibc. Set
`GPUISHELL_BIN` to run another binary as is, with no build.

## Checks

CI runs these on every pull request:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
nix build
```

## Conventions

- **Timers:** use `cx.background_executor().timer(duration).await` inside
  GPUI tasks, never `tokio::time::sleep`.
- **Theme:** read colors from `cx.theme()` and sizes from the tokens
  (`ui::tokens()`). Use `px()` for spacing, and a `TextRole` for text: its
  size comes from `[tokens.text]` in `theme.toml`.
- **Icons:** add an SVG to `crates/assets/icons/` (from
  [Lucide](https://lucide.dev)). The asset bundle rebuilds automatically.
- **Logging:** use `tracing` macros (`debug!`, `warn!`, ...), not `println!`.
- **Config:** the shell writes `config.toml` only from `;cfg`, and only the
  edited keys, so comments and formatting survive. Anything it persists on its
  own goes to `state.toml`.
- **UI layering:** primitives go in `ui::components`, composite shell chrome
  in `ui::patterns`. State, keybindings and config stay in `app`. Every
  component or pattern gets a story in `crates/story`.

## The docs site

This site lives in `docs/` (Astro + Starlight):

```bash
cd docs
bun install
bun run dev
```

It deploys to GitHub Pages on every push to `main` that touches `docs/`.
