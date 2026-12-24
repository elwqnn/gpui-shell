//! The reference docs and the launcher story list what the registries hold;
//! these keep them in step.

use crate::bar::modules::widgets;
use crate::ipc::Toggle;
use crate::launcher::cards::{CardKind, REGISTRY as CARDS};
use crate::launcher::modules::REGISTRY;
use crate::state::{SERVICES, service_names};

const LAUNCHER: &str = include_str!("../../../docs/src/content/docs/reference/launcher.md");

/// The rows of the markdown table whose header starts with `header`.
fn table<'a>(doc: &'a str, header: &str) -> Vec<Vec<&'a str>> {
    doc.lines()
        .skip_while(|line| !line.starts_with(header))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect()
}

fn ticked(names: &[&str]) -> String {
    names
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[test]
fn the_launcher_table_lists_every_module() {
    let documented: Vec<_> = table(LAUNCHER, "| Module | Prefix")
        .iter()
        .map(|row| (row[0].to_string(), row[1].to_string(), row[2].to_string()))
        .collect();
    let registered: Vec<_> = REGISTRY
        .iter()
        .map(|d| {
            (
                d.name.to_string(),
                format!("`{}`", d.prefix),
                ticked(d.aliases),
            )
        })
        .collect();
    assert_eq!(documented, registered);
}

#[test]
fn the_command_line_lists_every_toggle() {
    let doc = include_str!("../../../docs/src/content/docs/reference/configuration.md");
    for name in Toggle::names().split(", ") {
        assert!(doc.contains(&format!("`{name}`")), "{name}");
    }
}

#[test]
fn the_launcher_table_lists_every_card() {
    let documented = table(LAUNCHER, "| Card ");
    let registered: Vec<_> = CARDS
        .iter()
        .map(|CardKind { meta, .. }| {
            vec![
                meta.name.to_string(),
                ticked(&[meta.id]),
                meta.description.to_string(),
            ]
        })
        .collect();
    assert_eq!(documented, registered);
}

#[test]
fn the_launcher_story_lists_every_module() {
    let story = include_str!("../../story/src/stories/launcher_states.rs");
    let shown: Vec<&str> = story
        .lines()
        .skip_while(|line| *line != "fn modules() -> Vec<Line> {")
        .skip(2)
        .take_while(|line| *line != "    ]")
        .map(str::trim)
        .collect();
    let registered: Vec<String> = REGISTRY
        .iter()
        .map(|d| format!("(IconName::{:?}, {:?}, {:?}),", d.icon, d.name, d.prefix))
        .collect();
    assert_eq!(shown, registered);

    let count = REGISTRY.len();
    for (text, times) in [
        (format!("Line::Header(\"Modules\", \"{count}\")"), 2),
        (format!("\"{count} modules\""), 1),
        // The home shows five recent apps too.
        (format!("\"{} items\"", count + 5), 1),
    ] {
        assert_eq!(story.matches(&text).count(), times, "{text}");
    }
}

#[test]
fn the_bar_table_lists_every_widget() {
    let doc = include_str!("../../../docs/src/content/docs/reference/bar.md");
    let mut documented: Vec<_> = table(doc, "| Name ")
        .iter()
        .map(|row| (row[0].to_string(), row[1].to_string()))
        .collect();
    let mut registered: Vec<_> = widgets()
        .map(|meta| (format!("`{}`", meta.name), ticked(meta.aliases)))
        .collect();
    documented.sort();
    registered.sort();
    assert_eq!(documented, registered);
}

/// The compositor always runs, so the docs leave it out.
#[test]
fn the_configuration_lists_every_service_key() {
    let doc = include_str!("../../../docs/src/content/docs/reference/configuration.md");
    let start = doc.find("System Info):").expect("the key list");
    let end = start + doc[start..].find("The compositor").expect("its end");
    let documented: Vec<&str> = doc[start..end].split('`').skip(1).step_by(2).collect();
    let registered: Vec<&str> = SERVICES
        .iter()
        .map(|d| d.id)
        .filter(|id| *id != "compositor")
        .collect();
    assert_eq!(documented, registered);
}

#[test]
fn the_services_module_names_every_service() {
    let start = LAUNCHER.find("all system services (").expect("the list") + 21;
    let end = start + LAUNCHER[start..].find(')').expect("its end");
    let documented: Vec<&str> = LAUNCHER[start..end]
        .split(", ")
        .map(|name| name.trim_start_matches("and "))
        .collect();
    let mut registered = service_names();
    registered.push("Compositor");
    assert_eq!(documented, registered);
}
