---
title: Launcher
description: Launcher configuration reference.
---

The `[launcher]` section controls the command launcher window: its placement and its modules. Its size is a theme token.

## Layout

The launcher has three zones that never move:

- **Scope** (top): the scope chip, the query, then the facets or the result count. A typed prefix (for example `;svc`) turns into the chip and leaves the input. Backspace in an empty input removes the scope.
- **Inspect** (middle): the index on the left lists the items in sections, one line per item (a two-column grid for wallpapers, themes and clipboard images). The inspector on the right explains the selected item: a picture, the title, the facts, then related items or actions.
- **Act** (bottom): `esc` and the path of open pages on the left, the second action and `Actions tab`, then the primary action as a button.

A prefix that a longer prefix or alias can still become waits for the next character: `;s` waits, because `;svc` and `;sys` can follow. While it waits, the launcher stays on the home and lists only the modules that the text can still become (`;s` lists Services and System Info). Type a space or the query to scope to `;s` (an alias of Services), or press `Enter` on a module.

## Home

With no scope and an empty input, the launcher shows the home:

- **RECENT**: the last 5 apps that you launched from the launcher or the dock, with the time since the launch.
- **MODULES**: the 17 modules, then your [extensions](/gpui-shell/reference/extensions/), each with its glyph and its prefix. The inspector shows a live preview of the module: the recent apps for Applications, the player for Media, CPU and memory for System Info, the last 3 clips for Clipboard, the running services for Services.

`Enter` on a recent app opens it. `Enter` on a module enters its scope.

Type `?` to show the home with only the modules. The Help module is removed.

## Cards

The home shows a row of cards above the list. The row hides when you type. `Ctrl+1` to `Ctrl+9` press the buttons of the cards, from left to right. Hold `Ctrl` to see the digits.

| Card          | Id              | Shows                                                             |
| ------------- | --------------- | ----------------------------------------------------------------- |
| Clock         | `clock`         | The time as a dot matrix, and the date                            |
| Calendar      | `calendar`      | The date, the week and the days of the month                      |
| Weather       | `weather`       | The sky, the temperature and the next hours                       |
| Now playing   | `now-playing`   | The track of the media player, and its controls                   |
| Notifications | `notifications` | The last notifications, or do not disturb                         |
| Clipboard     | `clipboard`     | The last three clips, to copy one again                           |
| Workspaces    | `workspaces`    | The first ten workspaces, to go to one                            |
| System        | `system`        | The load of the CPU, the memory and the disk, and the temperature |
| Network       | `network`       | The name of the link, and its download and upload rates           |
| Battery       | `battery`       | The charge, the time left, and the charge of 2 Bluetooth devices  |
| Focus         | `focus`         | A timer of 15, 25 or 50 minutes                                   |
| Commits       | `commits`       | Your commits of this week and of the last weeks                   |

`[launcher.cards]` in `config.toml` holds the settings of the cards. The page Launcher, Cards, Row of `;config` changes `show`: it adds, moves and removes the cards. A change of `show` applies the next time that the launcher opens.

| Option           | Type       | Default                                                   | Description                                                 |
| ---------------- | ---------- | --------------------------------------------------------- | ----------------------------------------------------------- |
| `show`           | `string[]` | `["clock", "now-playing", "notifications", "extensions"]` | The cards, from left to right. The row shows 4 at most, and fewer in a narrow launcher. |
| `weather_city`   | `string`   | `""`                                                      | The city of the weather card.                               |
| `commits_folder` | `string`   | `""`                                                      | The folder with the repositories that the commits card reads. |

`show` takes these names:

- The id of a card of the table.
- `ext:<folder>`: the [widget](/gpui-shell/reference/widgets/) of one extension, by the name of its folder.
- `extensions`: each widget that the list does not name.

The launcher skips a name that it does not know, and logs a warning. `show = []` removes the row. Without a widget in `show`, the launcher does not start Node.

### Weather

