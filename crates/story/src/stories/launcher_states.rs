use gpui::{AnyElement, Hsla, div, rgb};
use ui::patterns::{
    ActionBar, ActionHint, BarSpec, Facets, Fact, Hero, IndexRow, Inspector, LauncherFrame, Lead,
    MediaControls, MenuEntry, MenuView, Meta, Related, RelatedRow, ScopeChip, ThumbCell,
    WidgetCard, WidgetKey, cell_gap, cell_height, render_inspector, scope_count, theme_thumbnail,
    widget_row,
};

use crate::prelude::*;

enum Line {
    Header(&'static str, &'static str),
    Row(Row),
    Cells(Vec<Cell>),
}

struct Row {
    lead: Lead,
    title: &'static str,
    title_matched: Vec<usize>,
    detail: Option<&'static str>,
    matched: Vec<usize>,
    meta: Meta,
    selected: bool,
}

struct Cell {
    picture: Lead,
    name: &'static str,
    meta: Option<&'static str>,
    selected: bool,
}

enum Trailing {
    Count(&'static str),
    Facets(Vec<(&'static str, &'static str)>, usize),
}

struct State {
    scope: (IconName, &'static str),
    query: &'static str,
    placeholder: &'static str,
    trailing: Trailing,
    index: Vec<Line>,
    inspector: Inspector,
    menu: Option<Vec<MenuEntry>>,
    act: ActionBar,
}

type Build = fn(&App) -> State;

pub struct LauncherState {
    build: Build,
    widgets: bool,
    query: Entity<TextField>,
    filter: Entity<TextField>,
}

impl Render for LauncherState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = (self.build)(cx);
        let trailing = match state.trailing {
            Trailing::Count(text) => scope_count(text),
            Trailing::Facets(items, selected) => Facets::new(
                items
                    .into_iter()
                    .map(|(label, count)| (label.into(), count.into()))
                    .collect(),
                selected,
            )
            .into_any_element(),
        };
        let columns = state.index.iter().map(|line| match line {
            Line::Cells(cells) => cells.len(),
            _ => 1,
        });
        let columns = columns.max().unwrap_or(1);
        let index = div().flex().flex_col().children(
            state
                .index
                .into_iter()
                .enumerate()
                .map(|(ix, line)| render_line(ix, columns, line)),
        );
        let menu = state.menu.map(|entries| MenuView {
            filter: self.filter.clone().into_any_element(),
            entries,
            selected: 0,
            on_click: None,
        });
        // The room the shell would give it: the pane it is drawn in, as a screen.
        let size =
            ui::patterns::launcher::window_size(gpui::size(gpui::Pixels::MAX, gpui::Pixels::MAX));
        let inspector = state
            .inspector
            .under_widgets(self.widgets)
            .beside(columns, size.width);
        let inspector = render_inspector(&inspector, menu, None, window, cx);
        div()
            .w(size.width)
            .h(size.height)
            .max_w_full()
            .max_h_full()
            .child(
                LauncherFrame::new(scope_chip(state.scope), self.query.clone())
                    .trailing(trailing)
                    .index(index)
                    .columns(columns)
                    .inspector(inspector)
                    .act(state.act)
                    .when(self.widgets, |frame| {
                        frame.widgets(widget_row(widget_cards()))
                    }),
            )
    }
}

/// An empty name draws the no-scope chip.
const HOME: (IconName, &str) = (IconName::GlyphRing, "");

fn scope_chip((glyph, name): (IconName, &'static str)) -> ScopeChip {
    if name.is_empty() {
        ScopeChip::none()
    } else {
        ScopeChip::module(glyph, name)
    }
}

fn render_line(ix: usize, columns: usize, line: Line) -> AnyElement {
    match line {
        Line::Header(name, count) => SectionLabel::new(name).count(count).into_any_element(),
        Line::Row(row) => div()
            .when(columns > 1, |line| line.pb(cell_gap()))
            .child(
                IndexRow::new(("row", ix), row.title)
                    .lead(row.lead)
                    .highlights(row.title_matched)
                    .detail(row.detail.map(SharedString::from))
                    .detail_highlights(row.matched)
                    .meta(row.meta)
                    .selected(row.selected),
            )
            .into_any_element(),
        Line::Cells(cells) => div()
            .flex()
            .gap(cell_gap())
            .h(cell_height() + cell_gap())
            .children(cells.into_iter().enumerate().map(|(cell_ix, cell)| {
                ThumbCell::new(("cell", ix * columns + cell_ix), cell.picture, cell.name)
                    .meta(cell.meta.map(SharedString::from), false)
                    .selected(cell.selected)
            }))
            .into_any_element(),
    }
}

fn widget_cards() -> [WidgetCard; 3] {
    let button = |ix: usize, label: &'static str| {
        div()
            .relative()
            .child(Button::new(label, label).style(ButtonStyle::Filled))
            .child(WidgetKey::new(ix))
    };
    let timer = v_flex()
        .size_full()
        .justify_between()
        .p(Spacing::Large.pixels())
        .child(Label::new("Timer").size(TextRole::Action))
        .child(
            h_flex()
                .gap(Spacing::Medium.pixels())
                .child(button(1, "5 min"))
                .child(button(2, "15 min"))
                .child(button(3, "25 min")),
        );
    [
        WidgetCard::ready(timer),
        WidgetCard::waiting("Now Playing"),
        WidgetCard::failed(
            "System",
            "Widget.svelte:12:7 Expected a closing tag for <div>. The next save of the file \
             that compiles draws the card again, and the full text is in the log of the host.",
        ),
    ]
}

fn build(cx: &mut App, build: Build) -> AnyView {
    build_with(cx, build, false)
}

fn build_with(cx: &mut App, build: Build, widgets: bool) -> AnyView {
    let state = build(cx);
    let query = cx.new(|cx| {
        TextField::with_value(cx, state.query)
            .query()
            .placeholder(state.placeholder)
    });
    let filter = cx.new(|cx| TextField::new(cx).bare().placeholder("Search actions…"));
    cx.new(|_| LauncherState {
        build,
        widgets,
        query,
        filter,
    })
    .into()
}

