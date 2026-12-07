use std::path::{Path, PathBuf};

use anyhow::Context;

use ui::{StoredTheme, Theme};

use crate::config::persistence::{config_dir, parse_toml, write_toml};

pub fn theme_path() -> anyhow::Result<PathBuf> {
    Ok(config_dir()?.join("theme.toml"))
}

/// Read `theme.toml`. A theme we can't parse is reported, not repaired:
/// hot reload fires on every save, so writing the defaults back here would
/// destroy a file caught mid-edit.
pub fn load_theme() -> anyhow::Result<Theme> {
    Ok(parse_toml::<StoredTheme>(&theme_path()?)?
        .map_or_else(Theme::default, StoredTheme::into_theme))
}

/// Write `theme` to `theme.toml`, unless the file there does not parse: a
/// hand edit in progress is never overwritten.
pub fn save_theme(theme: &Theme) -> anyhow::Result<()> {
    save_theme_at(&theme_path()?, theme)
}

fn save_theme_at(path: &Path, theme: &Theme) -> anyhow::Result<()> {
    parse_toml::<StoredTheme>(path).context("theme.toml does not parse, not written")?;
    write_toml(path, &StoredTheme::from_theme(theme))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_file_that_does_not_parse_is_never_written() {
        let dir = std::env::temp_dir().join(format!("gpuishell-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("theme.toml");
        std::fs::write(&path, "name = \"half-typed").unwrap();
        assert!(save_theme_at(&path, &Theme::default()).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "name = \"half-typed"
        );

        std::fs::remove_file(&path).unwrap();
        save_theme_at(&path, &Theme::default()).unwrap();
        assert!(parse_toml::<StoredTheme>(&path).unwrap().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
