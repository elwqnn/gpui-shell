//! The `[tokens]` export: a file next to the shell's config, never
//! `theme.toml`, and the clipboard.

use std::path::PathBuf;

use gpui::{App, ClipboardItem};
use ui::ActiveTheme;

const HEADER: &str = "# Token workbench export: the full value set.\n\
                      # Only [tokens]: paste its tables into theme.toml, keeping the rest.\n\n";

/// `$XDG_CONFIG_HOME/gpuishell/workbench-tokens.toml`, or under `~/.config`.
pub fn path() -> Option<PathBuf> {
    // The XDG spec says to ignore a relative path; a relative HOME is no better.
    let absolute = |var| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
    };
    let config = absolute("XDG_CONFIG_HOME").or_else(|| Some(absolute("HOME")?.join(".config")))?;
    Some(config.join("gpuishell").join("workbench-tokens.toml"))
}

/// Writes the live tokens to [`path`] and the clipboard.
pub fn export(cx: &mut App) -> anyhow::Result<PathBuf> {
    let text = format!("{HEADER}{}", cx.theme().tokens().to_toml());
    let path =
        path().ok_or_else(|| anyhow::anyhow!("neither XDG_CONFIG_HOME nor HOME is absolute"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, &text)?;
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    Ok(path)
}
