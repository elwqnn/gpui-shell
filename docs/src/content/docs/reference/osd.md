---
title: OSD
description: On-Screen Display configuration reference.
---

The `[osd]` section controls the volume and brightness on-screen display.

The OSD is a pill with an icon, a level track and the value. At the top and
the bottom it is horizontal. At the left and the right it is vertical: the
value is on top and the track fills upward. The brightness icon follows the
level. When the sink is muted, the icon and the track take the error colour and the level
stays visible. Above 100 %, the track is full and takes the warning colour.

## Options

| Option     | Type     | Default   | Description                                                                      |
| ---------- | -------- | --------- | -------------------------------------------------------------------------------- |
| `position` | `string` | `"right"` | Screen edge for the OSD indicator: `top`, `bottom`, `left`, or `right`.          |
| `opacity`  | `float`  | unset     | Opacity of the pill, from 0.0 to 1.0. Unset, it follows `opacity` in `theme.toml`. |

## Example

```toml
[osd]
position = "bottom"
```