fn row(lead: impl Into<Lead>, title: &'static str, meta: &'static str) -> Line {
    Line::Row(Row {
        lead: lead.into(),
        title,
        title_matched: Vec::new(),
        detail: None,
        matched: Vec::new(),
        meta: if meta.is_empty() {
            Meta::default()
        } else {
            Meta::text(meta)
        },
        selected: false,
    })
}

fn row_with(lead: impl Into<Lead>, title: &'static str, meta: Meta) -> Line {
    Line::Row(Row {
        lead: lead.into(),
        title,
        title_matched: Vec::new(),
        detail: None,
        matched: Vec::new(),
        meta,
        selected: false,
    })
}

fn detail(line: Line, detail: &'static str) -> Line {
    match line {
        Line::Row(row) => Line::Row(Row {
            detail: Some(detail),
            ..row
        }),
        other => other,
    }
}

fn matched(line: Line, chars: std::ops::Range<usize>) -> Line {
    match line {
        Line::Row(row) => Line::Row(Row {
            matched: chars.collect(),
            ..row
        }),
        other => other,
    }
}

fn title_matched(line: Line, chars: std::ops::Range<usize>) -> Line {
    match line {
        Line::Row(row) => Line::Row(Row {
            title_matched: chars.collect(),
            ..row
        }),
        other => other,
    }
}

fn selected(line: Line) -> Line {
    match line {
        Line::Row(row) => Line::Row(Row {
            selected: true,
            ..row
        }),
        other => other,
    }
}

fn cell(picture: Lead, name: &'static str, meta: Option<&'static str>, selected: bool) -> Cell {
    Cell {
        picture,
        name,
        meta,
        selected,
    }
}

fn related(title: &'static str, rows: Vec<RelatedRow<()>>) -> Related<()> {
    Related::new(title).rows(rows)
}

fn related_row(lead: impl Into<Lead>, title: &'static str, meta: &'static str) -> RelatedRow<()> {
    let row = RelatedRow::new(title).lead(lead);
    if meta.is_empty() {
        row
    } else {
        row.meta(Meta::text(meta))
    }
}

fn act(
    crumbs: &[&'static str],
    secondary: Option<&'static str>,
    primary: &'static str,
) -> ActionBar {
    let mut bar = ActionBar::new(crumbs.iter().map(|c| SharedString::from(*c)).collect());
    if let Some(secondary) = secondary {
        bar = bar
            .secondary(ActionHint::new(secondary, "shift enter"))
            .secondary(ActionHint::new("Actions", "tab"));
    }
    bar.primary(ActionHint::new(primary, "enter"))
}

fn palette(name: &str) -> Base16Palette {
    builtin_schemes()
        .into_iter()
        .find(|scheme| scheme.name.as_ref() == name)
        .map(|scheme| scheme.palette)
        .unwrap_or_default()
}

fn wallpaper(scheme: &'static str, hero: bool) -> Lead {
    Lead::picture(move |_, _| {
        let p = palette(scheme);
        let (x, y, side, radius) = if hero {
            (512. / 148., 144. / 84., 1.6, 12.)
        } else {
            (1., 1., 1., 7.)
        };
        let shapes: [(IconName, Hsla, f32, f32, f32); 12] = [
            (IconName::GlyphQuatrefoil, p.base0d, 119., 54., 25.),
            (IconName::GlyphCapsule, p.base02, 114., 9., 17.),
            (IconName::GlyphRing, p.base03, 5., 55., 22.),
            (IconName::GlyphCircle, p.base09, 132., 35., 12.),
            (IconName::GlyphArch, p.base09, 112., 36., 13.),
            (IconName::GlyphEye, p.base0d, 13., 37., 9.),
            (IconName::GlyphSquircle, p.base0f, 138., 4., 10.),
            (IconName::GlyphSoftCross, p.base0f, 4., 14., 7.5),
            (IconName::GlyphPills, p.base02, 98., 68., 11.),
            (IconName::GlyphRings, p.base0d, 40., 66., 12.),
            (IconName::GlyphPie, p.base0a, 63., 70., 10.),
            (IconName::GlyphHash, p.base02, 24., 5., 10.),
        ];
        div()
            .relative()
            .size_full()
            .rounded(px(radius))
            .bg(p.base00)
            .children(shapes.map(|(icon, color, left, top, size)| {
                div()
                    .absolute()
                    .left(px(left * x))
                    .top(px(top * y))
                    .size(px(size * side))
                    .child(
                        Icon::new(icon)
                            .size(IconSize::Fill)
                            .color(Color::Custom(color)),
                    )
            }))
            .into_any_element()
    })
}

fn ghostty() -> Lead {
    Lead::Icon(IconName::SquareTerminal.into())
}

const PLACEHOLDER: &str = "Search apps, modules and settings…";

fn modules() -> Vec<Line> {
    [
        (IconName::GlyphQuatrefoil, "Applications", "@"),
        (IconName::GlyphCorner, "Shell", "$"),
        (IconName::GlyphEye, "Web Search", "!"),
        (IconName::Folder, "Files", ";file"),
        (IconName::GlyphPills, "Workspaces", ";win"),
        (IconName::GlyphEllipse, "Wallpaper", ";wall"),
        (IconName::GlyphRings, "Themes", ";theme"),
        (IconName::GlyphDots, "Services", ";svc"),
        (IconName::GlyphPie, "System Info", ";sys"),
        (IconName::GlyphCapsule, "Media", ";media"),
        (IconName::GlyphSoftCross, "Calculator", "="),
        (IconName::GlyphDash, "Clipboard", ";clip"),
        (IconName::Lock, "Passwords", ";pass"),
        (IconName::GlyphArch, "Emoji", ";emoji"),
        (IconName::GlyphTarget, "Capture", ";cap"),
        (IconName::GlyphSquircle, "Commands", ";cmd"),
        (IconName::GlyphHash, "Config", ";cfg"),
    ]
    .into_iter()
    .map(|(glyph, name, prefix)| row(glyph, name, prefix))
    .collect()
}

fn recent_apps() -> [(Lead, &'static str); 5] {
    [
        (ghostty(), "Ghostty"),
        (Lead::Icon(IconName::Firefox.into()), "Firefox"),
        (Lead::Icon(IconName::Zed.into()), "Zed"),
        (Lead::Icon(IconName::Spotify.into()), "Spotify"),
        (Lead::Icon(IconName::Diamond.into()), "Obsidian"),
    ]
}

fn ghostty_card() -> Inspector {
    Inspector::new("Ghostty")
        .hero(Hero::App(ghostty()))
        .subtitle("Fast, native, GPU-accelerated terminal emulator")
        .fact("Command", "ghostty")
        .fact("Desktop file", "com.mitchellh.ghostty.desktop")
        .fact("Launched", "2 h ago")
        .fact("Windows", "2 open")
        .related(related(
            "Windows",
            vec![
                related_row(ghostty(), "~/src/gpui-shell", "ws 3"),
                related_row(ghostty(), "nix flake update", "ws 1"),
            ],
        ))
}

fn term_index() -> Vec<Line> {
    vec![
        Line::Header("Applications", "3"),
        selected(matched(
            detail(row(ghostty(), "Ghostty", "2 h"), "Terminal emulator"),
            0..4,
        )),
        matched(
            detail(row(IconName::Terminal, "kitty", "1 d"), "Terminal emulator"),
            0..4,
        ),
        matched(
            detail(
                row(IconName::Alacritty, "Alacritty", "4 d"),
                "OpenGL terminal emulator",
            ),
            7..11,
        ),
        Line::Header("Settings", "1"),
        title_matched(
            row(IconName::GlyphHash, "Shell › Terminal", "ghostty"),
            10..14,
        ),
        Line::Header("Workspaces", "1"),
        matched(
            detail(
                row(IconName::GlyphPills, "Workspace 2", "eDP-1"),
                "Terminal · htop",
            ),
            0..4,
        ),
        Line::Header("Clipboard", "1"),
        title_matched(
            row(IconName::GlyphDash, "export TERM=xterm-256color", "1 h"),
            7..11,
        ),
        Line::Header("Fallbacks", "2"),
        row(IconName::GlyphEye, "Search the web for “term”", "!ddg"),
        row(IconName::GlyphCorner, "Run “term” in Shell", "$"),
    ]
}

fn home_state(_: &App) -> State {
    State {
        scope: HOME,
        query: "",
        placeholder: PLACEHOLDER,
        trailing: Trailing::Count("22 items"),
        index: std::iter::once(Line::Header("Recent", "5"))
            .chain(
                recent_apps()
                    .into_iter()
                    .zip(["2 h", "5 h", "1 d", "1 d", "2 d"])
                    .enumerate()
                    .map(|(ix, ((lead, name), age))| {
                        let line = row(lead, name, age);
                        if ix == 0 { selected(line) } else { line }
                    }),
            )
            .chain([Line::Header("Modules", "17")])
            .chain(modules())
            .collect(),
        inspector: ghostty_card(),
        menu: None,
        act: act(&["Home"], Some("Details"), "Open"),
    }
}

pub fn home(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, home_state)
}

pub fn widgets(_: &mut Window, cx: &mut App) -> AnyView {
    build_with(cx, home_state, true)
}

pub fn applications(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: HOME,
        query: "term",
        placeholder: PLACEHOLDER,
        trailing: Trailing::Count("8 results"),
        index: term_index(),
        inspector: ghostty_card(),
        menu: None,
        act: act(&["Home"], Some("Details"), "Open"),
    })
}

