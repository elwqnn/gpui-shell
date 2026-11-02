---
title: Launcher
description: Launcher configuration reference.
---

The `[launcher]` section controls the command launcher window: its size, its placement and its modules.

## Layout

The launcher has three zones that never move:

- **Scope** (top): the scope chip, the query, then the facets or the result count. A typed prefix (for example `;s`) turns into the chip and leaves the input. Backspace in an empty input removes the scope.
- **Inspect** (middle): the index on the left lists the items in sections, one line per item (a two-column grid for wallpapers, themes and clipboard images). The inspector on the right explains the selected item: a picture, the title, the facts, then related items or actions.
- **Act** (bottom): `esc` and the path of open pages on the left, the second action and `Actions tab`, then the primary action as a button.

A prefix that a longer prefix can still become waits for the next character: `;s` waits, because `;sys` can follow. Type a space or the query to scope to `;s`.

## Options

| Option          | Type    | Default | Description                              |
| --------------- | ------- | ------- | ---------------------------------------- |
| `width`         | `float` | `880.0` | Launcher window width in pixels. Held inside the monitor less the margins. |
| `height`        | `float` | `576.0` | Launcher window height in pixels. Held inside the monitor less the margins. |
| `margin_top`    | `float` | `100.0` | Top margin for layer-shell placement.    |
| `margin_right`  | `float` | `0.0`   | Right margin for layer-shell placement.  |
| `margin_bottom` | `float` | `0.0`   | Bottom margin for layer-shell placement. |
| `margin_left`   | `float` | `0.0`   | Left margin for layer-shell placement.   |
| `opacity`       | `float` | unset   | Surface opacity from 0.0 to 1.0. Unset, it follows `opacity` in `theme.toml`. |

A config written by an older version keeps `width = 600.0` and `height = 450.0`. Remove the two keys to get the new default size.

## Example

```toml
[launcher]
width = 880.0
height = 576.0
margin_top = 150.0
```

## Launcher Modules

The launcher is made of modules, each opened by a command prefix. Each module is configured in its `[launcher.modules.<module>]` section (`[launcher.views.<module>]` still works).

| Module | Prefix | Index | Inspector |
| --- | --- | --- | --- |
| Applications | `@` | Apps with their icon | Icon, command, desktop file, open windows. `Shift+Enter` opens the app page: actions and windows. |
| Shell | `$` | The typed command, then the commands run this session | The command, terminal and last run |
| Web Search | `!` | The providers with their shebang | The query and the URL; other providers under "Try with" |
| Workspaces | `;ws` | One section per monitor | A preview of the workspace and its windows |
| Wallpaper | `;wp` | A grid of thumbnails | The wallpaper, its size, "Theme from Wallpaper" |
| Themes | `~` | Facets All, Built-in, Tinted, Wallpaper; a grid of previews | The 16 colours; Appearance and the registries |
| Services | `;s` | Each service with a status dot and its start mode | Status, memory; `Enter` opens the service page |
| System Info | `;sys` | Each metric with a meter | The value as a ring and the last 60 s as a chart |
| Media | `;m` | Each player with a status dot | Cover, progress and controls |
| Calculator | `=` | The result, the steps, the results you copied | The result in large digits |
| Clipboard | `;c` | Facets All, Text, Images; Images shows a grid | The clip, its characters and lines |
| Config | `;cfg` | Sections, then keys, then options | A preview, the key facts, the values as rows |

### Wallpaper Module

Browse and apply wallpapers from a directory. Optionally generates a color scheme from the wallpaper using Matugen.

**Invoke with:** `;wp`

| Option                    | Type     | Default                | Description                                   |
| ------------------------- | -------- | ---------------------- | --------------------------------------------- |
| `prefix`                  | `string` | `";wp"`               | Command prefix to invoke the wallpaper module. |
| `directory`               | `string` | `"~/Pictures/Wallpapers"` | Directory containing wallpaper images.        |
| `matugen`                 | `bool`   | `true`                 | After a wallpaper is applied, generate dark and light themes from it in the background and offer them in the Themes module (facet Wallpaper). Nothing is applied until you pick one. "Theme from Wallpaper" generates and applies the theme that matches the current appearance. |
| `matugen_scheme`          | `string` | `"scheme-tonal-spot"`  | matugen `--type` to generate with.            |

