//! The `[tokens]` export: a file next to the shell's config, never
//! `theme.toml`, and the clipboard.

use std::path::PathBuf;

use gpui::{App, ClipboardItem};
use ui::ActiveTheme;

const HEADER: &str = "# Token workbench export: the full value set.\n\
                      # Only [tokens]: paste its tables into theme.toml, keeping the rest.\n\n";

/// `$XDG_CONFIG_HOME/gpuishell/workbench-tokens.toml`, or under `~/.config`.
pub fn path() -> PathBuf {
    // The XDG spec says to ignore a relative path.
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    config.join("gpuishell").join("workbench-tokens.toml")
}

/// Writes the live tokens to [`path`] and the clipboard.
pub fn export(cx: &mut App) -> anyhow::Result<PathBuf> {
    let text = format!("{HEADER}{}", cx.theme().tokens().to_toml());
    let path = path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, &text)?;
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    Ok(path)
}