pub fn action_menu(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: HOME,
        query: "term",
        placeholder: PLACEHOLDER,
        trailing: Trailing::Count("8 results"),
        index: term_index(),
        inspector: Inspector::new("Ghostty")
            .hero(Hero::App(ghostty()))
            .subtitle("4 actions. Type to filter, enter runs the selected action."),
        menu: Some(vec![
            MenuEntry {
                section: None,
                icon: Some(IconName::ExternalLink),
                title: "Open".into(),
                keys: Some("enter".into()),
                destructive: false,
            },
            MenuEntry {
                section: None,
                icon: Some(IconName::Info),
                title: "Show Details".into(),
                keys: Some("ctrl I".into()),
                destructive: false,
            },
            MenuEntry {
                section: Some("Copy".into()),
                icon: Some(IconName::Copy),
                title: "Copy Command".into(),
                keys: Some("ctrl shift C".into()),
                destructive: false,
            },
            MenuEntry {
                section: Some("Copy".into()),
                icon: Some(IconName::Copy),
                title: "Copy Desktop File Path".into(),
                keys: None,
                destructive: false,
            },
        ]),
        act: ActionBar::new(vec!["Home".into(), "Actions".into()])
            .secondary(ActionHint::new("Close Menu", "tab"))
            .primary(ActionHint::new("Run", "enter")),
    })
}

pub fn help(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| {
        let mut rows = modules();
        let first = selected(rows.remove(0));
        let index = [Line::Header("Modules", "17"), first]
            .into_iter()
            .chain(rows)
            .collect();
        State {
            scope: HOME,
            query: "",
            placeholder: PLACEHOLDER,
            trailing: Trailing::Count("17 modules"),
            index,
            inspector: Inspector::new("Applications")
                .hero(Hero::Strip(
                    recent_apps().into_iter().map(|(lead, _)| lead).collect(),
                ))
                .subtitle("Search and launch applications")
                .fact("Prefix", "@")
                .fact("Installed", "142 apps")
                .fact("Default scope", "yes")
                .fact("Recent", "5 apps")
                .related(related(
                    "Try",
                    vec![
                        related_row(IconName::GlyphQuatrefoil, "@ fire", "Firefox"),
                        related_row(IconName::GlyphQuatrefoil, "@ term", "Ghostty"),
                    ],
                )),
            menu: None,
            act: ActionBar::new(vec!["Home".into()])
                .secondary(ActionHint::new("Actions", "tab"))
                .primary(ActionHint::new("Open", "enter")),
        }
    })
}

