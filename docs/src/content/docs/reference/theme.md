---
title: Theme
description: Theme configuration reference.
---

The theme is loaded from:

- `$XDG_CONFIG_HOME/gpuishell/theme.toml`
- or `~/.config/gpuishell/theme.toml` (fallback)

`theme.toml` is written when you apply a theme from the launcher (`~`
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
range, using 16`).

Units: *units* are grid units (`[tokens.grid] unit` px each), *ratio* is a
multiple of the base font size, *px* is logical pixels, *alpha* is `0` to
`1`.

### `[tokens.grid]`

| Key | Default | Range | Unit |
|-----|---------|-------|------|
| `unit` | `4` | 1-16 | px |

### `[tokens.spacing]`

Gaps, padding and margins, in units, each 0-32: `xxsmall` 0.5, `xsmall` 1,
`medium` 2, `large` 3, `xlarge` 4, `xxlarge` 5, `xxxlarge` 6.

### `[tokens.radius]`

Corner radii in units, each 0-32: `xsmall` 0.5, `small` 1, `large` 2,
`xlarge` 3, `xxlarge` 4.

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

Icon presets in units, each 0-64, at the default 13 px base (icons scale
with `[tokens.text] base_size`): `xsmall` 3, `medium` 4, `large` 5,
`xlarge` 6, `xxlarge` 12 (12, 16, 20, 24 and 48 px).

### `[tokens.size]`

Named component dimensions in units, each 0-500: the bar, the launcher,
the panels, the dock, notifications, menus, tooltips, scrollbars and the
controls read them: `bar_thickness` 8, `bar_island` 9, `bar_island_margin`
3, `bar_island_gap` 2, `launcher_width` 275, `launcher_height` 180,
`launcher_index_width` 80, `launcher_row_height` 9, `launcher_cell_width`
37, `launcher_cell_height` 26, `launcher_cell_gap` 2,
`launcher_thumb_height` 21, `launcher_hero_width` 128,
`launcher_hero_height` 36, `inspector_room` 110, `inspector_gap` 4,
`media_width` 95, `media_max_height` 150, `media_cover` 14,
`control_center_width` 85, `control_center_max_height` 225, `tray_width`
65, `tray_max_height` 130, `tray_submenu_indent` 3,
`notification_center_width` 105, `notification_center_height` 135,
`notification_popup_width` 90, `notification_popup_rest_height` 26,
`notification_image` 14, `notification_peek_height` 2,
`notification_peek_inset` 3, `osd_value_width` 9,
`dock_indicator_thickness` 1, `dock_indicator_pill` 2,
`dock_indicator_bar` 5, `dock_indicator_gap` 0.5, `dock_lift` 2,
`dock_hidden_strip` 2, `dock_menu_width` 55, `dock_menu_header_height` 10,
`dock_menu_header_inset` 3, `dock_menu_row_height` 8, `dock_handle_length`
12, `dock_handle_thickness` 1, `menu_row_inset` 3, `tooltip_anchor_gap` 2,
`tooltip_window_edge` 1, `popover_offset` 1, `panel_enter` 1,
`scrollbar_thickness` 2, `control_xsmall` 5, `control_small` 6,
`control_medium` 7, `control_large` 8, `control_xlarge` 9, `dot` 2,
`indicator_bar` 1, `accent_bar` 4, `accent_line` 0.5, `fade_width` 12,
`caret_width` 0.5, `caret_height` 4, `query_caret_height` 6,
`menu_min_width` 45, `modal_width` 105, `sheet_width` 90, `sheet_height`
75, `track_thickness` 1, `meter_length` 10, `slider_thumb` 3,
`slider_height` 4, `switch_width` 9, `switch_height` 5,
`switch_small_width` 7, `switch_small_height` 4, `skeleton_width` 30,
`skeleton_height` 4, `skeleton_line_height` 3, `text_field_width` 55,
`toast_min_width` 70, `toast_max_width` 90, `surface_radius` 5.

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
| `bar`, `launcher`, `panel`, `osd`, `notification`, `dock` | unset | 0-1 | alpha of that surface, used by each surface as it is wired to it; unset follows `opacity` |

The `opacity` key of each surface's section in `config.toml` (`[bar]`,
`[launcher]`, `[panels]`, `[osd]`, `[notification]`, `[dock]`) still
overrides `opacity`.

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
| `fast_ms` | `120` | 0-2000 | ms, hover in and fades |
| `normal_ms` | `180` | 0-2000 | ms, hover out and state changes |
| `slow_ms` | `260` | 0-2000 | ms, enters |
| `stagger_ms` | `15` | 0-2000 | ms between two parts of a cascade |
| `stagger_steps` | `6` | 0-32 | parts after this many land together |
| `max_duration_ms` | `300` | 0-5000 | ms, the longest any transition may run |
| `spin_ms` | `1000` | 0-5000 | ms, one spinner turn; loops, outside `max_duration_ms` |
| `pulse_ms` | `1500` | 0-5000 | ms, one skeleton pulse; loops, outside `max_duration_ms` |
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

Bar icon sizes follow `bar.size`, not the font: see the bar reference.
