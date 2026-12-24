---
title: Configuration
description: Overview of GPUi Shell configuration files.
---

GPUi Shell loads configuration from:

- `$XDG_CONFIG_HOME/gpuishell/config.toml`
- or `~/.config/gpuishell/config.toml` (fallback)

If the file does not exist, the shell writes a short commented one on startup. It sets no key, so each setting keeps the default of the version you run. Changes are hot-reloaded automatically. Most settings can also be edited from the launcher with `;cfg`, which rewrites only the keys you change (see the [Config Module](/reference/launcher/#config-module)).

## `config.toml` example

```toml
[bar]
position = "top"
start = ["LauncherBtn", "Workspaces", "SysInfo"]
center = ["ActiveWindow"]
end = ["Mpris", ["Systray", "KeyboardLayout"], "Settings", ["Clock", "Notifications"]]

[launcher]
margin_top = 100.0
margin_right = 0.0
margin_bottom = 0.0
margin_left = 0.0

[launcher.cards]
show = ["clock", "now-playing", "notifications", "extensions"]
weather_city = ""
commits_folder = ""

[osd]
position = "right"

[dock]
position = "bottom"
monitors = "primaryonly"
visibility = "intelligent-hide"
hover_effect = "lift"
pinned = ["firefox.desktop"]

[control_center.power_actions]
lock = "loginctl lock-session"
sleep = "systemctl suspend"
reboot = "systemctl reboot"
poweroff = "systemctl poweroff"
```

With a `weather_city`, the weather card sends that name and its coordinates to [Open-Meteo](https://open-meteo.com/), which gives the weather with the licence [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [Weather](/gpui-shell/reference/launcher/#weather).

## Sizes and opacity live in `theme.toml`

`config.toml` holds placement, behaviour and content: positions, edges,
alignment, monitors, margins, gaps, styles and widgets. The sizes of the
shell surfaces (bar thickness and padding, bubbles spacing, launcher and
notification sizes, dock and tray icons, the OSD) and their per-surface
opacity are design tokens in `theme.toml` under `[tokens.size]`,
`[tokens.radius]` and `[tokens.surface]`; editing them there resizes the
windows on a hot reload.

```toml
# theme.toml
[tokens.size]
bar_thickness = 10    # 40 px at the default 4 px grid unit
dock_icon = 12        # 48 px

[tokens.surface]
bar = 0.9
```

The old `config.toml` keys (`bar.size`, `bar.padding`, `bar.segments.*`,
`bar.floating.radius`, `bar.frame.radius`, `bar.frame.thickness`,
`frame.thickness`, `frame.radius`, `frame.opacity`,
`bar.modules.tray.icon_size`, `dock.icon_size`, `launcher.width`,
`launcher.height`, `notification.center_width`, `center_height`,
`popup_width`, `popup_height`, and the `opacity` of `[bar]`, `[dock]`,
`[launcher]`, `[notification]`, `[osd]` and `[panels]`) are deprecated. For
one release each still applies, with a warning in the log and a note from
`gpuishell --validate` naming its token; when `theme.toml` sets that token
too, the token wins. The shell never writes them back. The full table is in
the [theme reference](/gpui-shell/reference/theme/#moved-from-configtoml).

## Frame

The `[frame]` section draws a band around the work area with rounded inner
corners. An attached bar and a taskbar dock (`style = "attached"`,
`stretch = true`, `reserve_space = true`) become sides of the frame, as deep
as they are; a floating bar or dock sits inside it. Windows are kept inside
the frame.

```toml
[frame]
enabled = true
```

Its geometry is in `theme.toml`: `[tokens.size] bar_frame_thickness` (the
band on the edges nothing sits on), `[tokens.radius] bar_frame` (the inner
corners) and `[tokens.surface] frame` (the band's opacity; unset, it matches
the bar). `frame.thickness`, `frame.radius` and `frame.opacity` are
deprecated like the other moved keys.

`bar.style = "frame"` is the old spelling of an attached bar with the frame
on; it still works.

## Dock

The `[dock]` section configures the pinned and running application dock.

```toml
[dock]
enabled = true            # false removes the dock
position = "bottom"       # "top", "bottom", "left", or "right"
style = "floating"        # "floating" (12 px from the edge, rounded) or "attached" (flush to the edge)
stretch = false           # true spans the whole edge
align = "center"          # "start", "center" or "end": where the icons sit along the edge
launcher = false          # true adds a button at the start that opens the launcher, with bar.modules.launcher_btn.icon
reserve_space = false     # true keeps windows off the dock, like the bar; it then never hides
monitors = "primaryonly"  # "primaryonly" or "all"
visibility = "intelligent-hide"
hover_effect = "lift"     # "none", "lift", "magnify", "glow", or "magnify-lift"
pinned = ["firefox.desktop"]
```

The icon size is `[tokens.size] dock_icon` (10 units, 40 px) and the
opacity `[tokens.surface] dock`, both in `theme.toml`; `dock.icon_size` and
`dock.opacity` are deprecated.

`style = "attached"` with `stretch = true`, `align = "start"`, `launcher =
true` and `reserve_space = true` is a taskbar: a strip along the edge that
windows tile against, apps from the left, launcher first. The default is a
floating card that fits its icons and hides when it is in the way.

The dock draws a row on the edge side of each icon: a short pill for one
window, segments for more, the focused window in the accent colour. Keep the
pointer on an icon for half a second for the name of the app.

A dock with no pinned app, no window and no launcher button draws nothing,
takes no clicks and reserves no space. A taskbar that is a side of the
[frame](#frame) stays, since the frame leaves that edge to it.

Right-click an icon for its menu: the app name with "Not running" or "1
window", "Open" (or "New window" when the app runs), the open windows to jump
to when there are two or more, "Pin to dock" or "Unpin from dock", and "Close"
(or "Close all windows"). Pinning from the menu writes `state.toml`, which overrides
`pinned` here. An app started from the dock shows in the launcher's RECENT,
like one started from the launcher.

`visibility` accepts (ignored while `reserve_space` is on):

- `"always-visible"`: the dock never hides.
- `"intelligent-hide"` (default): the dock hides when focus leaves its monitor and reappears at its edge.
- `"dodge-windows"`: the dock hides only while a window on its monitor's current workspace covers it, and comes back when the pointer reaches its edge or nothing is in the way. On compositors without window geometry (Niri), any window on that workspace counts as covering it.

## Services

`[services]` sets how each service starts: `"eager"` (default) starts it with
the shell, `"lazy"` on first use, `"off"` never. Keys are the service names in
lowercase (`sysinfo` for System Info): `audio`, `network`, `bluetooth`,
`upower`, `mpris`, `notifications`, `tray`, `sysinfo`, `privacy`, `wallpaper`,
`brightness`, `clipboard`, `session`, `widgets`. The compositor always runs.

```toml
[services]
bluetooth = "off"
clipboard = "lazy"
```

A mode set from `;svc` is saved to `state.toml` and overrides the one here.

## Command line

`gpuishell` starts the shell. While it runs, another call talks to it:

| Command | Effect |
| ------- | ------ |
| `gpuishell` | Open or close the launcher |
| `gpuishell --input "text"` | Open the launcher with `text` typed in |
| `gpuishell --toggle <name>` | Open or close a panel, show an OSD with the current level, or start, stop or cancel a [capture](/gpui-shell/reference/launcher/#capture-module). `<name>` is `calendar`, `control-center`, `notification-center`, `osd-volume`, `osd-brightness`, `screenshot`, `scan-qr`, `read-text`, `pick-color`, `record-region` or `record-screen` |
| `gpuishell --validate` | Check the config files and exit |

`Escape` closes the open panel, and a panel closes the launcher when it opens. A panel opened with `--toggle` takes the keyboard. It opens on the focused output, under its bar widget (`Clock`, `Settings` or `Notifications`) as a click would. When that bar does not show the widget, it sits in the corner at the end of the bar's edge. Bind it like the launcher:

```ini
bind = $mainMod, N, exec, gpuishell --toggle notification-center
```

## Cache

Thumbnails of image files (application icons included), theme previews,
clipboard images and notification images go to `$XDG_CACHE_HOME/gpuishell/`,
else `~/.cache/gpuishell/`, else `$XDG_RUNTIME_DIR/gpuishell-cache/`. With none
of the three the shell keeps no disk cache; it never falls back to `/tmp`. An
image from an `http` or `https` address, such as an album cover, stays in memory
only. Thumbnail, clipboard and notification files are readable by you only
(folders `0700`, files `0600`).

## Removed keys

A key that a new version no longer uses does not stop the load. The shell ignores it and logs a warning.

- `[launcher.modules.help]`: the Help module is removed. Type `?` in the launcher to show the modules.
- `launcher.modules.wallpaper.columns`: the wallpaper grid always has two columns.
- `bar.modules.workspaces.show_icons` and `bar.modules.workspaces.show_numbers`: workspaces show glyphs.
- `bar.style = "rounded"`: the Rounded style is removed. The value loads as `"bubbles"`, the islands of the Floating profile.

See the individual reference pages for details on each section:

- [Bar](/gpui-shell/reference/bar/)
- [Launcher](/gpui-shell/reference/launcher/)
- [OSD](/gpui-shell/reference/osd/)
- [Control Center](/gpui-shell/reference/control-center/)
- [Theme](/gpui-shell/reference/theme/)
