//! Which module a typed prefix scopes to.

use super::page::ModuleMeta;

/// `;s` waits while `;svc` or `;sys` can still follow, unless `force`.
pub fn scope(input: &str, metas: &[ModuleMeta], force: bool) -> Option<(usize, String)> {
    let input = input.trim_start();
    let (module, prefix) = metas
        .iter()
        .enumerate()
        .flat_map(|(ix, meta)| meta.prefixes().map(move |prefix| (ix, prefix)))
        .filter(|(_, prefix)| input.starts_with(prefix))
        .max_by_key(|(_, prefix)| prefix.len())?;
    let ambiguous = metas
        .iter()
        .flat_map(ModuleMeta::prefixes)
        .any(|other| other.len() > input.len() && other.starts_with(input));
    if ambiguous && !force {
        return None;
    }
    Some((module, input[prefix.len()..].trim_start().to_string()))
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
        .filter(|(_, meta)| meta.prefixes().any(|prefix| prefix.starts_with(input)))
        .map(|(ix, _)| ix)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::IconName;

    fn meta(id: &str, prefix: &str, aliases: &[&str]) -> ModuleMeta {
        ModuleMeta {
            id: id.to_string().into(),
            prefix: prefix.to_string().into(),
            aliases: aliases.iter().map(|alias| alias.to_string()).collect(),
            name: id.to_string().into(),
            icon: IconName::Layers,
            description: "".into(),
            build: |_, _| unreachable!(),
            preview: None,
        }
    }

    fn metas() -> Vec<ModuleMeta> {
        vec![
            meta("services", ";svc", &[";s"]),
            meta("sysinfo", ";sys", &[]),
            meta("web", "!", &[]),
            meta("workspaces", ";win", &[";ws"]),
            meta("wallpaper", ";wall", &[";w"]),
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
    fn an_alias_scopes_like_the_prefix() {
        let metas = metas();
        assert_eq!(scope(";svc", &metas, false), Some((0, String::new())));
        assert_eq!(scope(";ws 3", &metas, false), Some((3, "3".into())));
        assert_eq!(scope(";win", &metas, false), Some((3, String::new())));
    }

    #[test]
    fn the_longest_of_prefixes_and_aliases_wins() {
        let metas = metas();
        // `;w` is an alias of wallpaper, `;ws` an alias of workspaces.
        assert_eq!(scope(";ws", &metas, false), Some((3, String::new())));
        assert_eq!(scope(";wx", &metas, false), Some((4, "x".into())));
        assert_eq!(scope(";w", &metas, true), Some((4, String::new())));
    }

    #[test]
    fn an_ambiguous_alias_waits() {
        let metas = metas();
        assert_eq!(scope(";w", &metas, false), None);
        assert_eq!(scope(";sv", &metas, false), None);
        assert_eq!(waiting(";w", &metas), [3, 4]);
    }

    #[test]
    fn a_waiting_prefix_lists_the_modules_it_can_become() {
        let metas = metas();
        assert_eq!(waiting(";s", &metas), [0, 1]);
        assert_eq!(waiting(";sy", &metas), [1]);
        assert_eq!(waiting(";sv", &metas), [0]);
        assert_eq!(waiting(";", &metas), [0, 1, 3, 4]);
        assert!(waiting(";x", &metas).is_empty());
        assert!(waiting("fire", &metas).is_empty());
        assert!(waiting("", &metas).is_empty());
    }
}
