pub mod config;

use std::time::{Duration, SystemTime};

use gpui::{App, Context, Rgba, SharedString};
use services::{
    ClipContent, ClipEntry, ClipboardCommand, ManagedService, ServiceMode, ServiceStatus,
};
use ui::IconName;

use self::config::ClipboardConfig;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Facet, Facets, Hero, Inspector, Item, Lead, List, Meta, Related,
    RelatedRow, Section, action_rows, age, age_ago,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphDash;
/// Characters of an entry the search sees and the preview shows.
const SEARCHED_CHARS: usize = 2000;
/// The universal search ranks every clip at each keystroke: keep it short.
const UNIVERSAL_CHARS: usize = 200;
const PREVIEW_LINES: usize = 5;
const TITLE_CHARS: usize = 120;
const PREVIEW_CLIPS: usize = 3;

pub fn descriptor(config: &ClipboardConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "clipboard",
            prefix: config.prefix.clone().into(),
            aliases: config.aliases.clone(),
            name: "Clipboard",
            icon: GLYPH,
            description: "Search clipboard history, text and images",
        },
        ClipboardModule::new,
    )
    .preview(preview)
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let entries = AppState::clipboard(cx).get().entries;
    let rows = entries.iter().take(PREVIEW_CLIPS).map(|entry| {
        let lead = match entry.content {
            ClipContent::Image { .. } => IconName::GlyphEllipse,
            _ => GLYPH,
        };
        let row = RelatedRow::new(title(entry))
            .lead(Lead::glyph(lead))
            .meta(Meta::text(age(entry.copied_at)));
        match actions(entry).iter().next() {
            Some(copy) => row.action(copy.clone()),
            None => row,
        }
    });
    meta.inspector()
        .fact("Entries", entries.len().to_string())
        .related(Related::new("Last copied").rows(rows))
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Text,
    Images,
}

impl Filter {
    const ALL: [Filter; 3] = [Filter::All, Filter::Text, Filter::Images];

    fn value(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Text => "text",
            Filter::Images => "images",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Text => "Text",
            Filter::Images => "Images",
        }
    }

    fn keeps(self, entry: &ClipEntry) -> bool {
        matches!(
            (self, &entry.content),
            (Filter::All, _)
                | (Filter::Text, ClipContent::Text(_) | ClipContent::Files(_))
                | (Filter::Images, ClipContent::Image { .. })
        )
    }
}

pub struct ClipboardModule {
    entries: Vec<ClipEntry>,
    status: ServiceStatus,
    filter: Filter,
}

impl ClipboardModule {
    fn new(cx: &mut Context<Self>) -> Self {
        let service = AppState::clipboard(cx);
        let (entries, status) = (service.get().entries, service.status());
        let (data, status_signal) = (service.subscribe(), service.status_signal());
        watch(cx, data, |this, data, cx| {
            this.entries = data.entries;
            cx.notify();
        });
        watch(cx, status_signal, |this, status, cx| {
            this.status = status;
            cx.notify();
        });
        Self {
            entries,
            status,
            filter: Filter::All,
        }
    }

    fn empty_view(&self) -> EmptyView {
        match &self.status {
            ServiceStatus::Error(message) => EmptyView::new("Clipboard history is unavailable")
                .description(message.clone().unwrap_or_default()),
            ServiceStatus::Stopped | ServiceStatus::Unavailable => {
                EmptyView::new("Clipboard service is off")
                    .description("Start it from the services module (;s)")
            }
            _ if self.entries.is_empty() => EmptyView::new("Nothing copied yet")
                .description("Text and images you copy show up here"),
            _ => EmptyView::new("No matching entries"),
        }
    }

    fn facets(&self, cx: &Context<Self>) -> Facets {
        Facets::new(self.filter.value(), cx, |this, value, _, cx| {
            if let Some(filter) = Filter::ALL
                .into_iter()
                .find(|f| f.value() == value.as_ref())
            {
                this.filter = filter;
                cx.notify();
            }
        })
        .items(Filter::ALL.into_iter().map(|filter| {
            let count = self.entries.iter().filter(|e| filter.keeps(e)).count();
            Facet::new(filter.value(), filter.title(), count)
        }))
    }
}