The grid has two columns. The `columns` key is no longer used: a config that sets it still loads, and the shell logs a warning.

Thumbnails are decoded once and cached in `$XDG_CACHE_HOME/gpuishell/thumbs/`.

#### Example

```toml
[launcher.modules.wallpaper]
prefix = ";wp"
directory = "~/Pictures/Wallpapers"
```

### Services Module

View the health status of all system services (Audio, Network, Bluetooth, UPower, MPRIS, Notifications, Tray, Sysinfo, Privacy, Wallpaper, and Brightness). The section header shows how many run. `Enter` opens the service page: restart, stop or start, and the start mode.

**Invoke with:** `;s`

| Option    | Type     | Default | Description                            |
| --------- | -------- | ------- | -------------------------------------- |
| `prefix`  | `string` | `";s"`  | Command prefix to invoke the services module. |

#### Example

```toml
[launcher.modules.services]
prefix = ";s"
```

### Config Module

Edit `config.toml` from the launcher. The root lists the config sections; `Enter` opens a section as rows grouped by topic. The inspector of a setting shows its preview, its key, value, default and file, and its values as rows: the options of a choice, on and off, or the settings of a section. Click a row to set it. In the index, `Enter` toggles a boolean, picks from a list, or turns the search line into the value for numbers and text. The bar's **Layout** entry opens a custom editor to reorder widgets, move them between slots, add or remove them.

Edits apply immediately so you can preview them, and stay in memory until you save with `Ctrl+S` (or discard with `Ctrl+Shift+D`). Saving rewrites only the changed keys, so comments and formatting are preserved; a file that no longer parses is never written.

**Invoke with:** `;cfg`

| Option    | Type     | Default  | Description                                 |
| --------- | -------- | -------- | ------------------------------------------- |
| `prefix`  | `string` | `";cfg"` | Command prefix to invoke the config module. |

#### Example

```toml
[launcher.modules.config]
prefix = ";cfg"
```

## Keyboard Shortcuts

The launcher supports vim-style navigation via Ctrl key combinations alongside standard keys.

### Navigation

| Key              | Ctrl Alternative       | Action          |
| ---------------- | ---------------------- | --------------- |
| `Up`             | `Ctrl+K` / `Ctrl+P`   | Move up         |
| `Down`           | `Ctrl+J` / `Ctrl+N`   | Move down       |
| `Page Up`        | `Ctrl+U`              | Page up         |
| `Page Down`      | `Ctrl+D`              | Page down       |
| `Enter`          |                        | Run the primary action |
| `Shift+Enter`    |                        | Second action (e.g. run a shell command in the background) |
| `Tab`            |                        | Open or close the action menu in the inspector; type to filter it |
| `Left` / `Right` |                        | Change the facet while the query is empty (`~`, `;c`) |
| `Escape`         |                        | Up one level: close the menu, clear the query, close the page, remove the scope, then close |

### Editing

| Key                | Ctrl Alternative       | Action              |
| ------------------ | ---------------------- | ------------------- |
| `Left`             | `Ctrl+H`              | Move cursor left (in a grid such as `;wp`, move the selection) |
| `Right`            | `Ctrl+L` / `Ctrl+F`   | Move cursor right   |
| `Ctrl+Left`        | `Ctrl+B`              | Move word left      |
| `Ctrl+Right`       | `Ctrl+W`              | Move word right     |
| `Backspace`        |                        | Delete character; in an empty query, close the page, then remove the scope |
| `Ctrl+Backspace`   |                        | Delete word back    |
| `Ctrl+A`           |                        | Select all          |
| `Shift+Left`       |                        | Select left         |
| `Shift+Right`      |                        | Select right        |
| `Ctrl+Shift+Left`  |                        | Select word left    |
| `Ctrl+Shift+Right` |                        | Select word right   |
