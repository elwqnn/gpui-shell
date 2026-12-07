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

The three legacy keys are still read but never written: the shell saves
them under `[tokens]`, and when a file has both, the `[tokens]` value wins.

Switching scheme (from the launcher, matugen or a wallpaper palette) keeps
`[tokens]`, `animations` and your `[colors]` overrides.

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

- `theme.toml`: the whole `[tokens]` set, every table, at once. Hand-edited
  token values are replaced; the scheme, palette and other theme keys stay.
- `config.toml`, as unsaved edits like any other `;cfg` change: `bar.style`,
  `bar.show_border`, `bar.widget_stretch`, and for Blocky
  `bar.widget_background` and `bar.widget_border`. It removes the deprecated
  `bar.padding`, `bar.size`, `bar.segments.*` and the `opacity` keys of
  `[bar]`, `[dock]`, `[launcher]`, `[notification]`, `[osd]`, `[panels]` and
  `[frame]`, which would fold over the tokens.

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

Gaps, padding and margins, in units, each 0-32: `xxsmall` 0.5, `xsmall` 1,
`medium` 2, `large` 3, `xlarge` 4, `xxlarge` 5, `xxxlarge` 6.

### `[tokens.radius]`

Corner radii in units, each 0-32: `xsmall` 0.5, `small` 1, `large` 2,
`xlarge` 3, `xxlarge` 4, `surface` 5 for the bar islands, panels and the
launcher, `bar_floating` 3 for a floating bar and `bar_frame` 4 for the
inner corners of the screen frame. Like every radius they follow `scale`.

| Key | Default | Range | Unit |
|-----|---------|-------|------|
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

The number behind each weight name, each 100-900: `normal` 400, `medium`
500, `semibold` 600, `bold` 700.

### `[tokens.icon]`

Icon presets in units, each 0-64: `xsmall` 3, `medium` 4, `large` 5,
`xlarge` 6, `xxlarge` 12 (12, 16, 20, 24 and 48 px). Icons are grid
dimensions: they do not follow `[tokens.text] base_size`.

### `[tokens.size]`

Named component dimensions in units, each 0-500 unless the table gives a
range. The shell surfaces read these, and a theme hot reload resizes their
windows; a bar, dock or frame never reserves more than half the screen:

| Key | Default | Range | Used by |
|-----|---------|-------|---------|
| `bar_thickness` | `9` (36 px) | 1-50 | the bar across, or each island of a `bubbles` bar; the bar's icons and chips derive from it |
| `bar_padding` | unset | 0-50 | padding at the bar's two ends; unset, the bar's rhythm decides |
| `bar_island_margin` | `3` | 0-50 | between a `bubbles` island and the screen edge |
| `bar_island_gap` | `2` | 0-50 | between two `bubbles` islands |
| `bar_segment_padding` | unset | 0-50 | inside a segment's two ends; unset, each widget's own |
| `bar_frame_thickness` | `1.5` | 0-50 | the screen frame (`[frame]` or `bar.style = "frame"`) on the edges nothing sits on |
| `bar_title_width` | `140` | | the active window title, at most |
| `tray_icon` | `4` | 1-50 | a tray icon in the bar |
| `dock_icon` | `10` | 1-100 | a dock icon at rest |
| `launcher_width`, `launcher_height` | `275`, `180` | 1-500 | the launcher window |
| `notification_center_width`, `notification_center_height` | `105`, `135` | 1-500 | the notification center panel |
| `toast_width` | `90` | 1-500 | a toast and a notification popup |
| `notification_popup_height` | `80` | 1-500 | the window a popup stack may grow to |
| `osd_length`, `osd_breadth` | `70`, `14` | 1-500 | the OSD window, along and across its slider |
| `media_width`, `media_max_height` | `95`, `150` | the media panel |
| `control_center_width`, `control_center_max_height` | `85`, `225` | the control center panel |
| `tray_width`, `tray_max_height` | `65`, `130` | the tray menu panel |
| `dock_menu_width` | `55` | the dock context menu |

`bar_island_margin`, `bar_island_gap` apply to the `bubbles` style; the
flush styles keep their islands against each other and the edge.

The parts inside them: `launcher_query_height` 14, `launcher_act_height`
11, `launcher_index_width` 80, `launcher_cell_width` 37,
`launcher_cell_height` 26, `launcher_cell_gap` 2, `launcher_thumb_height`
21, `launcher_hero_width` 128, `launcher_hero_height` 36, `inspector_room`
146, `inspector_gap` 4, `inspector_fact_width` 62, `inspector_fact_label`
23, `artwork` 14, `tray_submenu_indent` 3,
`notification_popup_rest_height` 26, `notification_peek_height` 2,
`notification_peek_inset` 3, `osd_value_width` 9, `dock_line` 1,
`dock_indicator_pill` 2, `dock_indicator_bar` 5, `dock_lift` 2,
`dock_hidden_strip` 2, `dock_menu_header_height` 10,
`dock_menu_header_inset` 3, `dock_handle_length` 12, `menu_row_inset` 3,
`tooltip_anchor_gap` 2, `tooltip_window_edge` 1, `popover_offset` 1,
`panel_enter` 1, `scrollbar_thickness` 2, `control_xsmall` 5,
`control_small` 6, `control_medium` 7, `control_large` 8, `control_xlarge`
9, `dot` 2, `accent_bar` 4, `accent_line` 0.5, `fade_width` 12,
`caret_height` 4, `query_caret_height` 6, `menu_min_width` 45,
`modal_width` 105, `sheet_width` 90, `sheet_height` 75, `track_thickness`
1, `meter_length` 10, `slider_thumb` 3, `slider_height` 4, `switch_width`
9, `switch_height` 5, `switch_small_width` 7, `switch_small_height` 4,
`skeleton_width` 30, `skeleton_height` 4, `skeleton_line_height` 3,
`text_field_width` 55, `toast_min_width` 70.

### `[tokens.state]`

Which base16 slot each semantic colour takes (`"base00"` to `"base0f"`),
the overlay alphas, and the contrast floor. `[colors]` still overrides the
result.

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

Content alphas, each 0-1: `hidden` 0, `shadow` 0.08, `faint` 0.15,
`subtle` 0.3, `muted` 0.5, `soft` 0.7, `scrim` 0.45 (the backdrop behind a
modal or sheet), `hover` 0.9 (a filled control on hover). Light schemes
use `shadow_light` 0.04, `subtle_light` 0.45 and `muted_light` 0.65 in
place of their dark counterparts.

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
| `bar.modules.tray.icon_size` | `tokens.size.tray_icon` | 15 px | 4 (16 px) |
| `dock.icon_size` | `tokens.size.dock_icon` | 40 px | 10 (40 px) |
| `launcher.width`, `launcher.height` | `tokens.size.launcher_width`, `launcher_height` | 1100, 720 px | 275, 180 |
| `notification.center_width`, `center_height` | `tokens.size.notification_center_width`, `notification_center_height` | 420, 540 px | 105, 135 |
| `notification.popup_width` | `tokens.size.toast_width` | 360 px | 90 |
| `notification.popup_height` | `tokens.size.notification_popup_height` | 320 px | 80 |
| `bar.opacity`, `dock.opacity`, `launcher.opacity`, `notification.opacity`, `osd.opacity` | `tokens.surface.bar`, `dock`, `launcher`, `notification`, `osd` | unset | unset |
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
