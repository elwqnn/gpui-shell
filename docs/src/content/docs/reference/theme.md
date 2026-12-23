---
title: Theme
description: Theme configuration reference.
---

The theme is loaded from:

- `$XDG_CONFIG_HOME/gpuishell/theme.toml`
- or `~/.config/gpuishell/theme.toml` (fallback)

`theme.toml` is written when you apply a theme from the launcher (`;theme`
module) or change one of its appearance knobs there. If it is missing the
Earthy scheme is used; if it does not parse, the last good theme stays and a
notification names the file. Hot reload picks up edits when
`watch_theme = true` in `config.toml`.

## Top-level keys

| Key | Default | Description |
|-----|---------|-------------|
| `name` | `"Earthy"` | Display name of the scheme. A file that still names the removed `"Default Dark"` with its stock palette loads Earthy; an edited palette is kept. Both log a warning. |
| `font_size` | `13.0` | Legacy form of `[tokens.text] base_size`. |
| `radius_scale` | `1.0` | Legacy form of `[tokens.radius] scale`. |
| `opacity` | `1.0` | Legacy form of `[tokens.surface] opacity`. |
| `animations` | `true` | Hover, state and value transitions. `false` snaps each one to its end state, and spinners and skeletons hold still. |
| `high_contrast` | `false` | `false` keeps the status colours (`info`, `success`, `warning`, `error`, `hint`) as the palette gives them. `true` changes their lightness, never their hue, until they reach `min_text_contrast` on the background and the surface, and `min_icon_contrast` on every hover and selected fill. Fills set under `[colors]` are not taken into account. |

The three legacy keys are still read but never written: the shell saves
them under `[tokens]`, and when a file has both, the `[tokens]` value wins.

Switching scheme (from the launcher, matugen or a wallpaper palette) keeps
`[tokens]`, `animations`, `high_contrast` and your `[colors]` overrides.

## Built-in schemes

Earthy (the default), Warm, Gruvbox Dark, Rosé Pine, Catppuccin Mocha,
Everforest Dark and Nord.

## `[base16]`

The sixteen palette slots every semantic colour is derived from, `base00`
to `base0f`, as `#RRGGBB` or `#RRGGBBAA`. Light or dark is decided from
`base00`'s lightness.

```toml
[base16]
base00 = "#282828ff"   # background
base01 = "#383838ff"   # surfaces
base02 = "#484848ff"   # selection, borders
base03 = "#4c4c4cff"   # muted text
base04 = "#b8b8b8ff"
base05 = "#eeeeeeff"   # text
base06 = "#e8e8e8ff"
base07 = "#feffffff"
base08 = "#f43753ff"   # error
base09 = "#dc9656ff"   # warning
base0a = "#ffc24bff"   # accent
base0b = "#c9d05cff"   # success
base0c = "#73cef4ff"   # info
base0d = "#b3deefff"
base0e = "#d3b987ff"
base0f = "#a16946ff"
```

## `[colors]`

Optional overrides of individual semantic tokens, layered on top of the
palette derivation. Only the keys you set are written back; a theme with no
overrides has no `[colors]` table.

Surfaces: `background`, `surface_background`,
`elevated_surface_background`. Borders: `border`, `border_variant`,
`border_focused`, `border_selected`, `border_disabled`,
`border_transparent`. Text: `text`, `text_muted`, `text_placeholder`,
`text_disabled`, `text_accent`. Icons: `icon`, `icon_muted`,
`icon_disabled`, `icon_accent`. Interactive fills: `element_background`,
`element_hover`, `element_active`, `element_selected`, `element_disabled`
and the `ghost_element_*` set. Highlight: `accent`.

Status colours live under `[colors.status]`: `info`, `success`, `warning`,
`error`, `hint`, `hidden`, `ignored`, each with `_background` and `_border`
variants.

```toml
[colors]
accent = "#ff7f50"

[colors.status]
warning = "#ffc24b"
```

## `[tokens]`

