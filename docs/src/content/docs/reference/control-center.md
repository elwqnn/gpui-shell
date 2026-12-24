---
title: Control Center
description: Control center configuration reference.
---

The `[control_center]` section configures the control center panel. The
`Settings` bar widget opens it.

## Layout

The panel is 340 px wide (`[tokens.size] control_center_width`, 85 units, in
`theme.toml`). It opens 12 px under the Settings island, centred on it, and
stays on the monitor. Its height follows the content up to 900 px
(`control_center_max_height`, 225 units), then the content scrolls. The
opacity of every panel is `[tokens.surface] panel`, unset following
`opacity`; `[panels] opacity` in `config.toml` is deprecated. For one release the old key still applies, with a warning and a `gpuishell --validate` note; a token set in `theme.toml` wins over it. See the [theme reference](/gpui-shell/reference/theme/#moved-from-configtoml). A theme hot reload resizes an open panel. Other panels opened from an island keep the same
12 px.

- **Header**: battery level and status, then the charge limit (only when the
  battery supports one), the power profile (gauge, zap, moon; only when a
  power profile service such as power-profiles-daemon answers), the config
  editor and the Power section. The battery takes the warning colour at
  UPower's low level and the error colour at its critical level (20 % and
  5 % when UPower gives no level); charging shows only in the icon, never
  as green.
- **Levels**: volume and brightness in one card. Brightness shows only with a
  backlight. The icon mutes the volume and turns grey while
  muted; `−` and `+` step by 5 %. The chevron of the volume opens the Audio
  section.
- **Toggles**: WiFi and Bluetooth, Mic and VPN, then Night light and Keep
  awake. VPN shows only with a saved VPN profile. The chevron of a tile opens
  its section. A WiFi or Bluetooth switch that takes more than 100 ms shows
  "Turning on..." or "Turning off..." and takes no click until it ends. The
  Bluetooth tile shows the name of the connected device, or the count when
  there are more.
- **Section**: one card under the tiles, one section at a time.
  - Audio: the devices under OUTPUT and INPUT, the default one marked. Click
    another device to make it the default. The running streams that follow the
    default move to it.
  - WiFi: the networks, connected first. A saved network shows "Saved" and a
    forget button on hover. A lock marks a secured network without a saved
    password. A secured network asks for its password in the card.
  - Bluetooth: the devices under PAIRED and NEARBY. A paired device shows a
    remove button on hover; a nearby device shows a pair button.
  - VPN: the saved profiles. Click a profile to connect it.
  - Power: Lock, Sleep, Log out, Reboot and Power off. Log out, Reboot and
    Power off end the session, so they need a second press: the first press
    changes the row to "Confirm" for 3 seconds.

## Keyboard

Every panel and menu has the same keys. A ring shows the control that has the
focus, and it goes away when you use the mouse.

| Key | Effect |
| --- | ------ |
| `Tab`, `Down` | Next control |
| `Shift+Tab`, `Up` | Previous control |
| `Enter`, `Space` | Press the control |
| `Left`, `Right` | Move a slider by 5 % |
| `Delete` | Forget the saved network, remove the paired device or dismiss the [notification](/gpui-shell/reference/notifications/) that has the focus |
| `Escape` | Close the panel, or the WiFi password prompt |

A panel opened with `gpuishell --toggle` has the keyboard at once. After a click
on the bar, the compositor decides when the panel gets it.

## Night light and Keep awake

| Option                    | Type      | Default | Description                                     |
| ------------------------- | --------- | ------- | ----------------------------------------------- |
| `night_light_temperature` | `integer` | `4500`  | Colour temperature in kelvin. Lower is warmer.  |

**Night light** makes the screen warmer with a program of the compositor:
`hyprsunset` on Hyprland, `wlsunset` on Niri and Mango. The shell does not
install it. When the program is missing, the tile shows "Needs hyprsunset"
after a press. When another night light already runs, the program can stop at
once and the tile shows "hyprsunset failed". A new temperature applies the
next time you turn the tile on.

**Keep awake** holds an idle inhibitor of logind, so hypridle does not lock
the screen or suspend while the tile is on. Check it with
`systemd-inhibit --list`. An idle daemon that does not read the inhibitors of
logind, such as swayidle in some setups, ignores the tile. The inhibitor does
not stop a suspend that you ask for.

The shell saves Keep awake in `state.toml`: when you leave it on, it comes back
at the next start of the shell or of the session, until you turn it off. While
it is on, the [Settings island](/gpui-shell/reference/bar/#settings-module)
shows an eye, because the screen does not lock by itself.

Both end with the shell. Night light is off after a restart.

## Power actions

The `[control_center.power_actions]` table sets the commands for power operations.

| Option     | Type     | Default                                            | Description                       |
| ---------- | -------- | -------------------------------------------------- | --------------------------------- |
| `lock`     | `string` | `'loginctl lock-session'`                          | Command to run for lock.          |
| `sleep`    | `string` | `'systemctl suspend'`                              | Command to run for sleep/suspend. |
| `logout`   | `string` | `'loginctl terminate-session "$XDG_SESSION_ID"'`   | Command to run for log out.       |
| `reboot`   | `string` | `'systemctl reboot'`                               | Command to run for reboot.        |
| `poweroff` | `string` | `'systemctl poweroff'`                             | Command to run for power off.     |

Commands run via `sh -c`. Set a command to an empty string to disable it: its
row in the Power section shows as disabled.

`loginctl lock-session` asks the session to lock. A locker must listen for
that, such as hypridle with a `lock_cmd`; without one, set `lock` to the
locker itself, for example `hyprlock`.

## Example

```toml
[control_center]
night_light_temperature = 4000

[control_center.power_actions]
lock = "hyprlock"
sleep = "systemctl suspend"
reboot = "systemctl reboot"
poweroff = "systemctl poweroff"
```
