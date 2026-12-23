---
title: Extensions
description: Add your own lists to the launcher with a program that prints JSON.
---

An extension adds a module to the [launcher](/gpui-shell/reference/launcher/). It is a folder with a manifest and a program. The program prints rows as JSON, and the launcher shows them behind a prefix, filters them, and runs their actions.

:::caution
An extension has all the rights of your user, like an `exec` line in the configuration of your compositor. Read its program before you add it. The shell never installs, downloads or updates an extension.
:::

## Folder

Put each extension in its own folder:

```
~/.config/gpuishell/extensions/projects/
├── extension.toml
└── projects.py
```

- With `XDG_CONFIG_HOME` set, the path is `$XDG_CONFIG_HOME/gpuishell/extensions/`.
- The name of the folder takes 1 to 32 of `a-z`, `0-9` and `-`, and does not start with `-`. The shell skips a folder that starts with a dot.
- The folder can be a symbolic link.
- The shell reads the first 32 folders, in the order of their names.
- The folder must be on a local disk. The shell reads it each time the launcher opens, and waits for it: a network mount that does not answer stops the whole shell.

The launcher looks for extensions each time it opens, so a new folder needs no restart. To turn an extension off, move its folder away.

## Manifest

`extension.toml` has these keys, and no other. Its size is 16 KiB at most.

```toml
schema = 1
name = "Projects"
exec = "projects.py"
prefix = ";proj"
icon = "git_branch"
refresh = 60
```

| Key | Required | Value |
| --- | --- | --- |
| `schema` | yes | `1` |
| `name` | yes | 1 to 40 characters |
| `exec` | yes, without `widget` | The path of an executable file inside the folder, with no `..`. It cannot be a link to a file outside the folder |
| `prefix` | yes, without `widget` | `;` and then 1 to 16 of `a-z`, `0-9` and `-` |
| `icon` | no | The name of an [icon of the shell](https://github.com/andre-brandao/gpui-shell/tree/main/crates/assets/icons), without `.svg`. The default is `layers` |
| `refresh` | no | The seconds that a list stays fresh. The default is `0`: the program runs each time you open the launcher and enter the module |
| `widget` | no | The path of a `.svelte` file inside the folder, with the same rules as `exec`. It adds a [card](/gpui-shell/reference/widgets/) to the home of the launcher, and does not need to be executable. With it, you can leave out `exec` and `prefix`, but not only one of them |

The shell refuses a prefix in two cases:

- A built-in module or an earlier extension has it, as its prefix or as an alias.
- It starts with the prefix of a built-in module that opens at once. For example, `;clipx` makes `;clip` wait for one more character.

`gpuishell --validate` checks each manifest and each prefix, and returns 1 on an error. In the launcher, a refused extension stays in the list of modules with its folder name, and shows the error.

## Program

The shell starts the program directly, with no shell and no argument. Its standard input is empty, and its working directory is the folder. It gets the environment of the shell.

It runs when you enter the module, and not while you type: the launcher filters the title, the subtitle and the keywords itself. No program starts while the launcher is closed. A list stays in memory until the shell stops. When you come back, the launcher shows the last list at once, and runs the program again if the list is older than `refresh`. `Ctrl+R` runs it again at any time.

## Output

The program prints one JSON object on its standard output, and ends with the exit code 0.

```json
{
  "items": [
    {
      "id": "owner/website",
      "title": "website",
      "subtitle": "owner/website",
      "icon": "globe",
      "keywords": "blog html",
      "meta": { "text": "main", "level": "warning" },
      "actions": [
        { "title": "Open in Zed", "run": ["zeditor", "/home/me/code/owner/website"] },
        { "title": "Copy Path", "copy": "/home/me/code/owner/website" },
        { "title": "Open Remote", "open": "https://example.com/owner/website" }
      ]
    }
  ]
}
```

| Key of a row | Required | Value |
| --- | --- | --- |
| `id` | yes | A text that no other row has. The selection follows it when the list changes |
| `title` | yes | The name of the row |
| `subtitle` | no | A second text after the title |
| `icon` | no | The name of an icon. The default is the icon of the extension |
| `keywords` | no | More words for the filter. The launcher does not show them |
| `meta` | no | The `text` at the end of the row, which shows 24 characters at most, and its `level`: `neutral`, `accent`, `success`, `warning`, `error` or `muted`. Each level but `neutral` adds a dot in its color |
| `actions` | no | 0 to 8 actions |

`Enter` runs the first action, `Shift+Enter` the second, and `Tab` lists them all. Each action has a `title` and exactly one of these keys:

| Key | Value | Effect |
| --- | --- | --- |
| `open` | A link that starts with `http://` or `https://`, in printable ASCII with no space | Opens the link with `xdg-open` |
| `copy` | A text, with no control character but newline and tab | Copies the text. It also goes to the clipboard history |
| `run` | A list of 1 to 64 strings: a program and its arguments. The program is a name on `PATH` or an absolute path | Starts the program and closes the launcher. The shell discards what it prints |

Leave a key out when it has no value. An unknown key is an error. An unknown `icon` or `level` is not: the row uses the default.

- **Print no secret.** The launcher shows the rows, and a copied text stays in the clipboard history.
- **Clean the names that come from others**, such as the name of a file or of a branch. A copied text can hold a newline, and a paste into a terminal can then run a command. A row shows a newline as a space, so you do not see it there.
- `run` uses no shell, so a space or a `;` in an argument is safe. Do not give text from outside, such as the name of a file, to `sh -c`.

## Limits

| Limit | Value | Past it |
| --- | --- | --- |
| Run time | 10 seconds | The shell ends the program and what it started |
| Output | 1 MiB | The shell ends the program and what it started |
| Rows | 1000 | The shell refuses the list |
| Shown text | 500 characters each | The shell cuts the text |
| `open`, `copy` and each string of `run` | 8 KiB | The shell refuses the list |

## Errors

The program can fail to start, end with another exit code, pass a limit, or print something else than the JSON above. Then the shell refuses the whole list, keeps the last good one, and shows the row `Could not update` above it. The row has the last line of the standard error, or the reason. Its actions are **Retry** and **Copy Error**. When you type a filter that has a match, the first match is selected, not the error.

If the program of a `run` action does not start, the launcher stays open and shows the row `Could not start`. It goes away with the next good list or with `Ctrl+R`.

The shell writes no output of the program to its log.

## Example: Projects

[`examples/extensions/projects`](https://github.com/andre-brandao/gpui-shell/tree/main/examples/extensions/projects) lists the git repositories under `~/code`, 3 folders deep, with their branch. It opens one in Zed or in kitty, copies its path, or opens its remote. It needs `python3`, and no network.

From a clone of the repository, link it into your configuration:

```bash
mkdir -p ~/.config/gpuishell/extensions
ln -s "$PWD/examples/extensions/projects" ~/.config/gpuishell/extensions/
```

It starts no git process, because the configuration of a repository can hold a command for git to run, and git reads some files of a repository with no limit. This has effects:

- It does not show if a repository has changes.
- The branch comes from `.git/HEAD`. The remote is the `url` of `origin` in `.git/config`. The example reads no `include` and no `insteadOf`. A `.git/config` that is a link or is longer than 64 KiB gives no **Open Remote**.
- A linked worktree has no **Open Remote**, because its remote is in the folder of another repository.

It removes the user and the password from the link of a remote. It skips each path with a character that is not printable, such as a newline or a no-break space, and each folder with a name of spaces only.

## Versions

`schema` covers the manifest, how the program starts, and the output. A new optional key keeps schema 1, and an older shell refuses it. A change of meaning gets a new number.
