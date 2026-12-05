---
title: Notifications
description: Notification center and popup configuration reference.
---

The `[notification]` section controls the notification center and the popups.

## Options

| Option               | Type     | Default       | Description |
| -------------------- | -------- | ------------- | ----------- |
| `center_width`       | `float`  | `420.0`       | Width of the notification center. |
| `center_height`      | `float`  | `540.0`       | Maximum height of the notification center. Past it, the list scrolls. |
| `popup_position`     | `string` | `"top-right"` | `top-left`, `top-right`, `bottom-left` or `bottom-right`. |
| `popup_width`        | `float`  | `360.0`       | Width of a popup. The popup window is 24 px wider. |
| `popup_height`       | `float`  | `320.0`       | Maximum height of the popup stack at rest. Hovered, the stack grows to the screen height and then scrolls. |
| `popup_margin_top`   | `float`  | `0.0`         | Space added past the gap that the popups keep from the bar and the screen edge. |
| `popup_margin_right` | `float`  | `0.0`         | Same, on the right. |
| `popup_margin_bottom`| `float`  | `0.0`         | Same, at the bottom. |
| `popup_margin_left`  | `float`  | `0.0`         | Same, on the left. |
| `popup_stack_limit`  | `int`    | `16`          | Most popups at once. Older ones stay in the notification center. |
| `opacity`            | `float`  | unset         | Opacity of the popups, from 0.0 to 1.0. Unset, it follows `opacity` in `theme.toml`. The center follows `[panels] opacity`. |

Only the margins on the anchored sides apply. With the default margins, the
popups sit 12 px under the bar and their edge lines up with the bar islands.

## Icons

`[notification.icons]` takes `bell`, `bell_off`, `close` and `dnd`. Each is a
name from the embedded set or a path to your own file.

## Popups

At rest, the newest popup shows one line of summary and one line of body,
with up to two edges of the older popups under it. Hover the stack to open
every popup in full: the timers stop until the pointer leaves. A critical
notification has no timer and stays until you dismiss it.

The popups close while the notification center is open. Do not disturb
hides the popups, and the center still lists the new notifications.

## Removed options

`popup_card_collapsed_height` and `popup_card_expanded_height` have no effect.
The popups are as tall as their content. A config that sets them still
loads and logs a warning.