The design tokens: grid, spacing, radii, type, icons, component sizes,
state colours, opacity, shadows and motion. Every key is optional; a
missing key keeps its default, and a theme that sets none has no `[tokens]`
table. A key the shell does not know fails the parse, like any other typo
in `theme.toml`. A number outside its range is clamped to it, logged, and
listed by `gpuishell --validate` (`clamped: tokens.grid.unit = 40 is out of
range, using 16`). A value that is not a number gives the default, or leaves
an optional token (an unset surface opacity) unset.

Units: *units* are grid units (`[tokens.grid] unit` px each), *ratio* is a
multiple of the base font size, *px* is logical pixels, *alpha* is `0` to
`1`.

To tune them by eye, run `cargo run -p story --bin workbench`: it shows
every component and shell surface on live tokens, edits each one, and its
Export button writes the full `[tokens]` set to
`$XDG_CONFIG_HOME/gpuishell/workbench-tokens.toml` (and the clipboard). The
export holds only the `[tokens]` tables, not the scheme or palette, so paste
them into `theme.toml` rather than replacing the file. It never writes
`theme.toml` itself. Its profile chips load a profile's full set live, and
Reset all goes back to the defaults.

### Profiles

A profile is a named set of every token plus the bar's style keys. Pick one
under **Profile** in `;cfg` (the `;theme` module links to it). A profile writes these
keys:

- `theme.toml`: at once, the tokens where the profile differs from the
  defaults, plus the token of each old `config.toml` key it removes (below),
  at the profile's value, so a Discard that brings the key back changes
  nothing (but over a `[tokens.surface]` entry the profile leaves unset). Every other `[tokens]` key is removed, so a hand-edited
  token goes back to its default; the scheme, palette, other theme keys and
  the comments on keys it does not change stay.