The weather comes from [Open-Meteo](https://open-meteo.com/), with the licence [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The shell sends the name in `weather_city`, and then the coordinates that Open-Meteo gives for it. Open-Meteo also sees your IP address, as each server does. The shell sends no key and no other data.

The shell asks when the home opens, and keeps an answer for 15 minutes. After an error, it asks again the next time that the home opens. With an empty `weather_city`, or without `weather` in `show`, it sends nothing.

### Focus

A focus goes on when the launcher closes. Its end is a time of the clock, so a suspend does not move it. At the end, the shell shows a notification that stays until you read it. A restart of the shell loses the focus.

### Commits

The card needs `git` 2.45 or later. It never fetches from a remote. It finds the repositories in `commits_folder`, 3 levels deep and 200 at most. It skips the hidden folders, and it does not look for a repository inside a repository. It counts the commits on all branches whose author has the `user.email` of the repository. A commit in two clones counts one time.

The shell reads the repositories when the home opens, and keeps the result for 5 minutes.

## Universal search

Text with no scope and no prefix searches several modules at the same time. The index shows one section for each module that has a match, with this number of rows at most:

| Section | Rows | Content |
| --- | --- | --- |
| Applications | 5 | Apps, matched on the name, the description and the keywords of the desktop file |
| Commands | 5 | WiFi, Bluetooth, Mute, Night Light, Keep Awake, Do Not Disturb, the two panels and the power actions |
| Calculator | 1 | The answer, when the text is a sum such as `2+3*4`. A date or a phone number (`2024-11-02`, `555-1234`) gives no answer |
| Settings | 3 | Config keys as `Section › Key`, with the value. Matched on the name and the key |
| Windows and workspaces | 5 | Open windows, matched on the title and the app, then workspaces |
| Clipboard | 3 | Clipboard entries. No section when the clipboard service is `off` |
| Modules | 3 | Modules, matched on the name and the description. `Enter` enters the scope |

The section with the best match is first. An answer of the calculator is always above the others.

Each item keeps the actions and the inspector of its module. The section header shows the number of rows.

### Ranking

- A title that is the text is the best match, then a title that contains the text as you typed it.
- The letters of the text can also be scattered in a title. Each group of letters must then start a word or a capital in a word: `vsc` finds Visual Studio Code, and `code` does not find "Close on click outside".
- A group can skip one letter inside a word, so a small typing error still matches: `firfox` finds Firefox, and `kity` finds kitty.
- A description, a keyword and a clipboard entry match only as you typed them. They rank below a title.
- The last apps that you launched get a small bonus. It decides between matches that are almost equal. A command gets a little more, so `lock` selects Lock.

### Fallbacks

The **FALLBACKS** section is always last:

- **Search the web for “…”** with the default web provider. `Shift+Enter` runs the text in Shell.
- **Run “…” in Shell**.
- **Search files for “…”** opens Files with the text.
- **Show all modules** (only when no other section has a match): opens the `?` home.

When no section matches, the count shows `0 results`, the fallbacks are the only rows and the first one is selected.

## Actions

`Enter` runs the first action of an item, `Shift+Enter` the second. Open the menu with `Tab` to see them all.

An action that ends the session (Log out, Reboot, Power off) asks first. The first press changes its title to **Confirm** for 3 seconds, and a second press runs it. `Escape`, another item or another action cancels it.

A key that you hold presses one time only, so it cannot confirm by itself. An action that steps a value repeats while you hold its key: the volume in Media (`Alt+Up`, `Alt+Down`) and the order of the bar widgets in Config.

The selection moves at once, with no animation. The row under a pointer that does not move is not highlighted when the launcher opens.

## Launch history

Each app that you open from the launcher or the dock goes to the start of the launch history in `state.toml`, next to `config.toml`, by its desktop file id (for example `org.gnome.Nautilus.desktop`). The shell writes this file, never `config.toml`, and changes only its own keys: other top-level keys and comments stay. The history keeps the 30 last apps, each one time. An app that is no longer installed does not show. If `state.toml` is missing, the history is empty. If it does not parse, the history is empty, the shell logs a warning and does not write the file until the next start.

The history gives the RECENT section, the time on each app row and the **Launched** fact in the details of an app.

## Options

| Option          | Type    | Default | Description                              |
| --------------- | ------- | ------- | ---------------------------------------- |
| `margin_top`    | `float` | `100.0` | Top margin for layer-shell placement.    |
| `margin_right`  | `float` | `0.0`   | Right margin for layer-shell placement.  |
| `margin_bottom` | `float` | `0.0`   | Bottom margin for layer-shell placement. |
| `margin_left`   | `float` | `0.0`   | Left margin for layer-shell placement.   |

The window is `[tokens.size] launcher_width` by `launcher_height` in `theme.toml` (275 by 180 units, 1100 by 720 px), held inside the monitor less the margins; a theme hot reload resizes it. Its opacity is `[tokens.surface] launcher`, unset following `opacity`.

`launcher.width`, `launcher.height` and `launcher.opacity` are deprecated. For one release the old key still applies, with a warning and a `gpuishell --validate` note; a token set in `theme.toml` wins over it. See the [theme reference](/gpui-shell/reference/theme/#moved-from-configtoml). A config written by an older version may still carry `width = 600.0` and `height = 450.0`: remove them to get the default size.

## Example

```toml
[launcher]
margin_top = 150.0
```

## Launcher Modules

The launcher is made of modules, each opened by a command prefix. Each module is configured in its `[launcher.modules.<module>]` section (`[launcher.views.<module>]` still works).

The four modules you type most have a symbol: `@` apps, `$` shell, `!` web and `=` calculator. Every other module has `;` and a word. The prefixes of older versions still work as aliases. Each module section takes two keys:

| Option    | Type       | Default                    | Description |
| --------- | ---------- | -------------------------- | ----------- |
| `prefix`  | `string`   | See the table below        | Command prefix to invoke the module. |
| `aliases` | `[string]` | The old prefix, or `[]`    | More prefixes that invoke the module. `aliases = []` turns the old prefix off. |

When several prefixes or aliases match, the longest wins. A prefix or alias used by two modules goes to one of them only, so keep them unique.

The `[launcher.modules.help]` section is no longer used. A config that still has it loads, and the shell logs a warning.

| Module | Prefix | Aliases | Index | Inspector |
| --- | --- | --- | --- | --- |
| Applications | `@` | | Apps with their icon and the time since the last launch | Icon, description and open windows; `Tab` then `Enter` on a window focuses it. `Shift+Enter` (Show Details) opens the app page: command, desktop file, categories, last launch, windows |
| Shell | `$` | | The typed command, then the commands run this session | The command, terminal and last run |
| Web Search | `!` | | The providers with their shebang | The query and the URL; other providers under "Try with" |
| Files | `;file` | `;f` | The places and the recent files, or a folder; a search lists the matches in the folder and below it | The image, the first lines of a text or the content of a folder, then the kind, size, date and folder |
| Workspaces | `;win` | `;ws` | The open windows, last focused first, then one section of workspaces per monitor | A preview of the workspace and its windows. On a window, `Enter` focuses it and `Shift+Enter` closes it |
| Wallpaper | `;wall` | `;wp` | A grid of thumbnails | The wallpaper, its size, "Theme from Wallpaper" |
| Themes | `;theme` | `~` | Facets All, Built-in, Tinted, Wallpaper; a grid of previews | The 16 colours; Appearance and the registries. A dot shows each registry's state; updating, cloning and not downloaded are grey |
| Services | `;svc` | `;s` | Each service with a status dot and its start mode | Status, memory; `Enter` opens the service page |
| System Info | `;sys` | | Each metric with a meter | The value as a ring and the last 60 s as a chart |
| Media | `;media` | `;m` | Each player with a status dot; a track with no title shows the player's name | Cover, progress and controls |
| Calculator | `=` | | The result, the steps, the results you copied | The result in large digits |
| Clipboard | `;clip` | `;c` | Facets All, Text, Images; Images shows a grid | The clip, wrapped, with its characters and lines |
| Passwords | `;pass` | | The names of the entries, then "Generate" for a new name | The name and the actions |
| Emoji | `;emoji` | | The emoji that you used last, then all emoji by group | The emoji, its group and its shortcodes |
| Capture | `;cap` | | "Stop Recording" while one runs, the QR codes, the text or the colour of the last capture or the last recording, then "Screenshot Region", "Scan QR Code", "Text from Screen", "Pick Colour", "Record Region" and "Record Screen" | The full text and what you can do with it |
| Commands | `;cmd` | | The system controls with their state, the panels, then the power actions | The actions |
| Config | `;cfg` | | Sections, then keys, then options | A preview, the key facts, the values as rows |

To add a module of your own, see [Extensions](/gpui-shell/reference/extensions/).

Sizes (clips, memory, disk) read in base 1024 with one decimal, from B to GB: `3.0 KB`, `102.4 MB`, `1.5 GB`.

### Wallpaper Module

Browse and apply wallpapers from a directory. Optionally generates a color scheme from the wallpaper using Matugen.

**Invoke with:** `;wall` (alias `;wp`)

| Option                    | Type     | Default                | Description                                   |
| ------------------------- | -------- | ---------------------- | --------------------------------------------- |
| `prefix`                  | `string` | `";wall"`              | Command prefix to invoke the wallpaper module. |
| `aliases`                 | `[string]` | `[";wp"]`            | More prefixes that invoke the wallpaper module. |
| `directory`               | `string` | `"~/Pictures/Wallpapers"` | Directory containing wallpaper images.        |
| `matugen`                 | `bool`   | `true`                 | After a wallpaper is applied, generate dark and light themes from it in the background and offer them in the Themes module (facet Wallpaper). Nothing is applied until you pick one. "Theme from Wallpaper" generates and applies the theme that matches the current appearance. |
| `matugen_scheme`          | `string` | `"scheme-tonal-spot"`  | matugen `--type` to generate with.            |

The module lists the images of the directory and of its subfolders, 4 levels deep.

The grid has two columns. The `columns` key is no longer used: a config that sets it still loads, and the shell logs a warning.

Thumbnails are decoded once and cached in `thumbs/` under the [cache directory](/gpui-shell/reference/configuration/#cache).

#### Example

```toml
[launcher.modules.wallpaper]
prefix = ";wall"
aliases = [";wp"]
directory = "~/Pictures/Wallpapers"
```

### Files Module

Browse folders, find files by name and do the usual file work.

**Invoke with:** `;file` (alias `;f`)

With no query, the module shows your **Places** (the home folder, your user folders and the mounted drives) and your 20 **Recent** files. `Enter` on a folder opens its page. `Backspace` on an empty query goes back.

- **Search**: a query filters the folder, then finds files below it. On the start page it finds files in your home folder. A search skips `node_modules`, `target`, `__pycache__`, `venv`, cache folders and other file systems. It skips hidden files too, unless they show. It stops at 200,000 files, and the count then says **partial search**. The list shows the 200 best results.
- **Path**: a query that starts with `/` or `~` lists that folder, for example `~/Doc` or `/etc/`.
- **New folder**: on a folder page, type a name that does not exist and select **Create folder**.

| Key | Action |
| --- | --- |
| `Enter` | **Browse** a folder, or **Open** a file in its default application |
| `Shift+Enter` | **Open Folder** in the default application. On a file: **Open With…** in the page of its folder, else **Show in Folder** |
| `Ctrl+O` | **Open With…**: choose an application for the file. The list has no terminal program |
| `Ctrl+Shift+C` | **Copy Path** |
| `F2` | **Rename…** |
| `F5` | **Copy To…** |
| `F6` | **Move To…** |
| `Ctrl+Shift+V` | **Copy Here** or **Move Here**, in the folder that the list shows |
| `Ctrl+Shift+D` | **Move to Trash**. It asks for a second press |
| `Alt+Up` | **Open Parent Folder** |
| `Ctrl+T` | **Sort by Date** or **Sort by Name** |
| `Ctrl+H` | **Show Hidden Files** or **Hide Hidden Files** |
| `Ctrl+G` | **Show as Grid** or **Show as List** |

The `Tab` menu also has **Copy File**, to paste the file in another program, and **Open in Terminal**. The terminal is the one of the Shell module.

To copy or move a file or a folder, select **Copy To…** or **Move To…**. The module then holds the entry and shows the places. Go to a folder, or type its path. The first row names the entry and the folder: select it, or press `Ctrl+Shift+V` on any row. **Cancel** on that row drops the entry.

- A copy or a move never replaces a file. When the name is taken, the new entry gets a free one, such as `name (2).txt`.
- One copy or move runs at a time. It goes on when the launcher closes. Its row shows on each page, with **Stop**, which asks for a second press.
- After a stop or a failure, the original stays. A move to another drive removes the original only after the copy is complete.

The grid shows images as thumbnails and other entries as icons.

The module does not offer a move, a rename or the trash for the home folder, a place or a mounted drive. A rename never replaces a file. The order, the hidden files and the grid stay as you set them until the shell stops.

A file that only you can read, or a `.env` file, shows no text in the inspector. File names show only in this module, not in the universal search.

The trash and the recommended applications need `gio`. The copy of a folder needs `cp` of coreutils 9.5 or later.

| Option        | Type       | Default   | Description                                |
| ------------- | ---------- | --------- | ------------------------------------------ |
| `prefix`      | `string`   | `";file"` | Command prefix to invoke the files module. |
| `aliases`     | `[string]` | `[";f"]`  | More prefixes that invoke the files module. |
| `show_hidden` | `bool`     | `false`   | Show hidden files when the shell starts.   |
| `grid`        | `bool`     | `false`   | Show files as a grid when the shell starts. |

#### Example

```toml
[launcher.modules.files]
prefix = ";file"
aliases = [";f"]
show_hidden = true
grid = true
```

### Services Module

View the health status of all system services (Audio, Network, Bluetooth, UPower, MPRIS, Notifications, Tray, System Info, Privacy, Wallpaper, Brightness, Clipboard, Session, Widgets, and Compositor). The section header shows how many run. `Enter` opens the service page: restart, stop or start, and the start mode.

**Invoke with:** `;svc` (alias `;s`)

| Option    | Type       | Default   | Description                                   |
| --------- | ---------- | --------- | --------------------------------------------- |
| `prefix`  | `string`   | `";svc"`  | Command prefix to invoke the services module. |
| `aliases` | `[string]` | `[";s"]`  | More prefixes that invoke the services module. |

#### Example

```toml
[launcher.modules.services]
prefix = ";svc"
aliases = [";s"]
```

### Clipboard Module

Find a text, an image or a file that you copied.

**Invoke with:** `;clip` (alias `;c`)

| Key | Action |
| --- | --- |
| `Enter` | **Paste**: copies the entry, closes the launcher and pastes into the window that had the focus. In a terminal it sends `Ctrl+Shift+V`, else `Ctrl+V` |
| `Shift+Enter` | **Copy to Clipboard** |
| `Ctrl+Shift+X` | **Delete Entry** |
| `Ctrl+Shift+D` | **Clear History**. It asks for a second press |

The shell sends the paste keys only when that window has the keyboard again. When another window, a layer such as a screenshot tool, or the lock screen has it, the entry is only copied. On Hyprland, the paste is also held back while the pointer is over a layer of another program, such as another bar. A notification then says that the entry was copied, but not pasted. The paste needs `wtype`.

| Option    | Type       | Default   | Description                                    |
| --------- | ---------- | --------- | ---------------------------------------------- |
| `prefix`  | `string`   | `";clip"` | Command prefix to invoke the clipboard module. |
| `aliases` | `[string]` | `[";c"]`  | More prefixes that invoke the clipboard module. |

#### Example

```toml
[launcher.modules.clipboard]
prefix = ";clip"
aliases = [";c"]
```

### Passwords Module

Copy, paste or generate a password of your [pass](https://www.passwordstore.org/) store. The password is the first line of an entry. The names show only in this module, not in the universal search.

**Invoke with:** `;pass`

| Key | Action |
| --- | --- |
| `Enter` | **Copy Password** |
| `Shift+Enter` | **Paste Password**: copies it, then pastes it into the window that had the focus, as `;clip` does. It does not press `Enter` |

Type a name that does not exist, for example `web/shop`, to get **Generate**. It makes a password with `pass generate` and copies it. It never changes an entry that exists.

The launcher closes first, so the passphrase prompt of GnuPG can get the keys. It waits 2 minutes at most. A new choice during that time ends the one before it: only the newest one is copied and pasted. A **Generate** that runs still makes its entry.

A notification says when nothing was copied, for example because the first line of the entry is empty, or when the password was copied but not pasted.

- The password stays on the clipboard for 45 seconds, or until you copy something else. If the shell ends before that, the password stays.
- The password stays out of the clipboard history. Another program of your user can read the clipboard during that time, and a clipboard manager that ignores the password hint can store it.

The module needs `pass`, wl-clipboard 2.3 or later, and `wtype` to paste. The store is `PASSWORD_STORE_DIR`, or `~/.password-store`. The list does not show hidden files and stops at 8 folder levels.

| Option    | Type       | Default   | Description                                    |
| --------- | ---------- | --------- | ---------------------------------------------- |
| `prefix`  | `string`   | `";pass"` | Command prefix to invoke the passwords module. |
| `aliases` | `[string]` | `[]`      | More prefixes that invoke the passwords module. |

#### Example

```toml
[launcher.modules.pass]
prefix = ";pass"
```

### Emoji Module

Find an emoji by its name or by its shortcode: `thumbs up` and `+1` both find 👍. The names are in English. An emoji with that exact name is first, then an emoji with that exact shortcode: `car` finds 🚗 before 🤸, "person cartwheeling".

**Invoke with:** `;emoji`

`Enter` types the emoji into the window that had the focus before the launcher opened, and the clipboard does not change. `Shift+Enter` copies it. `Tab` lists the other skin tones, when the emoji has them.

The module types with `wtype`. If `wtype` is missing, if no window had the focus or if the focus moves to another window, nothing is typed: the shell copies the emoji and a notification says why.

The **Recent** section shows the 16 emoji that you used last, each with the skin tone that you chose. The shell keeps them in `state.toml`.

| Option    | Type       | Default    | Description                                |
| --------- | ---------- | ---------- | ------------------------------------------ |
| `prefix`  | `string`   | `";emoji"` | Command prefix to invoke the emoji module. |
| `aliases` | `[string]` | `[]`       | More prefixes that invoke the emoji module. |

#### Example

```toml
[launcher.modules.emoji]
prefix = ";emoji"
```

### Capture Module

Take a screenshot of a region, record a region or the screen, read the QR codes or the text in a region, or pick the colour of a pixel. The launcher closes, then you drag the region with the mouse, or click the pixel. `Escape` cancels.

**Invoke with:** `;cap`

| Option    | Type       | Default  | Description                                  |
| --------- | ---------- | -------- | -------------------------------------------- |
| `prefix`  | `string`   | `";cap"` | Command prefix to invoke the capture module. |
| `aliases` | `[string]` | `[]`     | More prefixes that invoke the capture module. |

A key bind can start each capture with no launcher. The same command cancels a capture that runs, and another one replaces it:

| Command | Result |
| --- | --- |
| `gpuishell --toggle screenshot` | Saves the region as `Screenshot_<date>_<time>.png` in the picture folder and copies the picture. A notification gives the file name for 5 seconds |
| `gpuishell --toggle scan-qr` | Reads the QR codes in the region and shows them in the launcher |
| `gpuishell --toggle read-text` | Copies the text in the region and shows it in the launcher |
| `gpuishell --toggle pick-color` | Copies the colour of the pixel, such as `#1E1E2E`, and shows it in the launcher |
| `gpuishell --toggle record-region` | Records the region and the sound of the computer, or stops the recording that runs |
| `gpuishell --toggle record-screen` | Records the screen that has the focus and the sound of the computer, or stops the recording that runs |

The picture folder is `XDG_PICTURES_DIR` of `user-dirs.dirs`, or `~/Pictures`. The module needs `slurp`, `grim` and `wl-copy`. If a tool or the folder is missing, the launcher opens and says which one.

A recording needs `wf-recorder`, and `slurp` for a region. The shell saves it as `Recording_<date>_<time>.mp4` in the video folder: `XDG_VIDEOS_DIR` of `user-dirs.dirs`, or `~/Videos`. A region stays on one screen. The sound is what the computer plays, not the microphone. The second action of "Record Region" and "Record Screen" records without sound.

One recording runs at a time, and the other captures work during it. A red chip with the time shows in the [Settings island](/gpui-shell/reference/bar/#settings-module). To stop the recording, click the chip, choose "Stop Recording" in the launcher, or use one of the two commands again. A notification gives the file name. Then "Last recording" in the launcher opens the video or copies its path.

"Pick Colour" gives the colour of one pixel. If the scale does not divide the size of the screen into whole numbers, such as 2560x1440 at 1.5, Niri and Mango round that size, and the colour at an edge can be a mix of two pixels.

"Text from Screen" also needs `tesseract`, which the Nix package does not include. It reads each language that has its data installed, for example `tesseract-data-eng` and `tesseract-data-fra` on Arch Linux. A read of more than a second shows a notification until it ends. It has 60 seconds: a full 4K screen of small text can take most of that. The text goes to the clipboard history, as each copy does.

After a scan, the launcher shows the full text of each code. Nothing opens or joins before you press `Enter`:

- **Link**: opens an `http` or `https` link of 600 characters or less, in plain ASCII. The **Host** fact shows where it goes. Any other link is text, which you can copy. Text from the screen that is one link opens in the same way.
- **Text**: copies the text as the page shows it. A control character that is not a new line or a tab becomes a space, because it can act when you paste it into a terminal. A character with no width, such as a zero-width space, is left out.
- **Wi-Fi network**: joins the network. A network that you saved before first uses its saved key. The key is masked on the page. A code with a field that the shell does not know can only be copied.
- **One-time password key**: copies the text. The key is masked on the page.

A copy of a Wi-Fi key or a one-time password key stays out of the clipboard history. It needs wl-clipboard 2.3 or later.

#### Example

```toml
[launcher.modules.capture]
prefix = ";cap"
```

### Commands Module

Control the system by name, from `;cmd` or from the universal search.

**Invoke with:** `;cmd`

| Command | Action |
| --- | --- |
| WiFi, Bluetooth, Do Not Disturb | Turns it on or off. The launcher stays open and shows the new state |
| Night Light, Keep Awake | Turns it on or off as the [tile](/gpui-shell/reference/control-center/#night-light-and-keep-awake) does. The launcher stays open and shows the new state, or why it failed |
| Mute | Mutes or unmutes the output |
| Notification Center, Control Center | Closes the launcher and opens the panel |
| Lock, Sleep, Log out, Reboot, Power off | Runs the command of `[control_center.power_actions]`. Log out, Reboot and Power off ask for a second press |

A command does not show when its service is `off`, when there is no Bluetooth adapter or when its power command is empty.

| Option    | Type       | Default  | Description                                   |
| --------- | ---------- | -------- | --------------------------------------------- |
| `prefix`  | `string`   | `";cmd"` | Command prefix to invoke the commands module. |
| `aliases` | `[string]` | `[]`     | More prefixes that invoke the commands module. |

#### Example

```toml
[launcher.modules.commands]
prefix = ";cmd"
```

### Config Module

Edit `config.toml` from the launcher. The root lists the config sections; `Enter` opens a section as rows grouped by topic. The inspector of a setting shows its preview, its key, value, default and file, and its values as rows: the options of a choice, on and off, or the settings of a section. Click a row to set it. In the index, `Enter` toggles a boolean, picks from a list, or turns the search line into the value for numbers and text. The bar's **Layout** entry opens a custom editor to reorder widgets, move them between slots, add or remove them.

The first entry, **Profile** (also under Bar), applies one of six profiles: Floating (the stock look), Blocky, Compact, Comfortable, Sharp and Calm. Each option shows its description, and the current one is marked; Custom means the tokens or bar keys differ from every profile. A profile writes to `theme.toml` at once only the tokens that differ from the defaults, and its bar keys as unsaved edits; see [Profiles](/gpui-shell/reference/theme/#profiles).

Edits apply immediately so you can preview them, and stay in memory until you save with `Ctrl+S` (or discard with `Ctrl+Shift+D`). Saving rewrites only the changed keys, so comments and formatting are preserved; a file that no longer parses is never written.

**Invoke with:** `;cfg`

| Option    | Type       | Default  | Description                                 |
| --------- | ---------- | -------- | ------------------------------------------- |
| `prefix`  | `string`   | `";cfg"` | Command prefix to invoke the config module. |
| `aliases` | `[string]` | `[]`     | More prefixes that invoke the config module. |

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
| `Tab`            |                        | Open or close the action menu in the inspector; type to filter it. After the item's actions it lists the inspector's related rows (e.g. `;theme` Appearance) |
| `Left` / `Right` |                        | Change the facet while the query is empty (`;theme`, `;clip`) |
| `Ctrl+1` to `Ctrl+9` |                    | Click an element of the [cards](/gpui-shell/reference/widgets/); hold `Ctrl` to see the numbers. AZERTY needs no `Shift` |
| `Escape`         |                        | Up one level: close the menu, clear the query, close the page, remove the scope, leave the `?` home, then close |

### Editing

| Key                | Ctrl Alternative       | Action              |
| ------------------ | ---------------------- | ------------------- |
| `Left`             | `Ctrl+H`              | Move cursor left (in a grid such as `;wall`, move the selection) |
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
| `Home` / `End`     |                        | Move to the start or end |
| `Delete`           |                        | Delete character forward |
| `Ctrl+Delete`      |                        | Delete word forward |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` |            | Copy, cut, paste    |
| `Ctrl+Z`           |                        | Undo                |
| `Ctrl+Shift+Z`     | `Ctrl+Y`              | Redo                |

`Alt` works in place of `Ctrl` for the word moves and deletes. The action
menu filter and the Wi-Fi password field edit with the same keys. A shortcut
that the current item lists beats these text keys, so `Alt+Left` skips to the
previous track in the media module; the launcher keys above still win, so
`Ctrl+D` pages down in `;clip`.
