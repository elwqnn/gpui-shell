use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow};
use serde::de::DeserializeOwned;
use services::FileWatcher;

use super::Config;

/// Directory holding every file the shell reads or writes.
pub(super) fn config_dir() -> anyhow::Result<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(xdg).join("gpuishell"));
    }

    if let Some(home) = std::env::var_os("HOME") {
        return Ok(PathBuf::from(home).join(".config").join("gpuishell"));
    }

    Err(anyhow!(
        "Unable to determine config path (XDG_CONFIG_HOME/HOME not set)"
    ))
}

pub fn config_path() -> anyhow::Result<PathBuf> {
    Ok(config_dir()?.join("config.toml"))
}

/// Each folder in it is an extension of the launcher.
pub fn extensions_dir() -> anyhow::Result<PathBuf> {
    Ok(config_dir()?.join("extensions"))
}

/// The first `config.toml`. It sets no key, so the defaults of a later version
/// still arrive. `;cfg` adds tables after the last live one and before the
/// comments under it: `[bar]` holds the header up, each example has its table.
const FIRST_RUN: &str = r#"# GPUi Shell configuration.
#
# A key that is not set here keeps its default, also when an update changes
# that default. The shell reloads this file on each save. The launcher edits
# it with `;cfg`. All keys are in the reference:
# https://andre-brandao.github.io/gpui-shell/reference/configuration/
#
# Sizes, colors and fonts are in theme.toml.

[bar]

# Examples:

# [dock]
# enabled = false

# [control_center.power_actions]
# lock = "hyprlock"
"#;

/// Load `config.toml`, writing [`FIRST_RUN`] when there is none yet. Startup
/// only: on a reload an absent file is a save in flight, see [`load`].
pub fn load_or_create() -> anyhow::Result<Config> {
    let path = config_path()?;
    match parse_toml_with(&path, Config::parse)? {
        Some(config) => Ok(config),
        None => {
            write_atomic(&path, FIRST_RUN)?;
            Ok(Config::default())
        }
    }
}

/// Load `config.toml`. An absent file is an error, not the defaults: editors
/// that save by rename leave it missing for a moment, and applying the
/// defaults then would silently move the bar and drop every setting.
pub fn load() -> anyhow::Result<Config> {
    let path = config_path()?;
    parse_toml_with(&path, Config::parse)?
        .ok_or_else(|| anyhow!("{} does not exist", path.display()))
}

/// Read and parse a TOML file. `Ok(None)` when it isn't there, so every caller
/// decides for itself what an absent file means.
pub(super) fn parse_toml<T: DeserializeOwned>(path: &Path) -> anyhow::Result<Option<T>> {
    parse_toml_with(path, |text| toml::from_str(text))
}

/// [`parse_toml`] through `parse`.
pub(super) fn parse_toml_with<T>(
    path: &Path,
    parse: impl FnOnce(&str) -> Result<T, toml::de::Error>,
) -> anyhow::Result<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }

    let raw =
        fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?;
    let parsed = parse(&raw).with_context(|| format!("Failed to parse {}", path.display()))?;
    FileWatcher::read(path, &raw);
    Ok(Some(parsed))
}

/// Write `text` to `path` through a sibling temp file and a rename, so the
/// file is never absent: [`load`] treats a missing file as an error and the
/// watcher's reload would otherwise race the write. Creates the config
/// directory if needed.
pub(super) fn write_atomic(path: &Path, text: &str) -> anyhow::Result<()> {
    // Write through a symlink (stow, home-manager), not over it. A file that
    // does not exist yet does not resolve and is written where it is.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("Invalid path has no parent directory: {}", path.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create directory: {}", parent.display()))?;

    // Recorded before the rename, so the watcher never sees the file first.
    FileWatcher::writing(path, text);
    let tmp = path.with_extension("toml.tmp");
    // The new file takes the old one's mode, so a private file stays private.
    let old = fs::metadata(path).ok().map(|meta| meta.permissions());
    let result = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(old.as_ref().map_or(0o666, |old| old.mode() & 0o7777))
        .open(&tmp)
        .and_then(|mut file| {
            // Past the umask, and over a tmp file left by a crash.
            if let Some(old) = old {
                file.set_permissions(old)?;
            }
            file.write_all(text.as_bytes())
        })
        .with_context(|| format!("Failed to write file: {}", tmp.display()))
        .and_then(|()| {
            fs::rename(&tmp, path).with_context(|| {
                format!("Failed to move {} over {}", tmp.display(), path.display())
            })
        });
    if result.is_err() {
        FileWatcher::forget(path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gpuishell-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entries(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// The keys `table` sets, tables aside.
    fn keys(table: &toml::Table) -> Vec<&str> {
        table
            .iter()
            .flat_map(|(key, value)| match value {
                toml::Value::Table(table) => keys(table),
                _ => vec![key.as_str()],
            })
            .collect()
    }

    #[test]
    fn the_first_config_holds_no_default() {
        let table: toml::Table = toml::from_str(FIRST_RUN).unwrap();
        assert_eq!(keys(&table), [""; 0]);
        let encode = |config: &Config| toml::to_string(config).unwrap();
        let config = Config::parse(FIRST_RUN).unwrap();
        assert_eq!(encode(&config), encode(&Config::default()));
    }

    /// Each example is a real key once its lines lose the `# `.
    #[test]
    fn the_examples_of_the_first_config_work() {
        let text: String = FIRST_RUN
            .lines()
            .map(|line| match line.strip_prefix("# ") {
                Some(example) if example.contains(['[', '=']) => format!("{example}\n"),
                _ => format!("{line}\n"),
            })
            .collect();
        let config = Config::parse(&text).unwrap();
        assert!(!config.dock.enabled);
        assert_eq!(config.control_center.power_actions.lock, "hyprlock");
    }

    #[test]
    fn a_symlinked_file_stays_a_symlink() {
        let dir = scratch("symlink");
        let (links, dotfiles) = (dir.join("config"), dir.join("dotfiles"));
        fs::create_dir_all(&links).unwrap();
        fs::create_dir_all(&dotfiles).unwrap();
        let (link, target) = (links.join("config.toml"), dotfiles.join("config.toml"));
        fs::write(&target, "old = 1").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();

        write_atomic(&link, "new = 2").unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "new = 2");
        assert_eq!(entries(&links), ["config.toml"]);
        assert_eq!(entries(&dotfiles), ["config.toml"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_private_file_stays_private() {
        let dir = scratch("mode");
        let path = dir.join("config.toml");
        fs::write(&path, "old = 1").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        write_atomic(&path, "new = 2").unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_to_string(&path).unwrap(), "new = 2");
        assert_eq!(entries(&dir), ["config.toml"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_created_plain() {
        let dir = scratch("missing");
        let path = dir.join("nested").join("state.toml");

        write_atomic(&path, "a = 1").unwrap();

        assert!(fs::symlink_metadata(&path).unwrap().is_file());
        assert_eq!(fs::read_to_string(&path).unwrap(), "a = 1");
        assert_eq!(entries(&dir.join("nested")), ["state.toml"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
