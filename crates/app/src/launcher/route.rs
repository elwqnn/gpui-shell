//! Which module a typed prefix scopes to.

use super::page::ModuleMeta;

/// `;s` waits while `;sys` can still follow, unless `force`.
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

/// The modules an unscoped input can still become by typing on: `;s` is
/// Services or System Info.
pub fn waiting(input: &str, metas: &[ModuleMeta]) -> Vec<usize> {
    let input = input.trim();
    if input.is_empty() {
        return Vec::new();
    }
    metas
        .iter()
        .enumerate()
        .filter(|(_, meta)| meta.prefix.starts_with(input))
        .map(|(ix, _)| ix)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::IconName;

    fn meta(id: &'static str, prefix: &'static str) -> ModuleMeta {
        ModuleMeta {
            id,
            prefix: prefix.into(),
            name: id,
            icon: IconName::Layers,
            description: "",
        }
    }

    fn metas() -> Vec<ModuleMeta> {
        vec![
            meta("services", ";s"),
            meta("sysinfo", ";sys"),
            meta("web", "!"),
        ]
    }

    #[test]
    fn a_prefix_scopes_once_no_longer_prefix_can_follow() {
        let metas = metas();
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
    fn a_waiting_prefix_lists_the_modules_it_can_become() {
        let metas = metas();
        assert_eq!(waiting(";s", &metas), [0, 1]);
        assert_eq!(waiting(";sy", &metas), [1]);
        assert_eq!(waiting(";", &metas), [0, 1]);
        assert!(waiting(";x", &metas).is_empty());
        assert!(waiting("fire", &metas).is_empty());
        assert!(waiting("", &metas).is_empty());
    }
}