pub fn no_results(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: HOME,
        query: "zzqx",
        placeholder: PLACEHOLDER,
        trailing: Trailing::Count("0 results"),
        index: vec![
            Line::Header("Fallbacks", "3"),
            selected(row(IconName::GlyphEye, "Search the web for “zzqx”", "!ddg")),
            row(IconName::GlyphCorner, "Run “zzqx” in Shell", "$"),
            row(IconName::GlyphRing, "Show all modules", "?"),
        ],
        inspector: Inspector::new("Search the web for “zzqx”")
            .hero(Hero::Provider {
                icon: IconName::Duckduckgo.into(),
                query: "zzqx".into(),
                url: "duckduckgo.com/?q=".into(),
                url_query: "zzqx".into(),
                note: "Opens in Firefox".into(),
            })
            .subtitle("No app, module or setting matches. DuckDuckGo opens in Firefox.")
            .fact("Provider", "DuckDuckGo")
            .fact("Shebang", "!ddg")
            .fact("Browser", "firefox")
            .fact("URL", "duckduckgo.com/?q=zzqx")
            .related(related(
                "Other providers",
                vec![
                    related_row(Lead::Icon(IconName::Google.into()), "!g zzqx", "Google"),
                    related_row(Lead::Icon(IconName::Github.into()), "!gh zzqx", "GitHub"),
                    related_row(Lead::Icon(IconName::Nixos.into()), "!nix zzqx", "Nixpkgs"),
                ],
            )),
        menu: None,
        act: act(&["Home"], Some("Run in Shell"), "Search the Web"),
    })
}

pub fn app_detail(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphQuatrefoil, "Applications"),
        query: "",
        placeholder: "Search...",
        trailing: Trailing::Count("5 items"),
        index: vec![
            Line::Header("Actions", "3"),
            selected(row(IconName::ExternalLink, "Open", "enter")),
            row(IconName::Copy, "Copy Command", "ctrl shift C"),
            row(IconName::Copy, "Copy Desktop File Path", ""),
            Line::Header("Windows", "2"),
            row(ghostty(), "~/src/gpui-shell", "ws 3"),
            row(ghostty(), "nix flake update", "ws 1"),
        ],
        inspector: Inspector::new("Ghostty")
            .hero(Hero::App(ghostty()))
            .subtitle("Fast, native, GPU-accelerated terminal emulator")
            .fact("Command", "ghostty")
            .fact("Desktop file", "com.mitchellh.ghostty.desktop")
            .fact("Categories", "System, TerminalEmulator")
            .fact("Location", "/usr/share/applications")
            .fact("Launched", "2 h ago")
            .fact("Windows", "2 open")
            .related(related(
                "Similar",
                vec![
                    related_row(IconName::Terminal, "kitty", "1 d"),
                    related_row(IconName::SquareTerminal, "Alacritty", "4 d"),
                ],
            )),
        menu: None,
        act: act(&["Applications", "Ghostty"], Some("Copy Command"), "Open"),
    })
}

pub fn calculator(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphSoftCross, "Calculator"),
        query: "2*48+12",
        placeholder: "",
        trailing: Trailing::Count("1 result"),
        index: vec![
            Line::Header("Result", "1"),
            selected(row(IconName::GlyphSoftCross, "2*48+12", "108")),
            Line::Header("Steps", "2"),
            row(IconName::GlyphCircle, "2 * 48", "96"),
            row(IconName::GlyphCircle, "96 + 12", "108"),
            Line::Header("History", "4"),
            row(IconName::GlyphSoftCross, "1920 / 16", "120"),
            row(IconName::GlyphSoftCross, "2 ^ 10", "1024"),
            row(IconName::GlyphSoftCross, "(3 + 4) * 5", "35"),
            row(IconName::GlyphSoftCross, "340 % 7", "4"),
        ],
        inspector: Inspector::new("108")
            .hero(Hero::Number {
                glyph: IconName::GlyphSoftCross,
                expression: "2 × 48 + 12".into(),
                steps: vec!["= 96 + 12".into()],
                result: "108".into(),
            })
            .subtitle("Result of 2*48+12")
            .fact("Expression", "2*48+12")
            .fact("Steps", "2")
            .fact("Result", "108")
            .fact("Type", "integer")
            .related(related(
                "Actions",
                vec![related_row(IconName::Copy, "Copy Result", "enter")],
            )),
        menu: None,
        act: act(&["Calculator"], None, "Copy Result"),
    })
}

pub fn shell(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphCorner, "Shell"),
        query: "systemctl --user status pipewire",
        placeholder: "",
        trailing: Trailing::Count("5 in history"),
        index: vec![
            Line::Header("Run", "1"),
            selected(row(
                IconName::GlyphCorner,
                "systemctl --user status pipewire",
                "4 m",
            )),
            Line::Header("History", "4"),
            row(
                IconName::GlyphCorner,
                "systemctl --user restart pipewire",
                "2 m",
            ),
            row(
                IconName::GlyphCorner,
                "journalctl --user -u pipewire -n 50",
                "4 m",
            ),
            row(
                IconName::GlyphCorner,
                "cargo build --release -p app",
                "18 m",
            ),
            row(IconName::GlyphCorner, "nix flake update", "1 h"),
        ],
        inspector: Inspector::new("systemctl --user status pipewire")
            .hero(Hero::Code {
                command: Some("systemctl --user status pipewire".into()),
                lines: vec![
                    "pipewire.service - PipeWire Multimedia Service".into(),
                    "     Active: active (running) since Mon 14:32:07".into(),
                    "   Main PID: 48213 (pipewire)".into(),
                    "     Memory: 9.8M".into(),
                ],
            })
            .subtitle("Runs in Ghostty. Last run 4 m ago, exit 0.")
            .fact("Terminal", "ghostty")
            .fact("Directory", "~")
            .facts([Fact::new("Last exit", "0").dot(Level::Success)])
            .fact("Last run", "4 m ago")
            .related(related(
                "Similar",
                vec![
                    related_row(
                        IconName::GlyphCorner,
                        "systemctl --user restart pipewire",
                        "2 m",
                    ),
                    related_row(
                        IconName::GlyphCorner,
                        "journalctl --user -u pipewire -n 50",
                        "4 m",
                    ),
                ],
            )),
        menu: None,
        act: act(&["Shell"], Some("Run in Background"), "Run"),
    })
}

