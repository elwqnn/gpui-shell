---
title: Notifications
description: Notification center and popup configuration reference.
---

The `[notification]` section controls the notification center and the popups.

## Options

| Option               | Type     | Default       | Description |
| -------------------- | -------- | ------------- | ----------- |
| `popup_position`     | `string` | `"top-right"` | `top-left`, `top-right`, `bottom-left` or `bottom-right`. |
| `popup_margin_top`   | `float`  | `0.0`         | Space added past the gap that the popups keep from the bar and the screen edge. |
| `popup_margin_right` | `float`  | `0.0`         | Same, on the right. |
| `popup_margin_bottom`| `float`  | `0.0`         | Same, at the bottom. |
| `popup_margin_left`  | `float`  | `0.0`         | Same, on the left. |
| `popup_stack_limit`  | `int`    | `16`          | Most popups at once. Older ones stay in the notification center. |

## Sizes

The sizes are theme tokens in `theme.toml`; a theme hot reload resizes the
windows:

| Token | Default | Description |
| ----- | ------- | ----------- |
| `[tokens.size] notification_center_width` | `105` (420 px) | Width of the notification center. |
| `[tokens.size] notification_center_height` | `135` (540 px) | Maximum height of the notification center. Past it, the list scrolls. |
| `[tokens.size] toast_width` | `90` (360 px) | Width of a popup. The popup window is 24 px wider. |
| `[tokens.size] notification_popup_height` | `80` (320 px) | Maximum height of the popup stack at rest. Hovered, the stack grows to the screen height and then scrolls. |
| `[tokens.surface] notification` | unset | Opacity of the popups. Unset, it follows `opacity`. The center follows `[tokens.surface] panel`. |

`center_width`, `center_height`, `popup_width`, `popup_height` and `opacity`
in `[notification]` are deprecated. For one release the old key still applies, with a warning and a `gpuishell --validate` note; a token set in `theme.toml` wins over it. See the [theme reference](/gpui-shell/reference/theme/#moved-from-configtoml).

Only the margins on the anchored sides apply. With the default margins, the
popups sit 12 px under the bar and their edge lines up with the bar islands.

## Keyboard

The [keys of every panel](/gpui-shell/reference/control-center/#keyboard) work
in the notification center: `Tab` goes from card to card and to their buttons,
and `Delete` dismisses the card. The popups never take the keyboard.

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

When a command to a service, a launch, a power action or an open fails, the
shell posts one card, such as `Launch failed`, and the next failure replaces
it. The card never has the command, the link or the error: start the shell
with `RUST_LOG=warn` to see the reason in its log.

Notification images (image data, or a PNG, JPEG, GIF, BMP, WebP or SVG file
of at most 16 MiB) are copied to `notifications/` under the
[cache directory](/gpui-shell/reference/configuration/#cache); other files
are ignored. An SVG file must be in an icon theme folder (`~/.icons`,
`~/.local/share/icons`, `icons` in `$XDG_DATA_DIRS`) or in
`/usr/share/pixmaps`; a link to a file elsewhere does not count.

## Removed options

`popup_card_collapsed_height` and `popup_card_expanded_height` have no effect.
The popups are as tall as their content. A config that sets them still
loads and logs a warning.
