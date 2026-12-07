use gpui::{AnyElement, Global, div};
use ui::patterns::bar::parts;
use ui::patterns::{BarEdge, BarSpec, BarSurface, BatteryTone, Chrome, IslandMember};

use crate::prelude::*;

/// The bar keys the workbench's profile picker set, beside its tokens.
struct WorkbenchBar(BarSpec);

impl Global for WorkbenchBar {}

/// The bar the stories draw: the workbench's, else a fresh config's.
pub fn spec(cx: &App) -> BarSpec {
    cx.try_global::<WorkbenchBar>()
        .map_or_else(BarSpec::default, |bar| bar.0)
}

// Only the workbench binary picks a spec; the story binary shares this module.
#[allow(dead_code)]
pub fn set_spec(spec: BarSpec, cx: &mut App) {
    cx.set_global(WorkbenchBar(spec));
    cx.refresh_windows();
}

struct Fixture {
    workspaces: i32,
    active: i32,
    window: (IconName, &'static str, &'static str),
    media: Option<(&'static str, &'static str)>,
    tray: &'static [IconName],
    privacy: &'static [IconName],
    battery: (Option<IconName>, IconName, u32, BatteryTone),
    unread: usize,
}

const DEFAULT: Fixture = Fixture {
    workspaces: 5,
    active: 3,
    window: (IconName::SquareTerminal, "Ghostty", "~/src/gpui-shell"),
    media: None,
    tray: &[IconName::Inbox, IconName::Folder, IconName::Moon],
    privacy: &[],
    battery: (None, IconName::BatteryFull, 99, BatteryTone::Normal),
    unread: 0,
};

const BUSY: Fixture = Fixture {
    workspaces: 10,
    active: 3,
    window: (
        IconName::Globe,
        "Firefox",
        "gpui-shell/crates/app/src/bar/modules/active_window/mod.rs at main · elwqnn/gpui-shell — Mozilla Firefox",
    ),
    media: Some(("Roygbiv", "Boards of Canada")),
    tray: &[
        IconName::Inbox,
        IconName::Folder,
        IconName::Moon,
        IconName::HardDrive,
        IconName::Gamepad,
        IconName::Palette,
    ],
    privacy: &[IconName::Mic],
    battery: (
        Some(IconName::Leaf),
        IconName::BatteryLow,
        12,
        BatteryTone::Low,
    ),
    unread: 3,
};

/// A window titled after its app shows the name once.
const PAIRS: Fixture = Fixture {
    active: 2,
    window: (IconName::Globe, "Claude", "Claude"),
    ..BUSY
};

/// The bar as `Bar::render` lays it out: the stock layout through the
/// same `parts::section` and chrome, from fixture data in place of the services.
fn bar(fixture: &Fixture, spec: BarSpec, cx: &App) -> BarSurface {
    let vertical = spec.edge.is_vertical();
    let ctx = spec.ctx(cx.theme());
    let ctx = &ctx;
    let percent = |value: u32| {
        if vertical {
            value.to_string()
        } else {
            ui::format_percent(value)
        }
    };

    let launcher = parts::launcher_button(ctx, IconName::GlyphQuatrefoil);
    let workspaces = (1..=fixture.workspaces).fold(parts::workspace_strip(ctx), |strip, n| {
        strip.child(parts::workspace_cell(
            ctx,
            ("workspace", n as usize),
            n,
            n == fixture.active,
            false,
        ))
    });
    let stats = parts::stats(ctx)
        .child(parts::stat(ctx, IconName::Cpu, percent(12), None))
        .child(parts::stat(ctx, IconName::MemoryStick, percent(38), None));
    let (icon, app, title) = fixture.window;
    let window = parts::window_title(ctx, Some(icon), Some(app.into()), title.into());
    let (track, artist) = fixture.media.unwrap_or_default();
    let media = parts::media(
        ctx,
        true,
        Some(track.into()),
        Some(artist.into()),
        IconName::Play,
        px(220.),
    );
    let tray = fixture.tray.iter().fold(parts::icon_row(ctx), |row, name| {
        row.child(parts::icon(ctx, *name, ctx.ink.muted))
    });
    let (profile, battery_icon, charge, tone) = fixture.battery;
    let battery = parts::battery(
        ctx,
        profile,
        Some(battery_icon),
        Some(percent(charge).into()),
        tone,
    );
    let status = parts::status(
        ctx,
        fixture.privacy,
        &[IconName::Wifi, IconName::Volume, IconName::Bluetooth],
        Some(battery),
    );
    let status_chrome =
        Chrome::STATUS.with_chips(!fixture.privacy.is_empty(), tone != BatteryTone::Normal);
    let clock: Vec<String> = if vertical {
        vec!["14".into(), "32".into()]
    } else {
        vec!["Mon 19 Oct  14:32".into()]
    };
    let bell = parts::bell(ctx, IconName::Bell, fixture.unread, 0);

    spec.surface(ctx)
        .start(parts::section(
            ctx,
            vec![
                vec![IslandMember::new(launcher, Chrome::LAUNCHER)],
                vec![IslandMember::new(workspaces, Chrome::WORKSPACES)],
                vec![IslandMember::new(stats, Chrome::STATS)],
            ],
            false,
        ))
        .center(parts::section(
            ctx,
            vec![vec![IslandMember::new(window, Chrome::TITLE)]],
            true,
        ))
        .end(parts::section(
            ctx,
            vec![
                vec![IslandMember::new(
                    media,
                    Chrome::MEDIA.hidden(fixture.media.is_none()),
                )],
                vec![
                    IslandMember::new(tray, Chrome::TRAY),
                    IslandMember::new(parts::layout_code(ctx, "US"), Chrome::LAYOUT),
                ],
                vec![IslandMember::new(status, status_chrome)],
                vec![
                    IslandMember::new(parts::clock(ctx, &clock), Chrome::CLOCK),
                    IslandMember::new(bell, Chrome::BELL),
                ],
            ],
            false,
        ))
}

