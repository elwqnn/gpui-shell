![Trailer](./docs/public/trailer.gif)

<!--![Banner](./docs/public/banner-dark.png)-->

A Wayland desktop shell built with GPUI (Zed's UI framework) in Rust. Provides a
system bar, command launcher, and control center for Hyprland, Mango and Niri
compositors.

> [!WARNING]
> **Early Development Notice**
> This project is in early development and contains a significant amount of AI-generated code. It started as an experiment to test the latest AI models' capabilities and went much further than expected in a surprisingly short time. I'm actively working on fixing bugs and optimizing the codebase, but as I'm still learning Rust, there may be rough edges. Contributions and feedback are welcome!

## Scope

GPUi Shell aims to be a lightweight, modular desktop shell replacing components
like waybar, swaync, rofi/walker, and wlogout. It integrates deeply with Linux
desktop ecosystems via D-Bus while providing a modern, GPU-accelerated UI.

## Showcase

![Desktop](./docs/public/showcase/desktop.png)

https://github.com/user-attachments/assets/71003c4b-8b02-4585-8ddb-17560c27b389

### One shell, many looks

The floating bar above is the default. Every other look is config only: `bar.style`, `radius_scale` and `opacity`
in `theme.toml`, and a Base16 palette.

| | |
|---|---|
| Blocky, `radius_scale = 0` | ![Blocky bar](./docs/public/showcase/bar-blocky.png) |
| Bubbles | ![Bubbles bar](./docs/public/showcase/bar-bubbles.png) |
| Frame | ![Frame bar](./docs/public/showcase/bar-frame.png) |
| Light palette | ![Light bar](./docs/public/showcase/bar-light.png) |

| Blocky | Light |
|---|---|
| ![Blocky look](./docs/public/showcase/look-blocky-launcher.png) | ![Light look](./docs/public/showcase/look-light-launcher.png) |
| **Frame** | **Vertical** |
| ![Frame look](./docs/public/showcase/look-frame.png) | ![Vertical bar](./docs/public/showcase/look-vertical.png) |

### Launcher

| Apps `@` | Wallpapers `;wp` |
|---|---|
| ![Apps](./docs/public/showcase/launcher-apps.png) | ![Wallpapers](./docs/public/showcase/launcher-wallpaper.png) |
| **Themes `~`** | **Config editor `;cfg`** |
| ![Themes](./docs/public/showcase/launcher-themes.png) | ![Config editor](./docs/public/showcase/launcher-config-editor.png) |
| **Services `;svc` (`;s`)** | **System info `;sys`** |
| ![Services](./docs/public/showcase/launcher-services.png) | ![System info](./docs/public/showcase/launcher-sysinfo.png) |
| **Media `;m`** | **Calculator `=`** |
| ![Media](./docs/public/showcase/launcher-media.png) | ![Calculator](./docs/public/showcase/launcher-calculator.png) |
| **Web search `!`** | |
| ![Web search](./docs/public/showcase/launcher-web.png) | |

### Control center

![Control center](./docs/public/showcase/control-center.png)

## Features

### Bar & Widgets

- **Wayland layer-shell** status bar (top/bottom/left/right)
- **Workspaces** — workspace switcher with click to switch
- **Active Window** — shows focused window title
- **System Tray** — D-Bus system tray integration (libtray)
- **Clock** — configurable datetime display
- **Keyboard Layout** — current keyboard layout indicator
- **Battery** — battery percentage and charging status
- **SysInfo** — CPU/memory overview widget

### Launcher

- **Command launcher** with prefix-based view routing
- **Applications** `@` — application search and launcher (freedesktop desktop files)
- **Shell** `$` — run shell commands in a terminal
- **Web Search** `!` — search the web with several providers
- **Files** `;file` — browse folders, find files by name, open, rename and trash them
- **Workspaces** `;win` — switch between windows and workspaces
- **Wallpaper** `;wall` — browse and set wallpapers
- **Themes** `;theme` — browse and apply themes
- **Services** `;svc` — inspect, restart and configure the services of the shell
- **System Info** `;sys` — CPU, memory, temperature, network and disks
- **Media** `;media` — control any MPRIS media player
- **Calculator** `=` — evaluate arithmetic
- **Clipboard** `;clip` — search the clipboard history, text and images
- **Passwords** `;pass` — copy, paste or generate a password with `pass`
- **Emoji** `;emoji` — find an emoji by its name or its shortcode
- **Capture** `;cap` — take a screenshot of a region, record a region or the screen, scan a QR code, copy the text on the screen or pick a colour
- **Commands** `;cmd` — switch the system controls and the session
- **Config** `;cfg` — edit `config.toml`
- **Extensions** — add your own module with [a manifest and a program](docs/src/content/docs/reference/extensions.md)
- **Home** — `?` lists every module with its prefix; plain text searches apps, commands, settings, windows, workspaces and the clipboard at the same time

### Control Center

- **Audio** — volume control with PulseAudio (libpulse-binding)
- **Brightness** — screen brightness control
- **Network** — WiFi/Bluetooth toggle via NetworkManager (libnm)
- **Bluetooth** — device pairing and connection (bluez)
- **Power** — battery status and session power actions (UPower)
- **Notifications** — notification center with Do Not Disturb
- **Media** — MPRIS media player controls

### OSD (On-Screen Display)

- Volume and brightness indicators on key press

### System Integration

- **Compositor abstraction** — auto-detects Hyprland, Mango or Niri
- **Single-instance** — running again opens launcher (via socket)
- **Privacy mode** — temporarily disable screenshare/camera indicators
- **Applications** — desktop file parsing and icon loading

## Quick Start

Try GPUi Shell without installing:

```bash
nix run github:andre-brandao/gpui-shell
```

## Documentation

Full documentation is available at **https://andre-brandao.github.io/gpui-shell/**

- [Installation](https://andre-brandao.github.io/gpui-shell/guides/installation/)
- [Configuration](https://andre-brandao.github.io/gpui-shell/reference/configuration/)

## Architecture

[![GPUi Shell architecture](docs/public/architecture.svg)](docs/public/architecture.svg)

How the pieces fit together: [architecture](docs/src/content/docs/developer/architecture.md).

## Roadmap

See [ROADMAP.md](ROADMAP.md) for the plan to 1.0, and the
[open design discussions](https://github.com/andre-brandao/gpui-shell/issues?q=is%3Aissue%20state%3Aopen%20label%3Adesign)
to vote and share ideas.

## Thanks

- [zed](https://github.com/zed-industries/zed): rendering and ui design (gpui).
- [gpui-component](https://github.com/longbridge/gpui-component): ui code copied
  from here.
- [mgs](https://github.com/wuliuqii/mgs): For the initial idea and inspiration.
- [ashell](https://github.com/MalpenZibo/ashell): For the initial idea and
  inspiration.

## My other attempts

- [iced-shell](https://github.com/andre-brandao/icedshell): A shell written in
  Rust using the iced framework. (i did not like iced that much)
- [svelte-shell](https://github.com/andre-brandao/tauri-shell): A shell written
  using Tauri + Svelte. (Too slow)

And some others that are not on github using [ags](https://aylur.github.io/ags/)
or [quickshell](https://github.com/quickshell-mirror/quickshell)
