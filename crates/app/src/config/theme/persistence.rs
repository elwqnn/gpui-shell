use std::path::{Path, PathBuf};

use anyhow::Context;
use toml_edit::{DocumentMut, Item, Table, Value};
use ui::{StoredTheme, Theme};

use crate::config::persistence::{config_dir, parse_toml, write_atomic};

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

/// Only the keys whose value changed are rewritten, so comments and layout
/// of the rest survive; a key the theme no longer holds is dropped.
fn save_theme_at(path: &Path, theme: &Theme) -> anyhow::Result<()> {
    let new = toml::to_string_pretty(&StoredTheme::from_theme(theme))?;
    let text = match std::fs::read_to_string(path) {
        Ok(old) => {
            toml::from_str::<StoredTheme>(&old)
                .context("theme.toml does not parse, not written")?;
            let mut doc: DocumentMut = old.parse()?;
            sync(doc.as_table_mut(), new.parse::<DocumentMut>()?.as_table());
            doc.to_string()
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => new,
        Err(err) => return Err(err).context("theme.toml could not be read, not written"),
    };
    toml::from_str::<StoredTheme>(&text).context("theme.toml would not parse, not written")?;
    write_atomic(path, &text)
}

/// Make `old` hold `new`'s keys and values, keeping what is unchanged as written.
/// Not `config::store::rewrite`: its edits are static schema paths, and a
/// profile drops whole tables, so the theme needs this tree walk either way.
fn sync(old: &mut Table, new: &Table) {
    old.retain(|key, _| new.contains_key(key));
    for (key, item) in new.iter() {
        let kept = match (old.get_mut(key), item) {
            (Some(Item::Table(old)), Item::Table(new)) => {
                sync(old, new);
                true
            }
            (Some(Item::Value(old)), Item::Value(new)) => {
                if !same(old, new) {
                    let decor = old.decor().clone();
                    *old = new.clone();
                    *old.decor_mut() = decor;
                }
                true
            }
            _ => false,
        };
        if !kept {
            let mut item = item.clone();
            if let Item::Table(table) = &mut item {
                unplace(table);
            }
            old.insert(key, item);
        }
    }
}

/// Numbers by value, or a hand `13` would be rewritten as `13.0`; the rest as written.
fn same(a: &Value, b: &Value) -> bool {
    let number = |v: &Value| {
        v.as_float()
            .or(v.as_integer().map(|i| i as f64))
            .map(|n| n as f32)
    };
    match (number(a), number(b)) {
        (Some(a), Some(b)) => a == b,
        _ => {
            let bare = |v: &Value| {
                let mut v = v.clone();
                v.decor_mut().clear();
                v.to_string()
            };
            bare(a) == bare(b)
        }
    }
}

/// Drop the positions a table had in the document it came from, so it
/// renders after its neighbours here.
fn unplace(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        if let Item::Table(table) = item {
            unplace(table);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::Token;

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

    /// A file a profile filled with every key still loads; the next profile
    /// writes only what differs from the defaults, and a hand comment on a
    /// key it changes survives.
    #[test]
    fn a_profile_over_a_full_file_writes_the_diff_only() {
        let dir = std::env::temp_dir().join(format!("gpuishell-diff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("theme.toml");
        let profile = |name| ui::profiles().iter().find(|p| p.name == name).unwrap();

        let mut theme = Theme::default();
        theme.set_token_file((profile("Blocky").tokens)().fill());
        let full = toml::to_string_pretty(&StoredTheme::from_theme(&theme)).unwrap();
        let full =
            format!("# mine\n{full}").replacen("base_size = 13.0", "base_size = 13.0 # by hand", 1);
        std::fs::write(&path, &full).unwrap();
        assert!(parse_toml::<StoredTheme>(&path).unwrap().is_some());

        let compact = (profile("Compact").tokens)();
        theme.set_token_file(compact.to_partial());
        save_theme_at(&path, &theme).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let stored: StoredTheme = toml::from_str(&text).unwrap();
        assert_eq!(stored.tokens, compact.to_partial());
        assert!(text.starts_with("# mine\nname = "), "{text}");
        assert!(text.contains("base_size = 12.0 # by hand"), "{text}");

        save_theme_at(&path, &theme).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
