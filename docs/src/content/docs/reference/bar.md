---
title: Bar
description: Bar configuration reference.
---

The `[bar]` section controls the status bar position, size, style and widget layout.

## Options

| Option     | Type       | Default                                            | Description                                        |
| ---------- | ---------- | -------------------------------------------------- | -------------------------------------------------- |
| `size`     | `float`    | `36.0`                                             | Thickness in pixels of the bar, or of each island with `bubbles`. |
| `position` | `string`   | `"top"`                                            | Screen edge: `left`, `right`, `top`, or `bottom`.  |
| `style`    | `string`   | `"bubbles"`                                        | `bubbles` (floating islands), `attached`, `floating` or `frame`. |
| `start`    | `array`    | `["LauncherBtn", "Workspaces", "SysInfo"]`         | Widgets in the start section.                      |
| `center`   | `array`    | `["ActiveWindow"]`                                 | Widgets in the center section.                     |
| `end`      | `array`    | `["Mpris", ["Systray", "KeyboardLayout"], "Settings", ["Clock", "Notifications"]]` | Widgets in the end section.                     |

Vertical layout is used when `position` is `left` or `right`. Horizontal layout is used for `top` or `bottom`.

## Islands

With `style = "bubbles"`, the default, the bar has no surface. Each entry of
`start`, `center` and `end` is its own island: a pill `size` px thick, 12 px
from the screen edge and 8 px from the next island. The layer and the
exclusive zone are `size` plus both margins: 60 px by default.

A nested list puts several widgets in one island. A 1 px divider separates
them, except next to a chip such as the notification bell:

```toml
end = ["Mpris", ["Systray", "KeyboardLayout"], "Settings", ["Clock", "Notifications"]]
```

A plain name is an island of its own, so a layout without nested lists keeps
one island per widget. An island with nothing to show (no media player, no
tray icon, no focused window) is hidden.

`[bar.segments]` changes the islands: `gap` between islands, `inset` between
an island and the screen, `padding` inside both ends of every island (unset,
each widget uses its own).

The `;cfg` Look presets are **Floating** (the islands, the stock look) and
**Blocky** (an attached bar with flush, square segments). The Rounded preset
is removed: its keys are the Floating keys, and `style = "rounded"` loads as
`bubbles` with a warning.

The Floating preset now means the islands (`style = "bubbles"`, `size = 36`),
not `style = "floating"`. A config with the keys of the old Floating preset
keeps its floating bar and shows as Custom. Islands draw no chips, so they
ignore `widget_background` and `widget_border`.

## Example

```toml
[bar]
size = 40.0
position = "top"
start = ["LauncherBtn", "Workspaces"]
center = ["Clock"]
end = ["Mpris", "Systray", "KeyboardLayout", "Settings"]
```

## Widget names

| Name             | Aliases                 |
| ---------------- | ----------------------- |
| `LauncherBtn`    | `Launcher`              |
| `Workspaces`     |                         |
| `ActiveWindow`   | `WindowTitle`           |
| `SysInfo`        |                         |
| `Clock`          |                         |
| `Systray`        | `Tray`                  |
| `KeyboardLayout` |                         |
| `Mpris`          | `Media`, `Player`       |
| `Notifications`  | `Notification`          |
| `Settings`       | `Info`, `ControlCenter` |
| `Battery`        |                         |

Unknown names are ignored and logged as warnings.

## Module Configuration

Each module can be configured in the `[bar.modules.<module_name>]` section.

### Clock Module

| Option                | Type     | Default                | Description                                   |
| --------------------- | -------- | ---------------------- | --------------------------------------------- |
| `format_horizontal`   | `string` | `"%a %d %b  %H:%M"`   | Time format for horizontal bars (strftime). A double space splits the muted date from the time. |
| `format_vertical`     | `string` | `"%H\n%M"`            | Time format for vertical bars (strftime), one line per `\n`. |

### Battery Module

The Settings island already shows the battery. The standalone Battery widget
draws the same block, for custom layouts, and hides when there is no battery.

| Option            | Type    | Default | Description                    |
| ----------------- | ------- | ------- | ------------------------------ |
| `show_icon`       | `bool`  | `true`  | Display battery icon.          |
| `show_percentage` | `bool`  | `true`  | Display battery percentage.    |

### Workspaces Module

Workspace `n` shows glyph `(n - 1) % 10` of the curved set. The active
workspace is a pill in its own colour, which repeats from workspace 7. The
module has no options: `show_icons` and `show_numbers` are removed and
ignored with a warning.

### System Info Module

| Option      | Type   | Default | Description           |
| ----------- | ------ | ------- | --------------------- |
| `show_cpu`  | `bool` | `true`  | Display CPU usage.    |
| `show_memory`| `bool` | `true`  | Display memory usage. |
| `show_temp` | `bool` | `false` | Display CPU temperature. |

### System Tray Module

| Option      | Type    | Default | Description           |
| ----------- | ------- | ------- | --------------------- |
| `icon_size` | `float` | `15.0`  | Tray icon size in pixels. |

### Media Player Module (Mpris)

| Option      | Type    | Default | Description                 |
| ----------- | ------- | ------- | --------------------------- |
| `show_cover`| `bool`  | `true`  | Display the round cover glyph. |
| `max_width` | `float` | `220.0` | Maximum width in pixels of the title and artist. |

The media island is hidden while no player runs.

### Active Window Module

| Option        | Type      | Default | Description                           |
| ------------- | --------- | ------- | ------------------------------------- |
| `max_length`  | `integer` | `0`     | Characters kept before a word-boundary cut. `0` leaves the cut to the island width. |
| `show_app_icon` | `bool`  | `true`  | Display application icon.             |

A vertical bar shows the app icon only.

### Keyboard Layout Module

| Option     | Type   | Default | Description              |
| ---------- | ------ | ------- | ------------------------ |
| `show_flag`| `bool` | `false` | Display a flag emoji before the layout code. |

### Launcher Button Module

| Option | Type     | Default | Description          |
| ------ | -------- | ------- | -------------------- |
| `icon` | `string` | `"glyph_quatrefoil"` | Icon on the launcher disc. See [Icons](#icons). |

### Icons

Anywhere the config takes an icon, the value is either:

- **a built-in name** — the file stems under `crates/assets/icons/`, without
  the `.svg`: `icon = "layers"`, `icon = "battery_low"`.
- **a path to your own file** — anything containing `/`, or starting with
  `~`: `icon = "~/.config/gpuishell/icons/mine.svg"`. An `.svg` is tinted by
  the theme like a built-in; PNG and JPG render as-is. A relative path needs
  a `./` prefix, so a bare name is never mistaken for one.

A value that resolves to neither is ignored with a warning in the log, and
the built-in icon is used — a stale icon never invalidates the rest of your
config.

### Settings Module

The Settings island shows privacy chips (microphone, camera or screen in
use), then network, volume, Bluetooth and the battery. A low battery is a
chip. A leaf marks Power Saver and a zap marks Performance; Balanced shows
no mark. The Settings module has no configuration options.

## Configuration Example with Modules

```toml
[bar]
size = 40.0
position = "top"
start = ["LauncherBtn", "Workspaces"]
center = ["Clock"]
end = ["Mpris", ["Systray", "KeyboardLayout"], "Settings"]

[bar.modules.clock]
format_horizontal = "%H:%M"

[bar.modules.battery]
show_percentage = true

[bar.modules.mpris]
show_cover = false
max_width = 300.0

[bar.modules.keyboard_layout]
show_flag = true
```
