//! Shell module: run the typed command in a terminal or in the background.

mod config;
pub use config::ShellConfig;

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::time::SystemTime;

use gpui::{App, AppContext, Context, Global};
use ui::{IconName, format};

use crate::config::ActiveConfig;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page, Search};

const GLYPH: IconName = IconName::GlyphCorner;
const HISTORY: usize = 30;

/// Tried in order when no terminal is configured, or the configured one is
/// missing.
const TERMINALS: &[(&str, &[&str])] = &[
    ("ghostty", &["-e", "sh", "-c"]),
    ("kitty", &["--", "sh", "-c"]),
    ("alacritty", &["-e", "sh", "-c"]),
    ("wezterm", &["start", "--", "sh", "-c"]),
    ("foot", &["sh", "-c"]),
    ("gnome-terminal", &["--", "sh", "-c"]),
    ("konsole", &["-e", "sh", "-c"]),
    ("xfce4-terminal", &["-e", "sh", "-c"]),
    ("xterm", &["-e", "sh", "-c"]),
    ("x-terminal-emulator", &["-e", "sh", "-c"]),
];

impl Module for ShellModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "shell",
        name: "Shell",
        icon: GLYPH,
        description: "Run shell commands in terminal",
        prefix: "$",
        aliases: &[],
        fallback: true,
        search: Some(Search {
            position: 6,
            rows: 1,
        }),
        build: |meta, cx| {
            let config = &cx.config().launcher.modules.shell;
            let module = ShellModule {
                terminal: config.terminal.clone(),
                prefix: meta.prefix.to_string(),
            };
            Page::new(cx.new(|_| module))
        },
        preview: None,
        keys: |c| (&c.shell.prefix, &c.shell.aliases),
        settings: |d| Field::nested(d.id, d.name, |c| &c.shell, |c| &mut c.shell),
    };
}

#[derive(Default)]
struct History(services::Recent<(String, SystemTime), HISTORY>);

impl Global for History {}

fn remember(command: &str, cx: &mut App) {
    cx.default_global::<History>()
        .0
        .push_by((command.to_string(), SystemTime::now()), |old, new| {
            old.0 == new.0
        });
}

pub struct ShellModule {
    terminal: String,
    prefix: String,
}

impl ShellModule {
    fn terminal_name(&self) -> String {
        if self.terminal.is_empty() {
            "your terminal".into()
        } else {
            self.terminal.clone()
        }
    }

    fn run(&self, command: &str) -> Action {
        let (command, terminal) = (command.to_string(), self.terminal.clone());
        Action::new("Run", move |_, cx| {
            remember(&command, cx);
            run_in_terminal(command.clone(), terminal.clone());
            Outcome::Close
        })
        .icon(IconName::Terminal)
    }

    fn actions(&self, command: &str) -> ActionPanel {
        let in_background = command.to_string();
        ActionPanel::new()
            .action(self.run(command))
            .action(
                Action::new("Run in Background", move |_, cx| {
                    remember(&in_background, cx);
                    crate::state::launch(services::Target::Command(in_background.clone()), cx);
                    Outcome::Close
                })
                .icon(IconName::Play),
            )
            .action(Action::copy(command.to_string()).title("Copy Command"))
    }

    fn inspector(&self, command: &str, history: &[(String, SystemTime)]) -> Inspector {
        let last = history
            .iter()
            .find(|(seen, _)| seen == command)
            .map(|(_, at)| *at);
        let first_word = command.split_whitespace().next().unwrap_or_default();
        let similar = history.iter().filter(|(seen, _)| {
            seen != command && seen.split_whitespace().next() == Some(first_word)
        });
        let subtitle = match last {
            Some(at) => format!(
                "Runs in {}. Last run {}.",
                self.terminal_name(),
                format::relative_ago(at)
            ),
            None => format!("Runs in {}.", self.terminal_name()),
        };
        Inspector::new(command.to_string())
            .hero(Hero::Code {
                command: Some(command.to_string().into()),
                lines: Vec::new(),
            })
            .subtitle(subtitle)
            .fact("Terminal", self.terminal_name())
            .fact("Directory", "~")
            .fact("Shell", "sh -c")
            .fact(
                "Last run",
                last.map_or_else(|| "never".to_string(), format::relative_ago),
            )
            .related(Related::new("Similar").rows(similar.map(|(seen, at)| {
                RelatedRow::new(seen.clone())
                    .lead(Lead::glyph(GLYPH))
                    .meta(Meta::since(*at))
                    .action(self.run(seen))
            })))
    }
}