- `config.toml`, as unsaved edits like any other `;cfg` change: `bar.style`,
  `bar.show_border`, `bar.widget_stretch`, and for Blocky
  `bar.widget_background` and `bar.widget_border`. It removes every old key
  listed under [Moved from `config.toml`](#moved-from-configtoml), which
  would fold over the tokens.

The tokens are written at once, while the bar keys wait for Save: Discard
drops the bar keys but keeps the tokens. If `theme.toml` does not parse, the
profile is not applied and a notification says so; the file is never written
over.

Widgets, their order, the position and the modules are never touched.
`;cfg` marks the profile whose tokens and bar keys the shell has now, and
shows Custom once any of them differs.

| Profile | Tokens (changed from the defaults) | Bar |
|---------|------------------------------------|-----|
| Floating | none: the defaults | `bubbles`, border, no stretch |
| Blocky | `radius.scale` 0, `size.bar_padding` 0 | `attached`, no border, no chip background or border, stretched |
| Compact | spacing 0.5, 0.5, 1, 2, 3, 4, 5; `text.base_size` 12; `bar_thickness` 8, island margin 2, gap 1; launcher query 12, act 10; controls 4-8; `dock_icon` 9 | as Floating |
| Comfortable | spacing 1, 2, 3, 4, 5, 6, 8; `text.base_size` 14; `bar_thickness` 10, island margin 4, gap 3; launcher query 16, act 12; controls 6-10; `dock_icon` 12 | as Floating |
| Sharp | radius xsmall 0.5, small 0.5, large 1, xlarge 1, xxlarge 2, nested floor 1, surface 2, bar floating 1, bar frame 2; motion 90, 140, 200 ms, stagger 10; springs settle in 150, 220, 220 ms with no bounce | as Floating |
| Calm | motion 160, 220, 300 ms; springs settle in 240, 300, 300 ms with no bounce; every transition switch off but `hover` and `fade` | as Floating |

`animations = false` still snaps every transition, whatever the profile.

### `[tokens.grid]`

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `unit` | `4` | 1-16 | px |

### `[tokens.spacing]`

Gaps, padding and margins.

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `xxsmall`, `xsmall`, `medium`, `large`, `xlarge`, `xxlarge`, `xxxlarge` | `0.5`, `1`, `2`, `3`, `4`, `5`, `6` | 0-32 | units |

### `[tokens.radius]`

Corner radii. Every radius follows `scale`.

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `xsmall`, `small`, `large`, `xlarge`, `xxlarge` | `0.5`, `1`, `2`, `3`, `4` | 0-32 | units |
| `surface` | `5` | 0-32 | units, the bar islands, panels and the launcher |
| `bar_floating` | `3` | 0-32 | units, a floating bar |
| `bar_frame` | `4` | 0-32 | units, the inner corners of the screen frame |
| `scale` | `1` | 0-4 | multiplier on every radius; `0` is square everywhere, pills and dots included |
| `nested_floor` | `2` | 0-32 | units a card inside a rounded surface never goes below |

### `[tokens.border]`

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `width` | `1` | 0-8 | px |

### `[tokens.text]`

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `base_size` | `13` | 6-32 | px, the window rem |
| `xsmall` | `0.77` | 0.25-4 | ratio |
| `small` | `0.85` | 0.25-4 | ratio |
| `medium` | `1.08` | 0.25-4 | ratio |
| `large` | `1.23` | 0.25-4 | ratio |
| `xlarge` | `1.38` | 0.25-4 | ratio |
| `auto_line_height` | `1.302` | 0.8-3 | line height over size, for roles with an auto line height |

### `[tokens.roles.<role>]`

One table per text role, each with `size` (ratio, 0.25-6), `line_height`
(ratio, 0-8, `0` is auto) and `weight` (`"normal"`, `"medium"`,
`"semibold"` or `"bold"`). The roles are `query`, `prefix`, `heading`,
`title`, `body`, `action`, `label`, `tag`, `subtitle`, `lead`, `preview`,
`data_sm`, `data_md`, `data_lg`, `output`, `log`, `display`, `module`,
`module_strong`, `value_xs`, `value_sm`, `value_md`, `clock`,
`clock_stacked`, `mini_sm` and `mini_md`; their defaults reproduce the
stock type scale at a 13 px base (`body` is 13/18 px medium, `heading`
18/24 px semibold).

### `[tokens.weight]`

The number behind each weight name.

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `normal`, `medium`, `semibold`, `bold` | `400`, `500`, `600`, `700` | 100-900 | font weight |

### `[tokens.icon]`

Icon presets. Icons are grid dimensions: they do not follow
`[tokens.text] base_size`.

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `xsmall`, `medium`, `large`, `xlarge`, `xxlarge` | `3`, `4`, `5`, `6`, `12` | 0-64 | units (12, 16, 20, 24 and 48 px) |
| `tray` | `4` | 1-50 | units, a tray icon in the bar |

`[tokens.size] tray_icon` moved here as `tray`: an old file still loads it,
with a warning, and the next theme save writes `tray`.

### `[tokens.size]`

Named component dimensions in units. The shell surfaces read these, and a theme hot reload resizes their
windows; a bar, dock or frame never reserves more than half the screen:

| Key | Default | Range | Used by |
|-----|---------|-------|---------|
| `bar_thickness` | `9` (36 px) | 1-50 | the bar across, or each island of a `bubbles` bar; the bar's icons and chips derive from it |
| `bar_padding` | unset | 0-50 | padding at the bar's two ends; unset, the bar's rhythm decides |
| `bar_island_margin` | `3` | 0-50 | between a `bubbles` island and the screen edge |
| `bar_island_gap` | `2` | 0-50 | between two `bubbles` islands |
| `bar_segment_padding` | unset | 0-50 | inside a segment's two ends; unset, each widget's own |
| `bar_frame_thickness` | `1.5` | 0-50 | the screen frame (`[frame]` or `bar.style = "frame"`) on the edges nothing sits on |
| `bar_title_width` | `140` | 0-500 | the active window title, at most |
| `dock_icon` | `10` | 1-100 | a dock icon at rest |
| `launcher_width`, `launcher_height` | `275`, `180` | 1-500 | the launcher window |
| `notification_center_width`, `notification_center_height` | `105`, `135` | 1-500 | the notification center panel |
| `toast_width` | `90` | 1-500 | a notification popup, the shell's one toast |
| `notification_popup_height` | `80` | 1-500 | the window a popup stack may grow to |
| `osd_length`, `osd_breadth` | `70`, `14` | 1-500 | the OSD window, along and across its slider |
| `media_width`, `media_max_height` | `95`, `150` | 0-500 | the media panel |
| `control_center_width`, `control_center_max_height` | `85`, `225` | 0-500 | the control center panel |
| `tray_width`, `tray_max_height` | `65`, `130` | 0-500 | the tray menu panel |
| `dock_menu_width` | `55` | 0-500 | the dock context menu |

`bar_island_margin`, `bar_island_gap` apply to the `bubbles` style; the
flush styles keep their islands against each other and the edge.

`inspector_room` (now computed) and `toast_min_width` (one toast, one width)
are retired: an old file still loads, with a warning, and the next theme save
drops them.

The parts inside them:

| Key | Default | Range | Used by |
|-----|---------|-------|---------|
| `launcher_query_height`, `launcher_act_height`, `launcher_index_width` | `14`, `11`, `80` | 0-500 | the launcher's query row, action bar and index |
| `launcher_widgets_height` | `34` | 0-500 | the launcher's row of widget cards, its padding included |
| `launcher_cell_width`, `launcher_cell_height`, `launcher_cell_gap`, `launcher_thumb_height` | `37`, `26`, `2`, `21` | 0-500 | the launcher's grid; its cells are narrower than `launcher_cell_width` when two do not fit the index |
| `launcher_hero_width`, `launcher_hero_height` | `128`, `36` | 0-500 | the launcher's hero card |
| `inspector_gap`, `inspector_fact_width`, `inspector_fact_label` | `4`, `62`, `23` | 0-500 | the launcher's inspector |
| `artwork` | `14` | 0-500 | media artwork |
| `tray_submenu_indent` | `3` | 0-500 | a tray submenu |
| `notification_popup_rest_height`, `notification_peek_height`, `notification_peek_inset` | `26`, `2`, `3` | 0-500 | notification popups |
| `osd_value_width` | `9` | 0-500 | the OSD value |
| `dock_line`, `dock_indicator_pill`, `dock_indicator_bar`, `dock_lift`, `dock_hidden_strip` | `1`, `2`, `5`, `2`, `2` | 0-500 | the dock |
| `dock_menu_header_height`, `dock_menu_header_inset`, `dock_handle_length` | `10`, `3`, `12` | 0-500 | the dock menu |
| `menu_row_inset`, `menu_min_width` | `3`, `45` | 0-500 | menus |
| `tooltip_anchor_gap`, `tooltip_window_edge`, `popover_offset` | `2`, `1`, `1` | 0-500 | tooltips and popovers |
| `panel_enter` | `1` | 0-500 | the one enter lift: how far a panel, menu, chip, popup, OSD or launcher row rises as it enters, and the bell count pops |
| `scrollbar_thickness`, `fade_width` | `2`, `12` | 0-500 | scroll areas |
| `control_xsmall`, `control_small`, `control_medium`, `control_large`, `control_xlarge` | `5`, `6`, `7`, `8`, `9` | 0-500 | control heights |
| `dot`, `accent_bar`, `accent_line` | `2`, `4`, `0.5` | 0-500 | indicators |
| `caret_height`, `query_caret_height`, `text_field_width` | `4`, `6`, `55` | 0-500 | text fields |
| `modal_width`, `sheet_width`, `sheet_height` | `105`, `90`, `75` | 0-500 | modals and sheets |
| `track_thickness`, `meter_length`, `slider_thumb`, `slider_height` | `1`, `10`, `3`, `4` | 0-500 | sliders and meters |
| `switch_width`, `switch_height`, `switch_small_width`, `switch_small_height` | `9`, `5`, `7`, `4` | 0-500 | switches |
| `skeleton_width`, `skeleton_height`, `skeleton_line_height` | `30`, `4`, `3` | 0-500 | loading skeletons |

### `[tokens.state]`

Which base16 slot each semantic colour and each bar identity ink takes
(`"base00"` to `"base0f"`), the overlay alphas, and the contrast floor.
`[colors]` still overrides the semantic colours.

| Key | Default |
|-----|---------|
| `background` | `base00` |
| `surface`, `element_background`, `element_hover`, `element_disabled`, `border_variant`, `border_disabled` | `base01` |
| `elevated`, `border` | `base02` |
| `text_placeholder`, `text_disabled`, `icon_disabled`, `element_active`, `hidden`, `ignored` | `base03` |
| `text_muted`, `icon_muted` | `base04` |
| `text`, `icon` | `base05` |
| `accent` | `base0a` |
| `info`, `success`, `warning`, `error`, `hint` | `base0c`, `base0b`, `base09`, `base08`, `base0d` |
| `bar_launcher` | `base09` |
| `bar_cover`, `bar_cover_glyph` | `base0e`, `base0c` |
| `bar_workspace_1`, `bar_workspace_2`, `bar_workspace_3`, `bar_workspace_4`, `bar_workspace_5`, `bar_workspace_6` | `base09`, `base0c`, `base0a`, `base0b`, `base05`, `base04` |

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `element_hover_alpha` | `0.06` | 0-1 | text alpha over `element_hover` on a hovered filled control |
| `element_selected_alpha` | `0.15` | 0-1 | accent alpha of a selected filled control |
| `ghost_hover_alpha` | `0.06` | 0-1 | text alpha of a hovered ghost control |
| `ghost_active_alpha` | `0.10` | 0-1 | text alpha of a pressed ghost control |
| `ghost_selected_alpha` | `0.15` | 0-1 | accent alpha of a selected ghost control |
| `status_background_alpha` | `0.12` | 0-1 | alpha of a status fill |
| `status_border_alpha` | `0.30` | 0-1 | alpha of a status border |
| `lift_muted` | `true` | | mix muted text and icons toward the full colour until they reach the minimums below on every rest, hover and selected fill |
| `min_text_contrast` | `4.5` | 1-21 | WCAG ratio |
| `min_icon_contrast` | `3` | 1-21 | WCAG ratio |

### `[tokens.opacity]`

Content alphas.

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `hidden`, `shadow`, `faint`, `subtle`, `muted`, `soft` | `0`, `0.08`, `0.15`, `0.3`, `0.5`, `0.7` | 0-1 | alpha |
| `scrim` | `0.45` | 0-1 | alpha of the backdrop behind a modal or sheet |
| `hover` | `0.9` | 0-1 | alpha of a filled control on hover |
| `shadow_light`, `subtle_light`, `muted_light` | `0.04`, `0.45`, `0.65` | 0-1 | alpha, in place of their dark counterparts in light schemes |

### `[tokens.surface]`

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `opacity` | `1` | 0-1 | alpha of every shell surface; text, icons and cards inside stay opaque |
| `bar`, `launcher`, `panel`, `osd`, `notification`, `dock` | unset | 0-1 | alpha of that surface (`panel` is every popup panel); unset follows `opacity` |
| `frame` | unset | 0-1 | alpha of the screen frame's band; unset, it matches the bar |

The OSD fill never drops below 0.95, so its label and gauge stay legible over any window.

### `[tokens.shadow]`

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `popover_y` | `2` | 0-64 | px, tooltip and popover offset |
| `popover_blur` | `8` | 0-64 | px |
| `edge_y` | `1` | 0-64 | px, the hard edge under keys and split buttons |
| `edge_alpha` | `0.16` | 0-1 | alpha |
| `glow_blur` | `4` | 0-64 | px, the accent glow around a focused dock preview |
| `glow_spread` | `1.5` | 0-64 | px |

### `[tokens.motion]`

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `fast_ms` | `120` | 1-2000 | ms, hover in and fades |
| `normal_ms` | `180` | 1-2000 | ms, hover out and state changes |
| `slow_ms` | `260` | 1-2000 | ms, enters |
| `stagger_ms` | `15` | 0-2000 | ms between two parts of a cascade |
| `stagger_steps` | `6` | 0-32 | parts after this many land together |
| `max_duration_ms` | `300` | 0-5000 | ms, the longest any transition may run |
| `spin_ms` | `1000` | 1-5000 | ms, one spinner turn; loops, outside `max_duration_ms` |
| `pulse_ms` | `1500` | 1-5000 | ms, one skeleton pulse; loops, outside `max_duration_ms` |
| `hold_ms` | `2000` | 0-5000 | ms a transient confirmation ("Copied") stays |
| `max_bounce` | `0.15` | 0-0.9 | the largest overshoot any spring may have |

The springs are `[tokens.motion.snappy]` (colours and positions in;
`settle_ms` 190, `bounce` 0), `[tokens.motion.smooth]` (hover out and state
changes; 280, 0) and `[tokens.motion.bouncy]` (lifts and pops; 300, 0.12).
`settle_ms` (1-2000) is the time until the spring stays within 0.5% of its
target; `bounce` (0-0.9) is its overshoot as a share of the travel.

`[tokens.motion.transitions]` has one switch per transition kind, each
`true` by default: `hover`, `toggle`, `value`, `enter`, `cascade`, `fade`
and `bounce`. `animations = false` snaps every one whatever these say.

## Moved from `config.toml`

These keys used to live in `config.toml`. For one release the old key is
still read: it is applied as if set under `[tokens]` (px divided by the
grid unit, `bar.size` rounded to whole units), the shell logs one warning
per key per session naming its replacement, and `gpuishell --validate`
lists every one as a note under `config.toml` with the value that applies:
`bar.size = 5000` gives `tokens.size.bar_thickness = 50` and says it was out
of range, and a value that is not a number gives the token default, or is
ignored for an optional token.
When `theme.toml` sets the token too, the token wins and the old key is
ignored, with a warning and a note. The shell never writes the old keys
back. `;cfg` edits these as tokens: its rows write `theme.toml`.

| Old `config.toml` key | `theme.toml` key | Old default | Token default |
|-----------------------|------------------|-------------|---------------|
| `bar.size` | `tokens.size.bar_thickness` | 36 px | 9 (36 px) |
| `bar.padding` | `tokens.size.bar_padding` | unset | unset |
| `bar.segments.gap` | `tokens.size.bar_island_gap` | 8 px | 2 (8 px) |
| `bar.segments.inset` | `tokens.size.bar_island_margin` | 12 px | 3 (12 px) |
| `bar.segments.padding` | `tokens.size.bar_segment_padding` | unset | unset |
| `bar.floating.radius` | `tokens.radius.bar_floating` | 12 px | 3 (12 px) |
| `frame.radius`, `bar.frame.radius` | `tokens.radius.bar_frame` | 16 px | 4 (16 px) |
| `frame.thickness`, `bar.frame.thickness` | `tokens.size.bar_frame_thickness` | 6 px | 1.5 (6 px) |
| `frame.opacity` | `tokens.surface.frame` | unset | unset |
| `bar.modules.tray.icon_size` | `tokens.icon.tray` | 15 px | 4 (16 px) |
| `dock.icon_size` | `tokens.size.dock_icon` | 40 px | 10 (40 px) |
| `launcher.width`, `launcher.height` | `tokens.size.launcher_width`, `launcher_height` | 1100, 720 px | 275, 180 |
| `notification.center_width`, `center_height` | `tokens.size.notification_center_width`, `notification_center_height` | 420, 540 px | 105, 135 |
| `notification.popup_width` | `tokens.size.toast_width` | 360 px | 90 |
| `notification.popup_height` | `tokens.size.notification_popup_height` | 320 px | 80 |
| `bar.opacity` (or its older `bar.background`), `dock.opacity`, `launcher.opacity`, `notification.opacity`, `osd.opacity` | `tokens.surface.bar`, `dock`, `launcher`, `notification`, `osd` | unset | unset |
| `panels.opacity` | `tokens.surface.panel` | unset | unset |

## Example

```toml
name = "tender"

[base16]
# ... sixteen slots as above

[tokens.radius]
scale = 0.0     # a blocky, square shell

[tokens.surface]
opacity = 0.85  # slightly translucent surfaces
```

## Fonts

The shell ships DM Sans for labels and DM Mono for values; they are not read
from the system. A glyph neither font has falls back to a system font.

## Text sizes

Every text size is a ratio of `[tokens.text] base_size`:

| Size | Ratio | At 13px |
|------|-------|---------|
| XSmall | 0.77 | 10 |
| Small | 0.85 | 11 |
| Default | 1.0 | 13 |
| Medium | 1.08 | 14 |
| Large | 1.23 | 16 |
| XLarge | 1.38 | 18 |

Bar icon sizes follow `[tokens.size] bar_thickness`, not the font: see the
bar reference.