pub fn web(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphEye, "Web Search"),
        query: "rust lifetimes",
        placeholder: "",
        trailing: Trailing::Count("8 providers"),
        index: vec![
            Line::Header("Providers", "8"),
            selected(row(
                Lead::Icon(IconName::Duckduckgo.into()),
                "DuckDuckGo",
                "!ddg",
            )),
            row(Lead::Icon(IconName::Google.into()), "Google", "!g"),
            row(Lead::Icon(IconName::Youtube.into()), "YouTube", "!yt"),
            row(Lead::Icon(IconName::Github.into()), "GitHub", "!gh"),
            row(Lead::Icon(IconName::Nixos.into()), "Nixpkgs", "!nix"),
            row(Lead::Icon(IconName::Wikipedia.into()), "Wikipedia", "!w"),
            row(Lead::Icon(IconName::Rust.into()), "crates.io", "!rs"),
            row(Lead::Icon(IconName::Reddit.into()), "Reddit", "!r"),
        ],
        inspector: Inspector::new("DuckDuckGo")
            .hero(Hero::Provider {
                icon: IconName::Duckduckgo.into(),
                query: "rust lifetimes".into(),
                url: "duckduckgo.com/?q=".into(),
                url_query: "rust+lifetimes".into(),
                note: "Opens in Firefox".into(),
            })
            .tag("default", Level::Muted)
            .subtitle("Searches “rust lifetimes” in Firefox")
            .fact("Shebang", "!ddg")
            .fact("Browser", "firefox")
            .fact("URL", "duckduckgo.com/?q=rust+lifetimes")
            .fact("Default", "yes")
            .related(related(
                "Try with",
                vec![
                    related_row(
                        Lead::Icon(IconName::Google.into()),
                        "!g rust lifetimes",
                        "Google",
                    ),
                    related_row(
                        Lead::Icon(IconName::Rust.into()),
                        "!rs rust lifetimes",
                        "crates.io",
                    ),
                    related_row(
                        Lead::Icon(IconName::Github.into()),
                        "!gh rust lifetimes",
                        "GitHub",
                    ),
                ],
            )),
        menu: None,
        act: act(&["Web Search"], Some("Copy URL"), "Search DuckDuckGo"),
    })
}

pub fn workspaces(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphPills, "Workspaces"),
        query: "",
        placeholder: "Filter windows and workspaces…",
        trailing: Trailing::Count("5 workspaces"),
        index: vec![
            Line::Header("eDP-1", "3"),
            selected(row(IconName::GlyphPills, "Workspace 1", "2 windows")),
            row(IconName::GlyphPills, "Workspace 2", "1 window"),
            row_with(
                IconName::GlyphPills,
                "Workspace 3",
                Meta::text("2 windows").dot(Level::Success),
            ),
            Line::Header("HDMI-A-1", "2"),
            row(IconName::GlyphPills, "Workspace 4", "1 window"),
            row(IconName::GlyphPills, "Workspace 5", "2 windows"),
        ],
        inspector: Inspector::new("Workspace 1")
            .hero(Hero::Workspace {
                windows: vec![
                    (
                        Lead::Icon(IconName::Firefox.into()),
                        "Rust lifetimes — The Rust Programming Language".into(),
                    ),
                    (ghostty(), "nix flake update".into()),
                ],
                bar: BarSpec::default(),
            })
            .subtitle("eDP-1 · 2 windows")
            .fact("Monitor", "eDP-1")
            .fact("Windows", "2")
            .fact("Focused", "no")
            .fact("ID", "1")
            .related(related(
                "Windows",
                vec![
                    related_row(
                        Lead::Icon(IconName::Firefox.into()),
                        "Rust lifetimes — The Rust Programming Language",
                        "Firefox",
                    ),
                    related_row(ghostty(), "nix flake update", "Ghostty"),
                ],
            )),
        menu: None,
        act: act(&["Workspaces"], None, "Switch"),
    })
}

pub fn wallpaper_state(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphEllipse, "Wallpaper"),
        query: "",
        placeholder: "Filter wallpapers...",
        trailing: Trailing::Count("6 images"),
        index: vec![
            Line::Header("Wallpapers", "6"),
            Line::Cells(vec![
                cell(
                    wallpaper("Earthy", false),
                    "field.png",
                    Some("current"),
                    true,
                ),
                cell(wallpaper("Warm", false), "dusk.png", None, false),
            ]),
            Line::Cells(vec![
                cell(wallpaper("Gruvbox Dark", false), "ember.png", None, false),
                cell(wallpaper("Rosé Pine", false), "tide.png", None, false),
            ]),
            Line::Cells(vec![
                cell(
                    wallpaper("Catppuccin Mocha", false),
                    "lattice.png",
                    None,
                    false,
                ),
                cell(wallpaper("Nord", false), "night.png", None, false),
            ]),
        ],
        inspector: Inspector::new("field.png")
            .hero(Hero::Image(wallpaper("Earthy", true)))
            .tag("current", Level::Accent)
            .subtitle("Set on both screens")
            .fact("Size", "2560 × 1440")
            .fact("Format", "PNG")
            .fact("Screens", "eDP-1, HDMI-A-1")
            .fact("Folder", "~/Pictures/walls")
            .related(related(
                "Actions",
                vec![
                    related_row(IconName::Image, "Set Wallpaper", "enter"),
                    related_row(IconName::Palette, "Theme from Wallpaper", ""),
                    related_row(IconName::ExternalLink, "Open in Viewer", "shift enter"),
                ],
            )),
        menu: None,
        act: act(&["Wallpaper"], Some("Open in Viewer"), "Set Wallpaper"),
    })
}

/// The wide grid of `;file`, with a full row above the cells and one below.
pub fn file_grid(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| {
        let folder = |name| cell(IconName::Folder.into(), name, Some("2 d"), false);
        let image =
            |scheme, name, selected| cell(wallpaper(scheme, false), name, Some("3 min"), selected);
        State {
            scope: (IconName::Folder, "Files"),
            query: "",
            placeholder: "Search files...",
            trailing: Trailing::Count("10 items"),
            index: vec![
                row(
                    IconName::Copy,
                    "Copy “a long name …” to ~/Pictures/walls",
                    "enter",
                ),
                Line::Cells(vec![
                    folder("abstract"),
                    folder("photos"),
                    image("Earthy", "field.png", true),
                    image("Warm", "dusk.png", false),
                ]),
                Line::Cells(vec![
                    image("Gruvbox Dark", "ember.png", false),
                    image("Rosé Pine", "tide.png", false),
                    image("Catppuccin Mocha", "lattice.png", false),
                    image("Nord", "night.png", false),
                ]),
                Line::Cells(vec![
                    cell(IconName::File.into(), "notes.md", Some("1 h"), false),
                    cell(IconName::File.into(), "sources.txt", Some("5 d"), false),
                ]),
                row(IconName::Eye, "Show 2 hidden items", ""),
            ],
            inspector: Inspector::new("field.png")
                .hero(Hero::Image(wallpaper("Earthy", true)))
                .fact("Kind", "PNG image")
                .fact("Size", "2.4 MB")
                .fact("Modified", "3 min ago")
                .fact("Folder", "~/Pictures/walls"),
            menu: None,
            act: act(&["Files", "walls"], Some("Open With…"), "Open"),
        }
    })
}