fn day(time: SystemTime) -> &'static str {
    const DAY: Duration = Duration::from_secs(86400);
    let ago = SystemTime::now().duration_since(time).unwrap_or_default();
    if ago < DAY {
        "Today"
    } else if ago < DAY * 2 {
        "Yesterday"
    } else {
        "Earlier"
    }
}

impl LauncherPage for ClipboardModule {
    fn search(&mut self, _query: &str, cx: &mut Context<Self>) -> Option<Section> {
        if AppState::clipboard(cx).mode() == ServiceMode::Off {
            return None;
        }
        let owner = cx.entity_id();
        Some(
            Section::new("Clipboard").items(
                self.entries
                    .iter()
                    .map(|entry| item(entry, owner, false, UNIVERSAL_CHARS)),
            ),
        )
    }

    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let view_actions = if self.entries.is_empty() {
            ActionPanel::new()
        } else {
            ActionPanel::new().action(clear_action())
        };
        let owner = cx.entity_id();
        let mut list = List::new()
            .grid(self.filter == Filter::Images)
            .placeholder("Search clipboard…")
            .unit("clip")
            .loading(self.status == ServiceStatus::Initializing)
            .facets(self.facets(cx))
            .empty(self.empty_view())
            .actions(view_actions);
        for section in ["Today", "Yesterday", "Earlier"] {
            let items = self
                .entries
                .iter()
                .filter(|entry| self.filter.keeps(entry) && day(entry.copied_at) == section)
                .map(|entry| item(entry, owner, self.filter == Filter::Images, SEARCHED_CHARS));
            list = list.section(Section::new(section).items(items));
        }
        list
    }
}

fn item(entry: &ClipEntry, owner: gpui::EntityId, grid: bool, searched: usize) -> Item {
    let actions = actions(entry);
    let shown = entry.clone();
    let item = Item::new(entry.id.to_string(), title(entry))
        .meta(Meta::text(age(entry.copied_at)))
        .inspect({
            let actions = actions.clone();
            move |_| inspector(&shown, owner, &actions)
        })
        .actions(actions);
    match &entry.content {
        ClipContent::Text(text) => {
            let lead = Rgba::try_from(text.trim())
                .ok()
                .filter(|_| text.trim().starts_with('#'))
                .map_or_else(|| Lead::glyph(GLYPH), |color| Lead::Swatch(color.into()));
            item.icon(lead).keywords(truncate(text, searched))
        }
        ClipContent::Files(uris) => {
            let paths: Vec<_> = uris.iter().map(|uri| file_path(uri)).collect();
            item.icon(Lead::glyph(GLYPH))
                .keywords(truncate(&paths.join(" "), searched))
        }
        ClipContent::Image {
            path,
            mime,
            width,
            height,
            ..
        } => {
            let item = item.keywords(format!("image {mime}"));
            let item = if *width > 0 {
                item.subtitle(format!("{width} × {height}"))
            } else {
                item
            };
            if grid {
                item.icon(Lead::Thumbnail {
                    path: path.clone(),
                    mtime: None,
                    owner,
                })
            } else {
                item.icon(Lead::glyph(IconName::GlyphEllipse))
            }
        }
    }
}

fn title(entry: &ClipEntry) -> SharedString {
    match &entry.content {
        ClipContent::Text(text) => {
            let line = text.lines().map(str::trim).find(|l| !l.is_empty());
            truncate(line.unwrap_or_default(), TITLE_CHARS).into()
        }
        ClipContent::Files(uris) => match uris.as_slice() {
            [uri] => {
                let path = file_path(uri);
                let name = path.rsplit('/').find(|part| !part.is_empty());
                name.unwrap_or(&path).to_string().into()
            }
            _ => format!("{} files", uris.len()).into(),
        },
        ClipContent::Image { .. } => "Image".into(),
    }
}

