use gpui::{Div, ElementId, Global, Pixels, Size, Stateful, div};
use ui::patterns::bar::parts;
use ui::patterns::frame::{self, FrameSides};
use ui::patterns::{BarEdge, BarSpec, BarSurface, Chrome, IslandMember, ScreenFrame};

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
    recording: Option<&'static str>,
    privacy: &'static [IconName],
    battery: (Option<IconName>, IconName, u32, Level),
    unread: usize,
}

const DEFAULT: Fixture = Fixture {
    workspaces: 5,
    active: 3,
    window: (IconName::SquareTerminal, "Ghostty", "~/src/gpui-shell"),
    media: None,
    tray: &[IconName::Inbox, IconName::Folder, IconName::Moon],
    recording: None,
    privacy: &[],
    battery: (None, IconName::BatteryFull, 99, Level::Neutral),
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
    recording: Some("1:05"),
    privacy: &[IconName::Mic],
    battery: (
        Some(IconName::Leaf),
        IconName::BatteryLow,
        12,
        Level::Warning,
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
            ui::format::percent(value)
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
        .child(parts::stat(ctx, IconName::Cpu, percent(12), Level::Neutral))
        .child(parts::stat(
            ctx,
            IconName::MemoryStick,
            percent(38),
            Level::Neutral,
        ));
    let (icon, app, title) = fixture.window;
    let window = parts::window_title(ctx, Some(icon), Some(app.into()), title.into());
    let (track, artist) = fixture.media.unwrap_or_default();
    let media = parts::media(
        ctx,
        true,
        Some(track.into()),
        Some(artist.into()),
        IconName::Play,
        px(parts::MEDIA_MAX_WIDTH),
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
    let recording = fixture.recording.map(|time| parts::recording(ctx, time));
    let start_chip = recording.is_some() || !fixture.privacy.is_empty();
    let status = parts::icon_row(ctx).children(recording).child(status);
    let status_chrome = Chrome::STATUS.with_chips(start_chip, tone != Level::Neutral);
    let clock: Vec<String> = if vertical {
        vec!["14".into(), "32".into()]
    } else {
        vec!["Mon 19 Oct  14:32".into()]
    };
    let bell = parts::bell(ctx, IconName::Bell, fixture.unread, 0);

    spec.surface(ctx, cx.theme().tokens())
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

/// The least screen a bar is drawn on: the one the Figma states were drawn on.
pub const SCREEN: Size<Pixels> = Size {
    width: px(2560.),
    height: px(1440.),
};

/// The default fixture on `spec`, for the bar and screen frame stories.
pub fn surface(spec: BarSpec, cx: &App) -> BarSurface {
    bar(&DEFAULT, spec, cx)
}

/// `bar` in the window the shell opens for `spec`, past the frame's band
/// when it is framed, on a screen at least [`SCREEN`] long that scrolls when
/// the card is shorter and fills it when it is longer.
pub fn on_screen(id: impl Into<ElementId>, spec: BarSpec, bar: BarSurface) -> Stateful<Div> {
    let vertical = spec.edge.is_vertical();
    let (gap, thickness) = spec.fit(f32::INFINITY);
    let band = if spec.framed {
        px(frame::band(|_| f32::INFINITY))
    } else {
        px(0.)
    };
    // A framed bar is one side of the frame: room for the hole's corners and the far band.
    let depth = if spec.framed {
        px(gap + thickness) + Radius::BarFrame.pixels() * 2. + band
    } else {
        px(gap + thickness)
    };
    let screen = div()
        .relative()
        .flex_none()
        .when(spec.framed, |screen| {
            let sides = FrameSides::new(band, Some((spec.edge, px(thickness))), None);
            screen.child(
                div()
                    .absolute()
                    .size_full()
                    .child(ScreenFrame::new(sides).bar_border(spec.show_border)),
            )
        })
        .child(spec.window(band, 1.).child(bar));
    if vertical {
        div()
            .id(id)
            .h_full()
            .overflow_y_scroll()
            .child(screen.w(depth).h_full().min_h(SCREEN.height))
    } else {
        div()
            .id(id)
            .w_full()
            .overflow_x_scroll()
            .child(screen.h(depth).w_full().min_w(SCREEN.width))
    }
}

/// One Figma state on the workbench's bar.
pub struct BarState {
    fixture: &'static Fixture,
    vertical: bool,
}

impl Render for BarState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let edge = if self.vertical {
            BarEdge::Left
        } else {
            BarEdge::Top
        };
        let spec = BarSpec { edge, ..spec(cx) };
        on_screen("bar-screen", spec, bar(self.fixture, spec, cx))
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
