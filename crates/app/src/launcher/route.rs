//! Which module owns the input, and what it searches for.

use super::page::ModuleMeta;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// Index into the registry.
    pub module: usize,
    /// The input with the module's prefix removed.
    pub query: String,
}

/// The longest matching prefix wins; a stray prefix character goes to help,
/// anything else to the default module.
pub fn route(input: &str, metas: &[ModuleMeta]) -> Route {
    let input = input.trim();
    let fallback = metas
        .iter()
        .position(|meta| meta.default)
        .or_else(|| help_index(metas))
        .unwrap_or(0);

    if input.is_empty() {
        return Route {
            module: fallback,
            query: String::new(),
        };
    }

    let best = metas
        .iter()
        .enumerate()
        .filter(|(_, meta)| !meta.prefix.is_empty() && input.starts_with(meta.prefix.as_ref()))
        .max_by_key(|(_, meta)| meta.prefix.len());
    if let Some((module, meta)) = best {
        return Route {
            module,
            query: input[meta.prefix.len()..].trim_start().to_string(),
        };
    }

    let first = input.chars().next();
    let looks_like_prefix = metas.iter().any(|meta| meta.prefix.chars().next() == first);
    if looks_like_prefix && let Some(help) = help_index(metas) {
        return Route {
            module: help,
            query: input.to_string(),
        };
    }

    Route {
        module: fallback,
        query: input.to_string(),
    }
}

/// The module a typed prefix scopes to, and the text after it. A prefix that
/// a longer one could still become waits, unless `force`: `;s` waits for
/// `;sys`, `;sa` scopes to `;s` with `a`.
pub fn scope(input: &str, metas: &[ModuleMeta], force: bool) -> Option<(usize, String)> {
    let input = input.trim_start();
    let (module, meta) = metas
        .iter()
        .enumerate()
        .filter(|(_, meta)| !meta.prefix.is_empty() && input.starts_with(meta.prefix.as_ref()))
        .max_by_key(|(_, meta)| meta.prefix.len())?;
    let ambiguous = metas
        .iter()
        .any(|other| other.prefix.len() > input.len() && other.prefix.starts_with(input));
    if ambiguous && !force {
        return None;
    }
    Some((module, input[meta.prefix.len()..].trim_start().to_string()))
}

fn help_index(metas: &[ModuleMeta]) -> Option<usize> {
    metas.iter().position(|meta| meta.id == "help")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::IconName;

    fn meta(id: &'static str, prefix: &'static str, default: bool) -> ModuleMeta {
        ModuleMeta {
            id,
            prefix: prefix.into(),
            name: id,
            icon: IconName::Layers,
            description: "",
            default,
            in_help: true,
        }
    }

    fn metas() -> Vec<ModuleMeta> {
        vec![
            meta("apps", "@", true),
            meta("services", ";s", false),
            meta("wallpaper", ";wp", false),
            meta("help", "?", false),
        ]
    }

    #[test]
    fn plain_text_goes_to_the_default_module() {
        assert_eq!(
            route("fire", &metas()),
            Route {
                module: 0,
                query: "fire".into()
            }
        );
    }

    #[test]
    fn longest_prefix_wins() {
        assert_eq!(
            route(";wp  forest", &metas()),
            Route {
                module: 2,
                query: "forest".into()
            }
        );
        assert_eq!(route(";s", &metas()).module, 1);
    }

    #[test]
    fn an_unknown_prefix_opens_help_with_the_whole_input() {
        assert_eq!(
            route(";x", &metas()),
            Route {
                module: 3,
                query: ";x".into()
            }
        );
    }

    #[test]
    fn a_prefix_scopes_once_no_longer_prefix_can_follow() {
        let metas = vec![
            meta("services", ";s", false),
            meta("sysinfo", ";sys", false),
            meta("web", "!", false),
        ];
        assert_eq!(scope(";s", &metas, false), None);
        assert_eq!(scope(";sy", &metas, false), None);
        assert_eq!(scope(";sys", &metas, false), Some((1, String::new())));
        assert_eq!(scope(";sa", &metas, false), Some((0, "a".into())));
        assert_eq!(
            scope("!rust  lifetimes", &metas, false),
            Some((2, "rust  lifetimes".into()))
        );
        assert_eq!(scope(";s", &metas, true), Some((0, String::new())));
        assert_eq!(scope("fire", &metas, true), None);
    }

    #[test]
    fn empty_input_without_a_default_falls_back_to_help() {
        let metas: Vec<_> = metas().into_iter().filter(|m| !m.default).collect();
        assert_eq!(route("", &metas).module, 2);
    }
}
