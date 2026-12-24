---
title: Bar
description: Bar configuration reference.
---

The `[bar]` section controls the status bar position, size, style and widget layout.

## Options

| Option     | Type       | Default                                            | Description                                        |
| ---------- | ---------- | -------------------------------------------------- | -------------------------------------------------- |
| `position` | `string`   | `"top"`                                            | Screen edge: `left`, `right`, `top`, or `bottom`.  |
| `style`    | `string`   | `"bubbles"`                                        | `bubbles` (floating islands), `attached`, `floating` or `frame`. |
| `start`    | `array`    | `["LauncherBtn", "Workspaces", "SysInfo"]`         | Widgets in the start section.                      |
| `center`   | `array`    | `["ActiveWindow"]`                                 | Widgets in the center section.                     |
| `end`      | `array`    | `["Mpris", ["Systray", "KeyboardLayout"], "Settings", ["Clock", "Notifications"]]` | Widgets in the end section.                     |
| `floating.gap` | `number` | unset | px between a `floating` bar and the screen edges; unset, the theme's `[tokens.spacing] medium` (12 px). At most 50 grid units (200 px). |

Vertical layout is used when `position` is `left` or `right`. Horizontal layout is used for `top` or `bottom`.

## Size

The bar's sizes are theme tokens in `theme.toml`, not `[bar]` keys:
`[tokens.size] bar_thickness` (9 units, 36 px: the bar, or each island with
`bubbles`), `bar_padding` (its two ends), `bar_island_gap`,
`bar_island_margin`, `bar_segment_padding`, `bar_frame_thickness`,
`[tokens.icon] tray`, and `[tokens.radius] bar_floating` and `bar_frame`. The chips,
islands and icons derive from `bar_thickness` on the grid. A theme hot
reload resizes the bar and its exclusive zone, which never takes more than
half the screen.

```toml
# theme.toml
[tokens.size]
bar_thickness = 10   # 40 px
```

`bar.size`, `bar.padding`, `[bar.segments]` `gap`/`inset`/`padding`,
`bar.floating.radius`, `bar.frame.radius`, `bar.frame.thickness`,
`bar.opacity` (now `[tokens.surface] bar`) and
`bar.modules.tray.icon_size` are deprecated: for one release they still
apply with a warning and a `gpuishell --validate` note, and a token set in
`theme.toml` wins over them. See the
[theme reference](/gpui-shell/reference/theme/#moved-from-configtoml).

## Islands

With `style = "bubbles"`, the default, the bar has no surface. Each entry of
`start`, `center` and `end` is its own island: a pill `bar_thickness` thick,
`bar_island_margin` (12 px) from the screen edge and `bar_island_gap` (8 px)
from the next island. The layer and the exclusive zone are the thickness
plus both margins: 60 px by default.

A nested list puts several widgets in one island. A 1 px divider separates
them, except next to a chip such as the notification bell:

```toml
end = ["Mpris", ["Systray", "KeyboardLayout"], "Settings", ["Clock", "Notifications"]]
```

A plain name is an island of its own, so a layout without nested lists keeps
one island per widget. An island with nothing to show (no media player, no
tray icon, no focused window) is hidden.

`bar_segment_padding` sets the padding inside both ends of every island
(unset, each widget uses its own). The flush styles (`attached`, `floating`,
`frame`) ignore the island gap and margin.

The `;cfg` profiles set the bar's style keys along with every token: Blocky
is an attached bar with flush, square segments, the others are islands. See
[Profiles](/gpui-shell/reference/theme/#profiles) for the keys each one writes.
`style = "rounded"` loads as `bubbles` with a warning. Islands draw no chips,
so they ignore `widget_background` and `widget_border`.

## Example

```toml
[bar]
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
| `week_starts_on_sunday` | `bool` | `false`                | First day of the week in the calendar: Monday, or Sunday when `true`. |

A click on the clock opens a calendar with one month and today marked. The
arrows show the month before and the month after.

### Battery Module

The Settings island already shows the battery. The standalone Battery widget
draws the same block, for custom layouts, and hides when there is no battery.
Its tooltip gives the charge and the time that is left, or the state.

| Option            | Type    | Default | Description                    |
| ----------------- | ------- | ------- | ------------------------------ |
| `show_icon`       | `bool`  | `true`  | Display battery icon.          |
| `show_percentage` | `bool`  | `true`  | Display battery percentage.    |

### Workspaces Module

Workspace `n` shows glyph `(n - 1) % 10` of the curved set. The active
workspace is a pill in its own colour, `[tokens.state] bar_workspace_1` to
`bar_workspace_6` in `theme.toml`, which repeat from workspace 7. The
module has no options: `show_icons` and `show_numbers` are removed and
ignored with a warning.

### System Info Module

| Option      | Type   | Default | Description           |
| ----------- | ------ | ------- | --------------------- |
| `show_cpu`  | `bool` | `true`  | Display CPU usage.    |
| `show_memory`| `bool` | `true`  | Display memory usage. |
| `show_temp` | `bool` | `false` | Display CPU temperature. |

### System Tray Module

The tray has no options. Its icon size is `[tokens.icon] tray` in
`theme.toml` (4 units, 16 px); `icon_size` here and `[tokens.size]
tray_icon` are deprecated. The tooltip of an item is its name.

### Media Player Module (Mpris)

| Option      | Type    | Default | Description                 |
| ----------- | ------- | ------- | --------------------------- |
| `show_cover`| `bool`  | `true`  | Display the round cover glyph. |
| `max_width` | `float` | `220.0` | Maximum width in pixels of the title and artist. |

The media island is hidden while no player runs. A track with no title shows
the player's name. The cover disc is `[tokens.state] bar_cover`, its glyph
`bar_cover_glyph`.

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

The disc is `[tokens.state] bar_launcher`. A dock with `launcher = true` uses
the same icon.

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
use), then network, volume, Bluetooth, an eye while
[Keep awake](/gpui-shell/reference/control-center/#night-light-and-keep-awake)
is on, and the battery. A low battery is a
chip, never coloured while charging: warning at UPower's low level and error
at its critical level (20 % and 5 % when UPower gives no level). A leaf marks
Power Saver and a zap marks Performance; Balanced shows no mark. Click the
island to open the control center. The wheel on the island changes the volume
by 5 % for each notch; a touchpad does the same for each 30 units that the
compositor reports. The Settings module has no configuration options.

While a [recording](/gpui-shell/reference/launcher/#capture-module) runs, the
island starts with a red chip: a stop icon and the time, or the icon only on a
vertical bar. Click the chip to stop the recording.

Keep the pointer on the island for half a second for its tooltip: the name of
the network, then the battery and the volume. A tooltip opens outside the bar.
It takes no click and no focus, and it closes when the pointer leaves or when
a panel or the launcher opens.

## Configuration Example with Modules

```toml
[bar]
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
