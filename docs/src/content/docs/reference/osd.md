---
title: OSD
description: On-Screen Display configuration reference.
---

The `[osd]` section controls the volume and brightness on-screen display.

The OSD is a pill with an icon, a level track and the value. At the top and
the bottom it is horizontal. At the left and the right it is vertical: the
value is on top and the track fills upward. The brightness icon follows the
level. When the sink is muted, the icon and the track turn grey (the muted
level) and the level stays visible. Above 100 %, the track is full and takes the
warning colour.

## Options

| Option     | Type     | Default   | Description                                                                      |
| ---------- | -------- | --------- | -------------------------------------------------------------------------------- |
| `position` | `string` | `"right"` | Screen edge for the OSD indicator: `top`, `bottom`, `left`, or `right`.          |

The pill is `[tokens.size] osd_length` by `osd_breadth` (70 by 14 units, 280
by 56 px) in `theme.toml`, 24 px (`[tokens.spacing] xxxlarge`) off its edge,
and stays up for `[tokens.motion] hold_ms` (2000 ms). Its opacity is
`[tokens.surface] osd`, unset following `opacity`. A theme hot reload
resizes it. `osd.opacity` is deprecated. For one release the old key still applies, with a warning and a `gpuishell --validate` note; a token set in `theme.toml` wins over it. See the [theme reference](/gpui-shell/reference/theme/#moved-from-configtoml).

## Example

```toml
[osd]
position = "bottom"
```