fn theme_cell(scheme: &'static str, name: &'static str, active: bool) -> Cell {
    let p = palette(scheme);
    cell(
        Lead::picture(move |_, cx| theme_thumbnail(&p, BarSpec::default(), cx)),
        name,
        active.then_some("Active"),
        active,
    )
}

pub fn themes(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |cx| State {
        scope: (IconName::GlyphRings, "Themes"),
        query: "",
        placeholder: "Filter themes...",
        trailing: Trailing::Facets(
            vec![
                ("All", "7"),
                ("Built-in", "7"),
                ("Tinted", "0"),
                ("Wallpaper", "0"),
            ],
            0,
        ),
        index: vec![
            Line::Header("Built-in", "7"),
            Line::Cells(vec![
                theme_cell("Earthy", "palette-v1", true),
                theme_cell("Warm", "palette-v2", false),
            ]),
            Line::Cells(vec![
                theme_cell("Gruvbox Dark", "gruvbox-dark", false),
                theme_cell("Rosé Pine", "rose-pine", false),
            ]),
            Line::Cells(vec![
                theme_cell("Catppuccin Mocha", "catppuccin-mocha", false),
                theme_cell("Everforest Dark", "everforest-dark", false),
            ]),
            Line::Cells(vec![theme_cell("Nord", "nord", false)]),
        ],
        inspector: Inspector::new("palette-v1")
            .hero(Hero::Theme(cx.theme().palette, BarSpec::default()))
            .tag("Active", Level::Accent)
            .subtitle("Built-in · Dark")
            .fact("Source", "built-in")
            .fact("Variant", "dark")
            .fact("Colours", "16")
            .fact("Font size", "13 px")
            .related(related(
                "More",
                vec![
                    related_row(IconName::Sliders, "Appearance", "13 px · Default · 100%"),
                    related_row(IconName::Download, "Download themes", ""),
                ],
            )),
        menu: None,
        act: act(&["Themes"], Some("Copy Name"), "Apply"),
    })
}

fn service(name: &'static str, mode: &'static str, dot: Level) -> Line {
    row_with(IconName::GlyphDots, name, Meta::text(mode).dot(dot))
}

fn status_hero() -> Hero {
    Hero::Status {
        glyph: IconName::GlyphDots,
        level: Level::Success,
        label: "Active".into(),
        lines: vec!["since 09:02:11 · run 3".into(), "start mode eager".into()],
    }
}

pub fn services(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphDots, "Services"),
        query: "",
        placeholder: "Filter services...",
        trailing: Trailing::Count("13 services"),
        index: vec![
            Line::Header("Services", "11/13 running"),
            selected(service("Audio", "eager", Level::Success)),
            service("Network", "eager", Level::Success),
            service("Bluetooth", "eager", Level::Success),
            service("UPower", "eager", Level::Success),
            service("MPRIS", "eager", Level::Success),
            service("Notifications", "eager", Level::Success),
            service("Tray", "eager", Level::Success),
            service("System Info", "lazy", Level::Success),
            service("Privacy", "eager", Level::Success),
            service("Compositor", "eager", Level::Success),
            service("Clipboard", "eager", Level::Success),
            service("Wallpaper", "lazy", Level::Muted),
        ],
        inspector: Inspector::new("Audio")
            .hero(status_hero())
            .tag("Active", Level::Success)
            .subtitle("PipeWire and PulseAudio: devices and volume")
            .facts([
                Fact::new("Status", "Active").dot(Level::Success),
                Fact::new("Start mode", "eager"),
                Fact::new("Retained", "4 B"),
                Fact::new("Controllable", "yes"),
                Fact::new("All retained", "22.1 KB"),
                Fact::new("Resident", "346.6 MB"),
            ])
            .related(related(
                "Actions",
                vec![
                    related_row(IconName::Settings, "Manage", "enter"),
                    related_row(IconName::Refresh, "Restart service", "shift enter"),
                ],
            )),
        menu: None,
        act: act(&["Services"], Some("Restart service"), "Manage"),
    })
}

pub fn service_page(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphDots, "Services"),
        query: "",
        placeholder: "Search actions...",
        trailing: Trailing::Count("5 actions"),
        index: vec![
            Line::Header("Actions", "2"),
            selected(row(IconName::Refresh, "Restart service", "enter")),
            row(IconName::Square, "Stop service", ""),
            Line::Header("Start mode", "3"),
            detail(
                row_with(
                    Lead::Glyph(IconName::GlyphCircle, Some(Color::Accent)),
                    "eager",
                    Meta::text("current").accent(),
                ),
                "Start with the shell",
            ),
            detail(row(IconName::GlyphRing, "lazy", ""), "Start on first use"),
            detail(row(IconName::GlyphRing, "off", ""), "Never start"),
        ],
        inspector: Inspector::new("Restart service")
            .hero(status_hero())
            .subtitle("Stop the current run of Audio and start a fresh one")
            .facts([
                Fact::new("Service", "Audio"),
                Fact::new("Status", "Active").dot(Level::Success),
                Fact::new("Start mode", "eager"),
                Fact::new("Retained", "4 B"),
            ])
            .related(related(
                "Runs",
                vec![
                    RelatedRow::new("Run 3")
                        .lead(IconName::GlyphDots)
                        .meta(Meta::text("since 09:02").dot(Level::Success)),
                    RelatedRow::new("Run 2")
                        .lead(IconName::GlyphDots)
                        .meta(Meta::text("08:58 to 09:02").dot(Level::Muted)),
                ],
            )),
        menu: None,
        act: act(&["Services", "Audio"], None, "Run"),
    })
}

fn metric(title: &'static str, level: Option<f32>, value: &'static str) -> Line {
    let meta = Meta::text(value);
    row_with(
        IconName::GlyphPie,
        title,
        match level {
            Some(level) => meta.meter(level),
            None => meta,
        },
    )
}