fn actions(entry: &ClipEntry) -> ActionPanel {
    let id = entry.id;
    let mut panel = ActionPanel::new()
        .action(
            Action::new("Copy to Clipboard", move |_, cx| {
                AppState::clipboard(cx).dispatch(ClipboardCommand::Copy(id));
                Outcome::Close
            })
            .icon(IconName::Copy),
        )
        .action(
            Action::new("Delete Entry", move |_, cx| {
                AppState::clipboard(cx).dispatch(ClipboardCommand::Delete(id));
                Outcome::Stay
            })
            .icon(IconName::Trash)
            .shortcut("ctrl-d")
            .destructive(),
        );
    match &entry.content {
        ClipContent::Image { path, .. } => {
            panel = panel
                .action(Action::open(path.to_string_lossy().to_string()).title("Open in Viewer"));
        }
        ClipContent::Files(uris) if uris.len() == 1 => {
            panel = panel.action(Action::open(uris[0].clone()).title("Open File"));
        }
        _ => {}
    }
    panel.section("Manage", [clear_action()])
}

fn clear_action() -> Action {
    Action::new("Clear History", |_, cx| {
        AppState::clipboard(cx).dispatch(ClipboardCommand::Clear);
        Outcome::Stay
    })
    .icon(IconName::Trash)
    .shortcut("ctrl-shift-d")
    .destructive()
}

fn inspector(entry: &ClipEntry, owner: gpui::EntityId, actions: &ActionPanel) -> Inspector {
    let copied = age_ago(entry.copied_at);
    let subtitle = format!("Copied {copied}");
    let inspector = match &entry.content {
        ClipContent::Text(text) => Inspector::new("Text")
            .hero(Hero::Code {
                command: None,
                lines: text
                    .lines()
                    .take(PREVIEW_LINES)
                    .map(|line| SharedString::from(truncate(line, TITLE_CHARS)))
                    .collect(),
            })
            .fact("Characters", text.chars().count().to_string())
            .fact("Lines", text.lines().count().max(1).to_string())
            .fact("Copied", copied)
            .fact("Type", "text"),
        ClipContent::Files(uris) => Inspector::new("Files")
            .hero(Hero::Code {
                command: None,
                lines: uris
                    .iter()
                    .take(PREVIEW_LINES)
                    .map(|uri| SharedString::from(file_path(uri)))
                    .collect(),
            })
            .fact("Files", uris.len().to_string())
            .fact("Copied", copied)
            .fact("Type", "files"),
        ClipContent::Image {
            path,
            mime,
            width,
            height,
            bytes,
        } => Inspector::new("Image")
            .hero(Hero::Image(Lead::Thumbnail {
                path: path.clone(),
                mtime: None,
                owner,
            }))
            .fact(
                "Size",
                if *width > 0 {
                    format!("{width} × {height}")
                } else {
                    "unknown".into()
                },
            )
            .fact("Format", format_name(mime))
            .fact("Bytes", format_bytes(*bytes))
            .fact("Copied", copied),
    };
    inspector.subtitle(subtitle).related(action_rows(actions))
}

fn truncate(text: &str, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// `file:///a%20b` as `/a b`; other URIs as they are.
fn file_path(uri: &str) -> String {
    let Some(path) = uri.strip_prefix("file://") else {
        return uri.to_string();
    };
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [byte, tail @ ..] = rest {
        let escaped = match tail {
            [hi, lo, ..] if *byte == b'%' => std::str::from_utf8(&[*hi, *lo])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok()),
            _ => None,
        };
        match escaped {
            Some(decoded) => {
                bytes.push(decoded);
                rest = &tail[2..];
            }
            None => {
                bytes.push(*byte);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn format_name(mime: &str) -> String {
    mime.strip_prefix("image/").unwrap_or(mime).to_uppercase()
}

fn format_bytes(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_counts_characters_not_bytes() {
        assert_eq!(truncate("ação", 2), "aç…");
        assert_eq!(truncate("abc", 3), "abc");
    }

    #[test]
    fn file_uris_are_decoded() {
        assert_eq!(
            file_path("file:///home/a%20b/%C3%A7.txt"),
            "/home/a b/ç.txt"
        );
        assert_eq!(file_path("file:///100%"), "/100%");
        assert_eq!(file_path("https://x.y"), "https://x.y");
    }
}