/// The screen the bar states were drawn on.
const SCREEN: (f32, f32) = (2560., 1440.);

/// The default top bar, for the "Shell Patterns" bar story.
pub fn sample(cx: &App) -> AnyElement {
    let spec = BarSpec::default();
    div()
        .w_full()
        .h(px(spec.fit(f32::INFINITY).1))
        .child(bar(&DEFAULT, spec, cx))
        .into_any_element()
}

/// The default fixture on `spec`, for the screen frame stories.
pub fn surface(spec: BarSpec, cx: &App) -> BarSurface {
    bar(&DEFAULT, spec, cx)
}

/// One Figma state at its design size. A window smaller than the bar shows
/// it as equal slices side by side, each a 1:1 crop of the whole.
pub struct BarState {
    fixture: &'static Fixture,
    vertical: bool,
}

impl Render for BarState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let edge = if self.vertical {
            BarEdge::Left
        } else {
            BarEdge::Top
        };
        let spec = BarSpec { edge, ..spec(cx) };
        // The window the shell opens: `gap` in from every screen edge.
        let (gap, thickness) = spec.fit(f32::INFINITY);
        let length = if self.vertical { SCREEN.1 } else { SCREEN.0 };
        let viewport = window.viewport_size();
        let room = f32::from(if self.vertical {
            viewport.height
        } else {
            viewport.width
        });
        let slices = (length / room.max(1.)).ceil().max(1.) as usize;
        let step = (length / slices as f32).ceil();
        let slice = |ix: usize| {
            let along = px(gap - step * ix as f32);
            let (long, across) = (px(length - 2. * gap), px(thickness));
            let whole = div()
                .absolute()
                .map(|el| {
                    if self.vertical {
                        el.w(across).h(long).top(along).left(px(gap))
                    } else {
                        el.w(long).h(across).left(along).top(px(gap))
                    }
                })
                .child(bar(self.fixture, spec, cx));
            let depth = px(thickness + gap);
            div()
                .relative()
                .flex_none()
                .overflow_hidden()
                .map(|el| {
                    if self.vertical {
                        el.w(depth).h(px(step))
                    } else {
                        el.w(px(step)).h(depth)
                    }
                })
                .child(whole)
        };
        div()
            .flex()
            .map(|el| if self.vertical { el } else { el.flex_col() })
            .children((0..slices).map(slice))
    }
}

fn view(fixture: &'static Fixture, vertical: bool, cx: &mut App) -> AnyView {
    cx.new(|_| BarState { fixture, vertical }).into()
}

pub fn top_default(_window: &mut Window, cx: &mut App) -> AnyView {
    view(&DEFAULT, false, cx)
}

pub fn top_busy(_window: &mut Window, cx: &mut App) -> AnyView {
    view(&BUSY, false, cx)
}

pub fn left_default(_window: &mut Window, cx: &mut App) -> AnyView {
    view(&DEFAULT, true, cx)
}

pub fn left_busy(_window: &mut Window, cx: &mut App) -> AnyView {
    view(&BUSY, true, cx)
}

pub fn top_busy_pairs(_window: &mut Window, cx: &mut App) -> AnyView {
    view(&PAIRS, false, cx)
}