impl LauncherPage for ShellModule {
    fn search(&mut self, query: &str, cx: &mut Context<Self>) -> Option<Section> {
        let command = query.trim();
        let history = cx
            .try_global::<History>()
            .map(|history| history.0.clone())
            .unwrap_or_default();
        Some(
            Section::new("Fallbacks").exact().item(
                Item::new("fallback:shell", format!("Run “{command}” in Shell"))
                    .icon(Lead::glyph(GLYPH))
                    .meta(Meta::text(self.prefix.clone()))
                    .actions(self.actions(command))
                    .inspector(self.inspector(command, &history)),
            ),
        )
    }

    fn content(&mut self, query: &str, cx: &mut Context<Self>) -> Content {
        let history = cx
            .try_global::<History>()
            .map(|history| history.0.clone())
            .unwrap_or_default();
        let mut list = List::new()
            .filtering(false)
            .placeholder("Type a command…")
            .count(format!("{} in history", history.len()))
            .empty(EmptyView::new("Type a command to run").description("e.g. htop or cargo build"));
        let command = query.trim().to_string();
        if !command.is_empty() {
            list = list.section(
                Section::new("Run").item(
                    Item::new("run", command.clone())
                        .icon(Lead::glyph(GLYPH))
                        .actions(self.actions(&command))
                        .inspector(self.inspector(&command, &history)),
                ),
            );
        }
        let matching = history
            .iter()
            .filter(|(seen, _)| command.is_empty() || seen.contains(command.as_str()));
        list.section(Section::new("History").items(matching.map(|(seen, at)| {
            Item::recent(
                format!("history:{seen}"),
                seen.clone(),
                Lead::glyph(GLYPH),
                Some(*at),
            )
            .actions(self.actions(seen))
            .inspector(self.inspector(seen, &history))
        })))
    }
}

/// Keeps the terminal open after the command exits so its output stays.
fn run_in_terminal(command: String, preferred: String) {
    let script = format!("{command}; echo ''; echo 'Press Enter to close...'; read");
    if !start_terminal(script.as_ref(), &preferred) {
        tracing::warn!("No terminal found to run `{command}`");
    }
}

/// Open a terminal with a shell in `dir`.
pub(crate) fn open_terminal_in(dir: &Path, cx: &App) {
    let preferred = &cx.config().launcher.modules.shell.terminal;
    if !start_terminal(&shell_in(dir), preferred) {
        tracing::warn!("No terminal found to open a folder");
    }
}

fn shell_in(dir: &Path) -> OsString {
    let mut script = OsString::from("cd -- ");
    script.push(services::process::sh_quoted(dir));
    script.push(r#" && exec "${SHELL:-sh}""#);
    script
}

/// Run `script` in the first terminal that starts.
fn start_terminal(script: &OsStr, preferred: &str) -> bool {
    let preferred = (!preferred.is_empty()).then_some((preferred, ["-e", "sh", "-c"].as_slice()));
    for (terminal, args) in preferred.into_iter().chain(TERMINALS.iter().copied()) {
        let args: Vec<&OsStr> = args.iter().map(OsStr::new).chain([script]).collect();
        if services::process::spawn(terminal, &args).is_ok() {
            return true;
        }
        tracing::debug!("Terminal '{terminal}' not available, trying the next");
    }
    services::jobs::report("Terminal");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_starts_in_a_folder_with_any_name() {
        let root = std::env::temp_dir().join(format!("gpuishell-shell-{}", std::process::id()));
        let dir = root.join("-a 'b' \"$(id)\"\n;c");
        std::fs::create_dir_all(&dir).unwrap();
        let output = std::process::Command::new("sh")
            .env("SHELL", "pwd")
            .arg("-c")
            .arg(shell_in(&dir))
            .output()
            .unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        let shown = String::from_utf8(output.stdout).unwrap();
        assert_eq!(shown.strip_suffix('\n'), dir.to_str());
    }
}