pub fn system_info(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphPie, "System Info"),
        query: "",
        placeholder: "Filter metrics...",
        trailing: Trailing::Count("7 metrics"),
        index: vec![
            Line::Header("Metrics", "5"),
            selected(metric("CPU", Some(0.02), "2%")),
            metric("Memory", Some(0.6), "60%"),
            metric("Swap", Some(0.04), "4%"),
            metric("Temperature", Some(0.57), "57 °C"),
            metric("Network", None, "1.6 MB/s / 3 KB/s"),
            Line::Header("Disks", "2"),
            metric("/", Some(0.65), "65%"),
            metric("/boot", Some(0.07), "7%"),
        ],
        inspector: Inspector::new("CPU")
            .hero(Hero::Metric {
                level: 0.02,
                reading: "2%".into(),
                summary: "peak 31% · avg 6%".into(),
                history: [7., 11., 19., 12., 7., 5., 4., 9., 5., 4., 5., 4.]
                    .map(|height: f32| height - 4.)
                    .to_vec(),
            })
            .subtitle("Processor load")
            .fact("Load", "2%")
            .fact("Package", "57 °C")
            .fact("Peak 60 s", "31%")
            .fact("Average 60 s", "6%"),
        menu: None,
        // CPU has no action, so no CTA; Copy IP is Network's.
        act: ActionBar::new(vec!["System Info".into()]),
    })
}

fn noop() -> ui::Handler {
    std::rc::Rc::new(|_, _| {})
}

pub fn media(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphCapsule, "Media"),
        query: "",
        placeholder: "Filter players...",
        trailing: Trailing::Count("2 players"),
        index: vec![
            Line::Header("Players", "2"),
            selected(detail(
                row_with(
                    Lead::Icon(IconName::Spotify.into()),
                    "Spotify",
                    Meta::text("playing").dot(Level::Success),
                ),
                "Contact",
            )),
            detail(
                row_with(
                    Lead::Icon(IconName::Firefox.into()),
                    "Firefox",
                    Meta::text("paused").dot(Level::Accent),
                ),
                "YouTube",
            ),
        ],
        inspector: Inspector::new("Contact")
            .hero(Hero::Media {
                cover: Lead::picture(|_, cx| {
                    let p = cx.theme().palette;
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(p.base09)
                        .child(
                            div()
                                .size(px(64.))
                                .rounded_full()
                                .bg(p.base08)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(div().size(px(12.)).rounded_full().bg(p.base00)),
                        )
                        .into_any_element()
                }),
                title: "Contact".into(),
                subtitle: "Daft Punk · Random Access Memories".into(),
                progress: Some((0.42, "2:41".into(), "6:21".into())),
                playing: true,
                controls: Some(MediaControls {
                    previous: noop(),
                    toggle: noop(),
                    next: noop(),
                }),
            })
            .subtitle("Daft Punk · Random Access Memories")
            .fact("Player", "Spotify")
            .facts([Fact::new("Status", "Playing").dot(Level::Success)])
            .fact("Position", "2:41 / 6:21")
            .fact("Volume", "100%")
            .related(related(
                "Actions",
                vec![
                    related_row(IconName::Pause, "Pause", "enter"),
                    related_row(IconName::SkipForward, "Next Track", "shift enter"),
                    related_row(IconName::SkipBack, "Previous Track", ""),
                ],
            )),
        menu: None,
        act: act(&["Media"], Some("Next Track"), "Pause"),
    })
}

pub fn clipboard(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphDash, "Clipboard"),
        query: "",
        placeholder: "Search clipboard...",
        trailing: Trailing::Facets(vec![("All", "24"), ("Text", "19"), ("Images", "5")], 0),
        index: vec![
            Line::Header("Today", "6"),
            selected(row(
                IconName::GlyphDash,
                "cargo run --release -p app",
                "now",
            )),
            detail(
                row(IconName::GlyphEllipse, "field.png", "2 m"),
                "2560 × 1440",
            ),
            row(
                IconName::GlyphDash,
                "github.com/andre-brandao/gpui-shell",
                "8 m",
            ),
            row(Lead::Swatch(rgb(0x8a67bd).into()), "#8A67BD", "15 m"),
            row(
                IconName::GlyphDash,
                "fn render(&mut self, window: &mut Window)",
                "1 h",
            ),
            row(
                IconName::GlyphDash,
                "Meeting moved to Thursday 10:00",
                "2 h",
            ),
            Line::Header("Yesterday", "18"),
            row(
                IconName::GlyphDash,
                "nix develop --command cargo clippy",
                "1 d",
            ),
            detail(
                row(IconName::GlyphEllipse, "dusk.png", "1 d"),
                "2560 × 1440",
            ),
        ],
        inspector: Inspector::new("Text")
            .hero(Hero::Text("cargo run --release -p app".into()))
            .subtitle("Copied just now")
            .fact("Characters", "26")
            .fact("Lines", "1")
            .fact("Copied", "just now")
            .fact("Type", "text")
            .related(related(
                "Actions",
                vec![
                    related_row(IconName::Clipboard, "Paste", "enter"),
                    related_row(IconName::Copy, "Copy to Clipboard", "shift enter"),
                    related_row(IconName::Trash, "Delete Entry", "ctrl shift X"),
                    related_row(IconName::Trash, "Clear History", "ctrl shift D"),
                ],
            )),
        menu: None,
        act: act(&["Clipboard"], Some("Copy to Clipboard"), "Paste"),
    })
}

/// The longest link that the shell offers to open, with a mark at its end.
fn long_link() -> SharedString {
    let mut link = String::from("https://example.org/tickets/summer-festival?");
    for ix in 0.. {
        let next = format!("field{ix}=value-{ix}&");
        if link.len() + next.len() > 591 {
            break;
        }
        link.push_str(&next);
    }
    link.extend(std::iter::repeat_n('x', 591 - link.len()));
    link.push_str("&end=here");
    link.into()
}

