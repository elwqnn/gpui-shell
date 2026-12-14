//! Shell module: run the typed command in a terminal or in the background.

pub mod config;

use std::collections::VecDeque;
use std::process::Command;
use std::time::SystemTime;

use gpui::{App, Context, Global};
use ui::{IconName, format};

use self::config::ShellConfig;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};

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

pub fn descriptor(config: &ShellConfig) -> ModuleDescriptor {
    let terminal = config.terminal.clone();
    let prefix = config.prefix.clone();
    ModuleDescriptor::new(
        ModuleMeta {
            id: "shell",
            prefix: config.prefix.clone().into(),
            aliases: config.aliases.clone(),
            name: "Shell",
            icon: GLYPH,
            description: "Run shell commands in terminal",
        },
        move |_| ShellModule {
            terminal: terminal.clone(),
            prefix: prefix.clone(),
        },
    )
}

#[derive(Default)]
struct History(VecDeque<(String, SystemTime)>);

impl Global for History {}

fn remember(command: &str, cx: &mut App) {
    let history = &mut cx.default_global::<History>().0;
    history.retain(|(seen, _)| seen != command);
    history.push_front((command.to_string(), SystemTime::now()));
    history.truncate(HISTORY);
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
                    let mut sh = Command::new("sh");
                    sh.args(["-c", &in_background]);
                    if let Err(err) = services::spawn_reaped(sh, in_background.clone()) {
                        tracing::warn!("Failed to run `{in_background}`: {err}");
                    }
                    Outcome::Close
                })
                .icon(IconName::Play),
            )
            .action(Action::copy(command.to_string()).title("Copy Command"))
    }

    fn inspector(&self, command: &str, history: &VecDeque<(String, SystemTime)>) -> Inspector {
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
                    .meta(Meta::text(format::relative(*at)))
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
            Item::new(format!("history:{seen}"), seen.clone())
                .icon(Lead::glyph(GLYPH))
                .meta(Meta::text(format::relative(*at)))
                .actions(self.actions(seen))
                .inspector(self.inspector(seen, &history))
        })))
    }
}

/// Keeps the terminal open after the command exits so its output stays.
fn run_in_terminal(command: String, preferred: String) {
    let script = format!("{command}; echo ''; echo 'Press Enter to close...'; read");
    let preferred =
        (!preferred.is_empty()).then(|| (preferred.as_str(), ["-e", "sh", "-c"].as_slice()));

    for (terminal, args) in preferred.into_iter().chain(TERMINALS.iter().copied()) {
        let mut cmd = Command::new(terminal);
        cmd.args(args).arg(&script);
        if services::spawn_reaped(cmd, terminal).is_ok() {
            return;
        }
        tracing::debug!("Terminal '{terminal}' not available, trying the next");
    }
    tracing::warn!("No terminal found to run `{command}`");
}
