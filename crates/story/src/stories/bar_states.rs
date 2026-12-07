use gpui::{AnyElement, div};
use ui::patterns::bar::parts;
use ui::patterns::{BarCtx, BarEdge, BarShape, BarSurface, BatteryTone, IslandEnds, IslandMember};

use crate::prelude::*;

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
/// same `parts::section`, from fixture data in place of the services.
fn bar(fixture: &Fixture, vertical: bool, cx: &App) -> BarSurface {
    let ctx = BarCtx::islands(vertical, cx.theme());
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
    let status_ends =
        IslandEnds::STATUS.with_chips(!fixture.privacy.is_empty(), tone != BatteryTone::Normal);
    let clock: Vec<String> = if vertical {
        vec!["14".into(), "32".into()]
    } else {
        vec!["Mon 19 Oct  14:32".into()]
    };
    let bell = parts::bell(ctx, IconName::Bell, fixture.unread, 0);

    BarSurface::new(if vertical {
        BarEdge::Left
    } else {
        BarEdge::Top
    })
    .shape(BarShape::Islands)
    .padding(ctx.end_padding)
    .inset(ctx.segment.inset)
    .segment_gap(ctx.segment.gap)
    .start(parts::section(
        ctx,
        vec![
            vec![
                IslandMember::new(launcher, IslandEnds::STATUS)
                    .bare()
                    .interactive(),
            ],
            vec![IslandMember::new(workspaces, IslandEnds::WORKSPACES)],
            vec![IslandMember::new(stats, IslandEnds::STATS).interactive()],
        ],
        false,
    ))
    .center(parts::section(
        ctx,
        vec![vec![IslandMember::new(window, IslandEnds::TITLE)]],
        true,
    ))
    .end(parts::section(
        ctx,
        vec![
            vec![
                IslandMember::new(media, IslandEnds::MEDIA)
                    .interactive()
                    .hidden(fixture.media.is_none()),
            ],
            vec![
                IslandMember::new(tray, IslandEnds::ICONS),
                IslandMember::new(parts::layout_code(ctx, "US"), IslandEnds::ICONS).interactive(),
            ],
            vec![IslandMember::new(status, status_ends).interactive()],
            vec![
                IslandMember::new(parts::clock(ctx, &clock), IslandEnds::CLOCK),
                IslandMember::new(bell, IslandEnds::CHIP)
                    .chip()
                    .interactive(),
            ],
        ],
        false,
    ))
}

const TOP: (f32, f32) = (2560., 60.);
const LEFT: (f32, f32) = (60., 1440.);

/// The default top bar, for the "Shell Patterns" bar story.
pub fn sample(cx: &App) -> AnyElement {
    div()
        .w_full()
        .h(px(TOP.1))
        .child(bar(&DEFAULT, false, cx))
        .into_any_element()
}

/// The default top bar as the floating bar the screen frame stories put on it.
pub fn islands(cx: &App) -> BarSurface {
    bar(&DEFAULT, false, cx)
}

/// One Figma state at its design size. A window smaller than the bar shows
/// it as equal slices side by side, each a 1:1 crop of the whole.
pub struct BarState {
    fixture: &'static Fixture,
    vertical: bool,
}

impl Render for BarState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (width, height) = if self.vertical { LEFT } else { TOP };
        let viewport = window.viewport_size();
        let (length, room) = if self.vertical {
            (height, f32::from(viewport.height))
        } else {
            (width, f32::from(viewport.width))
        };
        let slices = (length / room.max(1.)).ceil().max(1.) as usize;
        let step = (length / slices as f32).ceil();
        let slice = |ix: usize| {
            let offset = px(-(step * ix as f32));
            let whole = div()
                .absolute()
                .w(px(width))
                .h(px(height))
                .map(|el| {
                    if self.vertical {
                        el.top(offset)
                    } else {
                        el.left(offset)
                    }
                })
                .child(bar(self.fixture, self.vertical, cx));
            div()
                .relative()
                .flex_none()
                .overflow_hidden()
                .map(|el| {
                    if self.vertical {
                        el.w(px(width)).h(px(step))
                    } else {
                        el.w(px(step)).h(px(height))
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