pub fn qr_link(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphTarget, "Capture"),
        query: "",
        placeholder: "Capture the screen…",
        trailing: Trailing::Count("7 items"),
        index: vec![
            Line::Header("QR codes", "1"),
            selected(row(IconName::Link, "example.org", "")),
            Line::Header("Capture", "6"),
            row(IconName::Camera, "Screenshot Region", ""),
            row(IconName::Maximize, "Scan QR Code", ""),
            row(IconName::FileText, "Text from Screen", ""),
            row(IconName::Palette, "Pick Colour", ""),
            row(IconName::Square, "Record Region", ""),
            row(IconName::ScreenShare, "Record Screen", ""),
        ],
        inspector: Inspector::new("Link")
            .hero(Hero::Text(long_link()))
            .fact("Host", "example.org")
            .fact("Characters", "600")
            .related(related(
                "Actions",
                vec![
                    related_row(IconName::ExternalLink, "Open Link", "enter"),
                    related_row(IconName::Copy, "Copy to Clipboard", "shift enter"),
                ],
            )),
        menu: None,
        act: act(&["Capture"], Some("Copy to Clipboard"), "Open Link"),
    })
}

fn option(label: &'static str, current: bool) -> RelatedRow<()> {
    if current {
        RelatedRow::new(label)
            .lead(Lead::Glyph(IconName::GlyphCircle, Some(Color::Accent)))
            .meta(Meta::text("current").accent())
    } else {
        RelatedRow::new(label)
            .lead(IconName::GlyphRing)
            .meta(Meta::text("Use"))
    }
}

/// The default bar as profile `name` leaves it.
fn profile_bar(name: &str) -> Hero {
    let profile = ui::profiles().iter().find(|p| p.name == name);
    Hero::Bar(BarSpec::default(), profile)
}

fn profile_inspector(key: &'static str) -> Inspector {
    Inspector::new("Profile")
        .hero(profile_bar("Floating"))
        .tag("Floating", Level::Muted)
        .subtitle(
            "A full set of sizes, corners and motion, plus the bar's style and chrome. \
             Widgets and their order are kept",
        )
        .fact("Key", key)
        .fact("Value", "Floating")
        .fact("Default", "Floating")
        .fact("File", "theme.toml")
        .fact("File", "config.toml")
        .related(
            Related::new("Value").rows(
                ui::profiles()
                    .iter()
                    .map(|p| option(p.name, p.name == "Floating")),
            ),
        )
}

fn setting(title: &'static str, meta: &'static str) -> Line {
    row(IconName::GlyphHash, title, meta)
}

pub fn config(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphHash, "Config"),
        query: "",
        placeholder: "Search settings...",
        trailing: Trailing::Count("8 sections"),
        index: vec![
            Line::Header("Sections", "8"),
            selected(setting("Profile", "Floating")),
            setting("Bar", "32 px"),
            setting("Launcher", "1 setting"),
            setting("Dock", "40 px"),
            setting("Frame", "1 setting"),
            setting("Notifications", "420 px"),
            setting("Control center", "3 commands"),
            setting("On-screen display", "1 setting"),
        ],
        inspector: profile_inspector("profile"),
        menu: None,
        act: act(&["Config"], Some("Reset to default"), "Choose"),
    })
}

pub fn config_section(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphHash, "Config"),
        query: "",
        placeholder: "Search settings...",
        trailing: Trailing::Count("5 settings"),
        index: vec![
            Line::Header("Profile", "1"),
            selected(setting("Profile", "Floating")),
            Line::Header("Widgets", "2"),
            setting("Layout", "3 slots"),
            setting("Widget settings", "8 settings"),
            Line::Header("Placement", "2"),
            setting("Position and style", "top"),
            setting("Size", "32 px"),
        ],
        inspector: profile_inspector("bar.profile"),
        menu: None,
        act: act(&["Config", "Bar"], Some("Reset to default"), "Choose"),
    })
}

pub fn config_choice(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| {
        let calm = ui::profiles().iter().find(|p| p.name == "Calm").unwrap();
        State {
            scope: (IconName::GlyphHash, "Config"),
            query: "",
            placeholder: "Filter options...",
            trailing: Trailing::Count("6 options"),
            index: std::iter::once(Line::Header("Options", "6"))
                .chain(ui::profiles().iter().map(|p| {
                    let line = if p.name == "Floating" {
                        row_with(
                            Lead::Glyph(IconName::GlyphCircle, Some(Color::Accent)),
                            p.name,
                            Meta::text("current").accent(),
                        )
                    } else {
                        row(IconName::GlyphRing, p.name, "")
                    };
                    let line = detail(line, p.description);
                    if p.name == calm.name {
                        selected(line)
                    } else {
                        line
                    }
                }))
                .collect(),
            inspector: Inspector::new(calm.name)
                .hero(profile_bar(calm.name))
                .subtitle(calm.description)
                .fact("Key", "bar.profile")
                .fact("Option", calm.name)
                .fact("Current", "no")
                .fact("File", "theme.toml")
                .fact("File", "config.toml")
                .related(related(
                    "Pending",
                    vec![related_row(
                        IconName::GlyphHash,
                        "bar.style = bubbles",
                        "not saved",
                    )],
                )),
            menu: None,
            act: act(&["Config", "Bar", "Profile"], Some("Save"), "Select"),
        }
    })
}

/// A section's preview, drawn as `;cfg` draws it: the shell's bar at
/// miniature scale, from the workbench's profile.
pub fn config_preview(_: &mut Window, cx: &mut App) -> AnyView {
    build(cx, |_| State {
        scope: (IconName::GlyphHash, "Config"),
        query: "",
        placeholder: "Search settings...",
        trailing: Trailing::Count("5 settings"),
        index: vec![
            Line::Header("Profile", "1"),
            setting("Profile", "Floating"),
            Line::Header("Widgets", "2"),
            setting("Layout", "3 slots"),
            setting("Widget settings", "8 settings"),
            Line::Header("Placement", "2"),
            selected(setting("Position and style", "top")),
            setting("Size", "32 px"),
        ],
        inspector: Inspector::new("Position and style")
            .hero(Hero::custom(|_, cx| {
                let spec = super::bar_states::spec(cx);
                ui::patterns::preview::captioned(
                    ui::patterns::preview::screen(cx).child(ui::patterns::preview::bar(
                        spec,
                        px(0.),
                        cx.theme().clone(),
                        1.,
                    )),
                    format!("{:?} · {}", spec.edge, spec.style),
                )
            }))
            .subtitle("Where the bar sits and how it meets the screen")
            .fact("Key", "bar.position")
            .fact("File", "config.toml"),
        menu: None,
        act: act(&["Config", "Bar"], Some("Reset to default"), "Choose"),
    })
}
