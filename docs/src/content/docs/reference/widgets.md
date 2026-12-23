---
title: Widgets
description: Put your own cards on the home of the launcher, each from one Svelte file.
---

A widget is a card on the home of the [launcher](/gpui-shell/reference/launcher/), above the list. It is one `.svelte` file in the folder of an [extension](/gpui-shell/reference/extensions/). Its script runs in Node: it can read files, start programs and use the network. The shell draws its markup with its own window, fonts and colors. There is no browser.

The cards show when the query is empty, and hide when you type. The launcher shows 4 cards at most. The `show` key of [`[launcher.cards]`](/gpui-shell/reference/launcher/#cards) gives the choice and the order. By default your widgets come after the builtin cards, in the order of the names of their folders.

:::caution
A widget has all the rights of your user, like an `exec` line in the configuration of your compositor. Read its files before you add it. The shell never installs, downloads or updates a widget.
:::

## Install

Widgets need Node 24 or newer, and the package [`gpuix-svelte`](https://www.npmjs.com/package/gpuix-svelte). The shell does not install them. Put the package in the runtime folder of the widgets:

```bash
mkdir -p ~/.local/share/gpuishell/widgets
npm install --prefix ~/.local/share/gpuishell/widgets --ignore-scripts --omit=optional gpuix-svelte@0.6.0
```

- With `XDG_DATA_HOME` set, the runtime folder is `$XDG_DATA_HOME/gpuishell/widgets`.
- `node` must be on the `PATH` of the shell.
- `--omit=optional` leaves out the window library of the package. The shell does not use it.

If one of the two is missing, each card says so. Install it, then open the launcher again.

## First widget

Make the folder `~/.config/gpuishell/extensions/clock/` with two files. The first is `extension.toml`:

```toml
schema = 1
name = "Clock"
icon = "clock"
widget = "Widget.svelte"
```

The second is `Widget.svelte`:

```svelte
<script>
  import { onDestroy } from 'svelte';

  let now = $state(new Date());
  let seconds = $state(false);
  const time = $derived(now.toLocaleTimeString([], { timeStyle: seconds ? 'medium' : 'short' }));

  const timer = setInterval(() => (now = new Date()), 1000);
  onDestroy(() => clearInterval(timer));
</script>

<div class="card">
  <text class="time">{time}</text>
  <button class="button" aria-label="Show or hide the seconds" onclick={() => (seconds = !seconds)}>
    <svg class="icon" src="icon:clock" />
  </button>
</div>

<style>
  .card { display: flex; align-items: center; justify-content: space-between; height: 100%; padding: 12px; }
  .time { font-size: var(--font-large); color: var(--text); }
  .button { display: flex; align-items: center; justify-content: center; width: 28px; height: 28px; border-radius: var(--radius); }
  .button:hover { background-color: var(--hover); }
  .icon { width: 16px; height: 16px; color: var(--accent); }
</style>
```

Open the launcher. The card shows the time, and its button shows or hides the seconds.

An extension with `widget` needs no `exec` and no `prefix`. It can also have both, and then it adds a card and a list. The [manifest](/gpui-shell/reference/extensions/#manifest) has the rules of each key.

## Script

A widget is a [Svelte 5](https://svelte.dev/docs/svelte/overview) component with runes. Its script can import:

- The modules of Node, such as `node:fs` and `node:child_process`.
- The `.svelte`, `.js` and `.ts` files of its folder, with a relative path.
- `svelte`.

It gets one prop:

| Prop | Value |
| --- | --- |
| `stateDir` | A folder for the data of the widget: `~/.local/state/gpuishell/widgets/<folder name>`, or the same path in `$XDG_STATE_HOME`. It exists, and only your user can read it |

```svelte
<script>
  const { stateDir } = $props();
</script>
```

One Node process runs all the widgets. It starts when the home of the launcher shows and stops 5 seconds after the launcher closes. The last cards show at once at the next open, until the new ones replace them.

- Stop each timer and each child process in `onDestroy`. A new version of the card starts its own.
- Write what must stay to `stateDir`. The variables of the script go away with the process.
- Never block the script with a long loop or a long synchronous call. All the cards wait for it.
- Start a program with `spawn` or `execFile` and a list of arguments. Do not put text from outside, such as the title of a song, in a command for a shell.

## Markup

| Tag | What it draws |
| --- | --- |
| `<div>` | A box |
| `<text>` | A text. Put each text in this tag |
| `<button>` | A box to click. It has no look of its own |
| `<img src="...">` | An image, from an absolute path or an `http(s)` link. An SVG file does not show |
| `<svg src="icon:NAME">` | An [icon of the shell](https://github.com/andre-brandao/gpui-shell/tree/main/crates/assets/icons), by its name without `.svg` |

Each other tag is a box. `onclick` is the only event. It works on each box and each text. `Ctrl+1` to `Ctrl+9` press the first 9 buttons of the whole row, from left to right. The buttons of a [builtin card](/gpui-shell/reference/launcher/#cards) on the left of yours come first. The numbers show while you hold `Ctrl`. A click does not close the launcher.

Give each button without a text an `aria-label`.

A card is about 112 px high, and from 260 to 1080 px wide. The shell cuts what does not fit. The card has a border, and no padding: add your own.

## Style

A `<style>` block takes class and tag selectors, with `:hover` and `:active`. A `style` attribute works too. These are the properties:

| Group | Properties |
| --- | --- |
| Layout | `display` (`flex`, `none`), `flex-direction`, `flex-wrap`, `flex-grow`, `flex-shrink`, `flex-basis`, `align-items`, `align-self`, `justify-content`, `gap`, `row-gap`, `column-gap` |
| Size | `width`, `height`, and `min-` and `max-` of both |
| Space | `padding` and `margin`, and each of their sides |
| Position | `position` (`relative`, `absolute`), `top`, `right`, `bottom`, `left` |
| Color | `color`, `background-color`, `background` (a color), `border-color`, `opacity` |
| Border | `border-width` and each of its sides, `border-radius` and each of its corners |
| Text | `font-size`, `font-weight`, `line-height`, `text-align`, `white-space`, `text-overflow`, `line-clamp` |
| Other | `overflow` (`hidden`), `overflow-x`, `overflow-y`, `cursor` (`pointer`) |

- A size is in `px`. The `width` and `height` properties also take `%` and `auto`.
- `line-height` takes `px`, or a factor of the size of the text below 4.
- Write a color as a theme variable or as `#rrggbb`.
- Write `flex-grow: 1; flex-basis: 0` in place of `flex: 1`.
- Write `border-width` and `border-color` in place of `border`.
- `@media`, gradients, shadows and animations do not work.
- Do not use `:root`. Its rules go to all the cards.

The shell ignores a property that it does not know.

## Theme

These variables follow the theme of the shell. Use them in place of fixed colors and sizes, for example `color: var(--muted)`.

| Variable | Value |
| --- | --- |
| `--text`, `--muted` | The main text, and the second text |
| `--accent` | The accent color |
| `--card` | The background of a card |
| `--element`, `--hover` | The background of a control, and the same under the pointer |
| `--border` | The color of a border |
| `--success`, `--warning`, `--error`, `--info` | The colors of a status |
| `--font-small`, `--font`, `--font-large` | The sizes of a text |
| `--radius` | The radius of a corner |

## Hot reload

Save a file of the widget while the launcher is open. The card changes at once, with no restart. This works for the `.svelte` file and for each `.svelte`, `.js` and `.ts` file that it imports with a relative path. The card starts again, so its variables go back to their first values.

A new `extension.toml` shows at the next open of the launcher.

## Errors

A card shows its error in place of its content. The other cards go on.

- An error in a file shows with the file, the line and the column, for example `Widget.svelte:2:11 Unexpected token`. The next good save clears it.
- An error while the widget runs shows its message. This is an error at the start, in a click, in a timer, in a promise or in a program that does not start.

The complete error and each `console.log` go to `~/.cache/gpuishell/widgets/host.log`, or to the same path in `$XDG_CACHE_HOME`. The file starts again with each start of the process. The lines of an error in a `.svelte` file are the lines of the compiled code, not of your file.

```bash
tail -F ~/.cache/gpuishell/widgets/host.log
```

`gpuishell --validate` checks the manifest, and that the file of `widget` exists. It does not run the widget.

To turn all the widgets off, set the mode of their service in `config.toml`:

```toml
[services]
widgets = "off"
```

## Limits

| Limit | Value | Past it |
| --- | --- | --- |
| Cards | 4 | The launcher does not show the others |
| Elements | 2000 for all the cards | The shell ends the process, and each card shows why |
| Changes in one update | 1 MiB | The shell ends the process, and each card shows why |
| Depth of the elements | 32 | The shell cuts the content |
| Text | 500 characters each | The shell cuts the text |
| Error | 300 characters | The shell cuts the message |

A widget cannot have a text field or a scroll, and it does not refresh while the launcher is closed.

## Examples

The repository has three widgets in [`examples/extensions`](https://github.com/andre-brandao/gpui-shell/tree/main/examples/extensions):

| Folder | Card | Needs |
| --- | --- | --- |
| `now-playing` | The cover, the title and the artist of your media player, with buttons for previous, play or pause, and next | `playerctl` |
| `system` | The load of the CPU, the memory and the disk of `/`, each 2 seconds | |
| `timer` | A timer of 5, 15 or 25 minutes. It goes on when the launcher is closed, and sends a notification at its end | `notify-send` |

From a clone of the repository, link one into your configuration:

```bash
mkdir -p ~/.config/gpuishell/extensions
ln -s "$PWD/examples/extensions/timer" ~/.config/gpuishell/extensions/
```

The timer waits with `sleep`, which stops while the computer is suspended. After a suspend, its notification comes late.
