//! Every shell window: what kind it is ([`SurfaceKind`]), where it goes
//! ([`Placement`]) and what is open ([`ShellWindows`]). [`PanelHost`] sizes a
//! [`PanelSize`] panel to its content before painting it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use futures_signals::signal::{Mutable, Signal};
use gpui::{
    AnyElement, AnyWindowHandle, App, AvailableSpace, Bounds, Context, DisplayId, Div, ElementId,
    Entity, EntityId, FocusHandle, Global, Pixels, PlatformDisplay, Point, Render, Role,
    SharedString, Size, Stateful, Task, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div,
    layer_shell::*,
    point,
    popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions},
    prelude::*,
    px, size,
};
use serde::{Deserialize, Serialize};
use services::{Latest, extensions::visible};
use ui::patterns::BarEdge;
use ui::{ActiveTheme, Tooltip, dimension};

use crate::dock::config::DockAlign;
use crate::keybinds::{Cancel, FocusNext, FocusPrev};

/// Behaviour shared by every panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelsConfig {
    /// Close the open panel when you click anywhere outside it. That click
    /// is not passed on to what is underneath.
    pub close_on_click_outside: bool,
}

impl Default for PanelsConfig {
    fn default() -> Self {
        Self {
            close_on_click_outside: true,
        }
    }
}

// ============================================================================
// Kinds of window
// ============================================================================

/// The outputs a kind of window opens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Displays {
    All,
    Primary,
    /// The one the compositor picks, or the one it is asked for.
    Focused,
}

/// What every window of one kind shares.
#[derive(Debug, Clone, Copy)]
pub struct SurfaceKind {
    /// For logs, and the key a singleton is tracked by.
    pub name: &'static str,
    /// Layer-shell namespace; the app id is `gpuishell-` and this, but for
    /// panels (see [`PanelId::app_id`]).
    pub namespace: &'static str,
    pub layer: Layer,
    pub keyboard: KeyboardInteractivity,
    pub displays: Displays,
    /// One window at a time, per display when on all of them.
    pub singleton: bool,
    /// Display only: clicks go to the window below.
    pub click_through: bool,
}

impl SurfaceKind {
    pub const BAR: Self = Self {
        name: "bar",
        namespace: "bar",
        layer: Layer::Top,
        keyboard: KeyboardInteractivity::None,
        displays: Displays::All,
        singleton: false,
        click_through: false,
    };
    pub const DOCK: Self = Self {
        name: "dock",
        namespace: "dock",
        ..Self::BAR
    };
    pub const FRAME: Self = Self {
        name: "frame",
        namespace: "frame",
        ..Self::BAR
    };
    /// Hyprland lays out exclusive zones by layer, niri by creation order:
    /// Bottom, opened first, puts the strips before the bar and the dock
    /// either way, so those sit inside the bands.
    pub const FRAME_STRIP: Self = Self {
        name: "frame exclusion strip",
        namespace: "frame-exclusion",
        layer: Layer::Bottom,
        click_through: true,
        ..Self::BAR
    };
    pub const OSD: Self = Self {
        name: "OSD",
        namespace: "osd",
        layer: Layer::Overlay,
        displays: Displays::Focused,
        singleton: true,
        click_through: true,
        ..Self::BAR
    };
    /// See [`Pulse`](crate::launcher::modules::capture::record::Pulse).
    pub const PULSE: Self = Self {
        name: "recording pulse",
        namespace: "recording-pulse",
        layer: Layer::Overlay,
        click_through: true,
        ..Self::BAR
    };
    pub const POPUP: Self = Self {
        name: "notification popup",
        namespace: "notification-popup",
        layer: Layer::Overlay,
        singleton: true,
        ..Self::BAR
    };
    pub const LAUNCHER: Self = Self {
        name: "launcher",
        namespace: "launcher",
        layer: Layer::Overlay,
        keyboard: KeyboardInteractivity::Exclusive,
        displays: Displays::Focused,
        singleton: true,
        click_through: false,
    };
    pub const PANEL: Self = Self {
        name: "panel",
        namespace: "panel",
        keyboard: KeyboardInteractivity::OnDemand,
        ..Self::LAUNCHER
    };

    fn single_key(&self, display_id: Option<DisplayId>) -> Option<SingleKey> {
        let display_id = display_id.filter(|_| self.displays != Displays::Focused);
        self.singleton.then_some((self.name, display_id))
    }
}

type SingleKey = (&'static str, Option<DisplayId>);

/// Where one window goes on its output.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Placement {
    pub size: Size<Pixels>,
    pub anchor: Anchor,
    /// Top, right, bottom, left.
    pub margin: Option<(Pixels, Pixels, Pixels, Pixels)>,
    pub exclusive_zone: Option<Pixels>,
}

/// The anchor that puts a window on `edge`: along it at `align`, or across
/// all of it without one.
pub fn edge_anchor(edge: BarEdge, align: Option<DockAlign>) -> Anchor {
    let (edge, start, end) = match edge {
        BarEdge::Left => (Anchor::LEFT, Anchor::TOP, Anchor::BOTTOM),
        BarEdge::Right => (Anchor::RIGHT, Anchor::TOP, Anchor::BOTTOM),
        BarEdge::Top => (Anchor::TOP, Anchor::LEFT, Anchor::RIGHT),
        BarEdge::Bottom => (Anchor::BOTTOM, Anchor::LEFT, Anchor::RIGHT),
    };
    match align {
        None => edge | start | end,
        Some(DockAlign::Start) => edge | start,
        Some(DockAlign::Center) => edge,
        Some(DockAlign::End) => edge | end,
    }
}

/// The options every shell window opens with.
pub fn window_options(
    kind: &SurfaceKind,
    display_id: Option<DisplayId>,
    placement: Placement,
) -> WindowOptions {
    WindowOptions {
        display_id,
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            placement.size,
        ))),
        app_id: Some(format!("gpuishell-{}", kind.namespace)),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: kind.namespace.to_string(),
            layer: kind.layer,
            anchor: placement.anchor,
            exclusive_zone: placement.exclusive_zone,
            margin: placement.margin,
            keyboard_interactivity: kind.keyboard,
            ..Default::default()
        }),
        focus: kind.keyboard != KeyboardInteractivity::None,
        ..Default::default()
    }
}

// ============================================================================
// Panel sizing and placement
// ============================================================================

/// The panels; only one is open at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelId {
    Calendar,
    ControlCenter,
    Mpris,
    NotificationCenter,
    /// The menu of the tray item with this name.
    Tray(String),
    /// The right-click menu of the dock item with this key.
    DockMenu(String),
}

impl PanelId {
    fn kind(&self) -> SurfaceKind {
        let namespace = match self {
            Self::Calendar => "calendar",
            Self::ControlCenter => "control-center",
            Self::Mpris => "mpris-panel",
            Self::NotificationCenter => "notification-center",
            Self::Tray(_) => "systray-menu",
            Self::DockMenu(_) => "dock-context-menu",
        };
        SurfaceKind {
            namespace,
            ..SurfaceKind::PANEL
        }
    }

    /// What a screen reader calls the panel.
    fn name(&self) -> &'static str {
        match self {
            Self::Calendar => "Calendar",
            Self::ControlCenter => "Control center",
            Self::Mpris => "Media players",
            Self::NotificationCenter => "Notifications",
            Self::Tray(_) => "Tray menu",
            Self::DockMenu(_) => "Dock menu",
        }
    }

    /// The app id panels had before [`SurfaceKind`], which compositor rules match.
    fn app_id(&self) -> String {
        let id = match self {
            Self::Calendar => "calendar".into(),
            Self::ControlCenter => "control-center".into(),
            Self::Mpris => "mpris".into(),
            Self::NotificationCenter => "notification-center".into(),
            Self::Tray(name) => format!("systray-{name}"),
            Self::DockMenu(key) => format!("dock-context-{key}"),
        };
        format!("gpuishell-panel-{id}")
    }
}

/// What a bar panel opens under: a click, or a widget's island.
#[derive(Debug, Clone, Copy)]
pub enum PanelAnchor {
    Click(Point<Pixels>),
    /// Near a screen edge, the panel lines up with the island.
    Island(Bounds<Pixels>),
}

impl PanelAnchor {
    /// Centred on the widget, wherever the click was.
    pub fn centre(widget: Bounds<Pixels>) -> Self {
        Self::Click(widget.center())
    }
}

/// How a panel window is sized: its width and a height cap the content
/// fits under. Read again on every render, so a theme reload that changes
/// the tokens behind it resizes an open panel.
#[derive(Clone)]
pub struct PanelSize(Rc<dyn Fn() -> Size<Pixels>>);

impl PanelSize {
    pub fn fit_height(cap: impl Fn() -> Size<Pixels> + 'static) -> Self {
        Self(Rc::new(cap))
    }

    /// The size the window opens at: the cap.
    pub fn initial(&self) -> Size<Pixels> {
        (self.0)()
    }
}

impl std::fmt::Debug for PanelSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PanelSize").field(&self.initial()).finish()
    }
}

/// How far a panel or popup keeps from the bar and from the screen edges,
/// so it reads as part of the bar's layout rather than stuck to a corner.
pub fn panel_gaps(cx: &App) -> gpui::Edges<Pixels> {
    let bar = &crate::config::Config::global(cx).bar;
    let mut gap = gpui::Edges::all(px(bar.panel_gap()));
    *bar.position.of(&mut gap) = px(bar.panel_drop());
    gap
}

/// Margins (top, right, bottom, left) that put `placed` where it is inside
/// `area`, counted from the sides `anchor` holds.
pub fn margins(
    anchor: Anchor,
    placed: Bounds<Pixels>,
    area: Bounds<Pixels>,
) -> (Pixels, Pixels, Pixels, Pixels) {
    let side = |held: Anchor, distance: Pixels| {
        if anchor.contains(held) {
            distance
        } else {
            px(0.)
        }
    };
    (
        side(Anchor::TOP, placed.top() - area.top()),
        side(Anchor::RIGHT, area.right() - placed.right()),
        side(Anchor::BOTTOM, area.bottom() - placed.bottom()),
        side(Anchor::LEFT, placed.left() - area.left()),
    )
}

/// Place a `panel` sized window against the bar on `edge`, centred on `click` (or on its
/// island) within `usable`, and anchored to the display corner nearest it.
pub fn place_panel(
    edge: BarEdge,
    click: Point<Pixels>,
    island: Option<Bounds<Pixels>>,
    panel: Size<Pixels>,
    display: Bounds<Pixels>,
    usable: Bounds<Pixels>,
) -> Placement {
    let horizontal = match edge {
        BarEdge::Left => Anchor::LEFT,
        BarEdge::Right => Anchor::RIGHT,
        _ if click.x < display.center().x => Anchor::LEFT,
        _ => Anchor::RIGHT,
    };
    let vertical = match edge {
        BarEdge::Top => Anchor::TOP,
        BarEdge::Bottom => Anchor::BOTTOM,
        _ if click.y < display.center().y => Anchor::TOP,
        _ => Anchor::BOTTOM,
    };
    let anchor = horizontal | vertical;

    // Within the usable area, or anywhere on the display when it does not fit.
    let range = |start: Pixels, end: Pixels, display_start: Pixels, display_end: Pixels| {
        let (min, max) = (f32::from(start), f32::from(end));
        if max < min {
            let (start, end) = (f32::from(display_start), f32::from(display_end));
            (start, end.max(start))
        } else {
            (min, max)
        }
    };
    let x = range(
        usable.left(),
        usable.right() - panel.width,
        display.left(),
        display.right() - panel.width,
    );
    let y = range(
        usable.top(),
        usable.bottom() - panel.height,
        display.top(),
        display.bottom() - panel.height,
    );
    let (w, h) = (f32::from(panel.width), f32::from(panel.height));
    let mut origin_x = align_to_island(
        f32::from(click.x) - w / 2.0,
        island.map(|island| (island.left().into(), island.right().into())),
        w,
        x,
    );
    let mut origin_y = align_to_island(
        f32::from(click.y) - h / 2.0,
        island.map(|island| (island.top().into(), island.bottom().into())),
        h,
        y,
    );
    match edge {
        BarEdge::Top => origin_y = y.0,
        BarEdge::Bottom => origin_y = y.1,
        BarEdge::Left => origin_x = x.0,
        BarEdge::Right => origin_x = x.1,
    }

    let placed = Bounds::new(point(px(origin_x), px(origin_y)), panel);
    Placement {
        size: panel,
        anchor,
        margin: Some(margins(anchor, placed, display)),
        exclusive_zone: None,
    }
}

/// The output the compositor has focused, matched to a gpui display by name.
fn focused_display(cx: &App) -> Option<DisplayId> {
    let state = crate::state::AppState::compositor(cx).get();
    let name = state.focused_monitor.as_deref()?;
    cx.displays()
        .iter()
        .map(|display| display.id())
        .find(|&id| {
            crate::state::monitor_for_display(Some(id), &state, cx)
                .is_some_and(|monitor| monitor.name == name)
        })
}

/// Centred on the island, unless that runs past a screen edge: then the
/// panel's edge lines up with the island's edge on that side. A bare click
/// just stops at the screen edge.
fn align_to_island(
    centred: f32,
    island: Option<(f32, f32)>,
    panel: f32,
    (min, max): (f32, f32),
) -> f32 {
    let origin = match island {
        Some((_, end)) if centred > max => end - panel,
        Some((start, _)) if centred < min => start,
        _ => centred,
    };
    origin.clamp(min, max)
}

// ============================================================================
// Fitting a window to its content
// ============================================================================

/// Frames a size is re-requested before painting at whatever was granted.
const MAX_RESIZE_ATTEMPTS: u8 = 4;

/// Resize handshake for a window that follows its content. Nothing is
/// painted until the first fit lands; later fits paint at the old size.
///
/// The request is repeated each frame: gpui applies every compositor
/// `configure`, and a stale one (the reply to the first commit) can undo a
/// single request.
#[derive(Debug, Default)]
pub struct WindowFit {
    requested: Option<Size<Pixels>>,
    attempts: u8,
    settled: bool,
}

impl WindowFit {
    /// Measure `content` at `width` and resize the window to it, within
    /// `max_height` and the output. Returns whether to paint this frame.
    pub fn fit_height(
        &mut self,
        window: &mut Window,
        cx: &mut App,
        mut content: AnyElement,
        width: Pixels,
        max_height: Pixels,
        vertical_margin: Pixels,
    ) -> bool {
        let measured = content
            .layout_as_root(
                size(AvailableSpace::Definite(width), AvailableSpace::MaxContent),
                window,
                cx,
            )
            .height;

        let mut cap = max_height;
        if let Some(display) = ShellWindows::display_bounds(cx, window) {
            let usable = display.size.height - vertical_margin;
            if usable > px(0.) {
                cap = cap.min(usable);
            }
        }
        let desired = size(width, measured.ceil().min(cap).max(px(1.)));
        self.request(window, desired)
    }

    /// Bring the window to `desired`, in whole px and never under one, with
    /// a bounded number of tries. Returns whether to paint this frame.
    pub fn request(&mut self, window: &mut Window, desired: Size<Pixels>) -> bool {
        let desired = size(
            desired.width.round().max(px(1.)),
            desired.height.round().max(px(1.)),
        );
        if window.viewport_size() == desired {
            self.settled = true;
            self.requested = Some(desired);
            self.attempts = 0;
            return true;
        }
        if self.requested != Some(desired) {
            self.requested = Some(desired);
            self.attempts = 0;
        }
        if self.attempts < MAX_RESIZE_ATTEMPTS {
            self.attempts += 1;
            window.resize(desired);
        } else {
            self.settled = true;
        }
        self.settled
    }

    /// The size the window was last asked to take.
    pub fn requested(&self) -> Option<Size<Pixels>> {
        self.requested
    }
}

/// Root view of a panel window; fits the window to the content if asked, and
/// closes on Escape unless the content takes the key first. Tab and the arrows
/// move the focus from control to control.
pub struct PanelHost<V: Render> {
    name: &'static str,
    content: Entity<V>,
    focus_handle: FocusHandle,
    size: PanelSize,
    vertical_margin: Pixels,
    fit: WindowFit,
}

impl<V: Render> Render for PanelHost<V> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cap = self.size.initial();
        let paint = self.fit.fit_height(
            window,
            cx,
            self.content.clone().into_any_element(),
            cap.width,
            cap.height,
            self.vertical_margin,
        );
        div()
            .id("panel-host")
            .role(Role::Dialog)
            .aria_label(self.name)
            .track_focus(&self.focus_handle)
            .key_context("Panel")
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .on_action(|_: &Cancel, _, cx| ShellWindows::close_panel(cx))
            .size_full()
            .when(paint, |el| el.child(self.content.clone()))
    }
}

/// The input region a window last set, so it is only sent when it changes.
#[derive(Debug, Default)]
pub struct InputRegion(Option<Vec<Bounds<Pixels>>>);

impl InputRegion {
    pub fn set(&mut self, window: &mut Window, region: Vec<Bounds<Pixels>>) {
        if self.0.as_ref() != Some(&region) {
            window.set_input_region(Some(&region));
            self.0 = Some(region);
        }
    }
}

/// Call `set` with whether the pointer is in `element`. gpui reports a hover
/// at the window origin on first paint, before any pointer entered; only a
/// real pointer counts, and a move fills in the enter.
pub fn track_pointer<V: 'static, E: StatefulInteractiveElement>(
    element: E,
    cx: &mut Context<V>,
    set: fn(&mut V, bool, &mut Context<V>),
) -> E {
    element
        .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
            set(this, *hovered && window.is_window_hovered(), cx);
        }))
        .on_mouse_move(cx.listener(move |this, _event, _window, cx| set(this, true, cx)))
}

// ============================================================================
// Tooltips
// ============================================================================

/// What gpui waits before its own tooltips.
const TOOLTIP_DELAY: Duration = Duration::from_millis(500);

/// A bar or dock item under the pointer. gpui drops it with the item, which
/// sends no leave event then.
struct TooltipZone {
    edge: BarEdge,
    text: TooltipText,
    window: AnyWindowHandle,
    bounds: ui::BoundsSlot,
    inside: bool,
}

/// A title and the line under it.
type TooltipText = (SharedString, Option<SharedString>);

/// The most characters of a tooltip line.
const TOOLTIP_CHARS: usize = 60;

fn tooltip((title, meta): TooltipText) -> Tooltip {
    let tooltip = Tooltip::new(tooltip_line(&title)).flush();
    match meta {
        Some(meta) => tooltip.meta(tooltip_line(&meta)),
        None => tooltip,
    }
}

/// An app or a network can give a name of any length, with any character.
fn tooltip_line(text: &str) -> String {
    let text: String = text.chars().filter_map(visible).collect();
    let words: Vec<_> = text.split_whitespace().collect();
    ui::format::truncate(&words.join(" "), TOOLTIP_CHARS)
}

impl TooltipZone {
    fn set_inside(&mut self, inside: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.inside, inside) == inside {
            return;
        }
        if inside {
            ShellWindows::schedule_tooltip(cx.entity(), cx);
        } else {
            ShellWindows::leave_tooltip(cx.entity_id(), cx);
        }
    }
}

/// A child that covers its bar or dock item and shows `text` in a tooltip
/// outside the window, on the side away from `edge`.
pub fn tooltip_zone(
    id: impl Into<ElementId>,
    edge: BarEdge,
    text: TooltipText,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = ElementId::from((id.into(), "tooltip"));
    let zone = window.use_keyed_state(id.clone(), cx, |window, cx| {
        let zone = cx.entity_id();
        cx.on_release(move |_, cx| ShellWindows::leave_tooltip(zone, cx))
            .detach();
        TooltipZone {
            edge,
            text: text.clone(),
            window: window.window_handle(),
            bounds: Default::default(),
            inside: false,
        }
    });
    let changed = zone.update(cx, |zone, _| {
        zone.edge = edge;
        std::mem::replace(&mut zone.text, text.clone()) != text
    });
    if changed {
        let zone = zone.entity_id();
        cx.defer(move |cx| ShellWindows::update_tooltip(zone, text, cx));
    }
    let area = zone.update(cx, |zone, cx| {
        track_pointer(div().id(id), cx, TooltipZone::set_inside).child(ui::bounds_of(&zone.bounds))
    });
    area.absolute()
        .inset_0()
        .on_any_mouse_down(|_, _, cx| ShellWindows::hide_tooltip(cx))
}

/// Where the tooltip of `item` goes: past the whole depth of its `window`,
/// so it clears the bar, or a dock cell the hover lifts.
fn tooltip_popup(
    edge: BarEdge,
    item: Bounds<Pixels>,
    window: Size<Pixels>,
    parent: AnyWindowHandle,
) -> PopupOptions {
    let mut anchor_rect = item;
    if edge.is_vertical() {
        anchor_rect.origin.x = px(0.);
        anchor_rect.size.width = window.width;
    } else {
        anchor_rect.origin.y = px(0.);
        anchor_rect.size.height = window.height;
    }
    let (anchor, gravity) = match edge {
        BarEdge::Top => (PopupAnchor::Bottom, PopupGravity::Bottom),
        BarEdge::Bottom => (PopupAnchor::Top, PopupGravity::Top),
        BarEdge::Left => (PopupAnchor::Right, PopupGravity::Right),
        BarEdge::Right => (PopupAnchor::Left, PopupGravity::Left),
    };
    PopupOptions {
        parent,
        anchor_rect,
        anchor,
        gravity,
        constraint_adjustment: PopupConstraintAdjustment::SLIDE_X
            | PopupConstraintAdjustment::SLIDE_Y
            | PopupConstraintAdjustment::FLIP_X
            | PopupConstraintAdjustment::FLIP_Y,
        offset: edge.toward(-f32::from(dimension(|s| s.tooltip_anchor_gap))),
        grab: false,
    }
}

// ============================================================================
// Registry
// ============================================================================

/// What the shell has open.
#[derive(Default)]
pub struct ShellWindows {
    /// Only one panel is open at a time.
    panel: Option<(PanelId, AnyWindowHandle)>,
    /// Whether `panel` is set, for the frame windows that catch clicks outside it.
    panel_open: Mutable<bool>,
    displays: HashMap<AnyWindowHandle, DisplayId>,
    singles: HashMap<SingleKey, AnyWindowHandle>,
    /// Singletons requested but not built yet.
    opening: HashSet<SingleKey>,
    /// Bar widgets a panel opens under, for `gpuishell --toggle`.
    anchors: Vec<IslandAnchor>,
    /// The zone under the pointer and its tooltip, once that is open.
    tooltip: Option<(EntityId, Option<WindowHandle<Tooltip>>)>,
    tooltip_delay: Latest,
    /// Whether a window failed to open before.
    open_failed: bool,
}

/// A bar widget's island and where its panel opens against it.
struct IslandAnchor {
    id: PanelId,
    window: AnyWindowHandle,
    bounds: std::rc::Weak<std::cell::Cell<Option<Bounds<Pixels>>>>,
    anchor: fn(Bounds<Pixels>) -> PanelAnchor,
}

impl Global for ShellWindows {}

impl ShellWindows {
    pub fn init(cx: &mut App) {
        cx.set_global(Self::default());
    }

    /// Open a `kind` window. A singleton already opening is not opened
    /// again. gpui opens it on a later tick and cancels the request if the
    /// task is dropped, so detach or await it; it logs a failure.
    pub fn open<V: Render + 'static>(
        cx: &mut App,
        kind: SurfaceKind,
        display_id: Option<DisplayId>,
        placement: Placement,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    ) -> Task<Option<WindowHandle<V>>> {
        let options = window_options(&kind, display_id, placement);
        Self::open_with(cx, kind, display_id, options, build)
    }

    fn open_with<V: Render + 'static>(
        cx: &mut App,
        kind: SurfaceKind,
        display_id: Option<DisplayId>,
        options: WindowOptions,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    ) -> Task<Option<WindowHandle<V>>> {
        if kind.keyboard != KeyboardInteractivity::None {
            Self::hide_tooltip(cx);
        }
        let key = kind.single_key(display_id);
        if let Some(key) = key
            && !cx.default_global::<Self>().opening.insert(key)
        {
            return Task::ready(None);
        }
        let open = cx.open_window(options, move |window, cx| {
            let handle = window.window_handle();
            Self::record_display(cx, handle, display_id);
            if kind.click_through {
                window.set_input_region(Some(&[]));
            }
            if let Some(key) = key {
                let this = cx.default_global::<Self>();
                this.singles.insert(key, handle);
                // From here on it can close, and its successor open.
                this.opening.remove(&key);
            }
            build(window, cx)
        });
        cx.spawn(async move |cx| {
            let opened = open
                .await
                .inspect_err(|err| {
                    cx.update(|cx| cx.default_global::<Self>().report_failure(kind.name, err));
                })
                .ok();
            // Once one opened, the key is that of its successor.
            if let Some(key) = key.filter(|_| opened.is_none()) {
                cx.update(|cx| cx.default_global::<Self>().opening.remove(&key));
            }
            opened
        })
    }

    /// Without a graphics adapter each window fails, so only the first is an error.
    fn report_failure(&mut self, name: &str, err: &anyhow::Error) {
        if std::mem::replace(&mut self.open_failed, true) {
            tracing::warn!("Failed to open {name} window: {err:#}");
        } else {
            tracing::error!("Failed to open {name} window: {err:#}");
        }
    }

    /// Open a `kind` window on each output of `displays` and, once one is
    /// open, close every other `V`. If none opened, the old ones stay and
    /// this returns false.
    pub fn sync<V: Render + 'static>(
        cx: &mut App,
        kind: SurfaceKind,
        displays: Displays,
        place: impl Fn(Option<DisplayId>, &App) -> Placement,
        build: impl Fn(Option<DisplayId>, &mut Context<V>) -> V + Clone + 'static,
    ) -> Task<bool> {
        let opening: Vec<_> = Self::targets(cx, displays)
            .into_iter()
            .map(|display_id| {
                let build = build.clone();
                let placement = place(display_id, cx);
                Self::open(cx, kind, display_id, placement, move |_, cx| {
                    cx.new(|cx| build(display_id, cx))
                })
            })
            .collect();
        cx.spawn(async move |cx| {
            let opened: Vec<AnyWindowHandle> = futures::future::join_all(opening)
                .await
                .into_iter()
                .flatten()
                .map(Into::into)
                .collect();
            if opened.is_empty() {
                tracing::warn!("No {} window opened; keeping the old ones", kind.name);
                return false;
            }
            cx.update(|cx| Self::close_views::<V>(cx, &opened));
            true
        })
    }

    /// Close every `V` window but `keep`.
    pub fn close_views<V: Render + 'static>(cx: &mut App, keep: &[AnyWindowHandle]) {
        // gpui destroys a window before the popups on it.
        Self::hide_tooltip(cx);
        for handle in cx.windows() {
            if handle.downcast::<V>().is_some() && !keep.contains(&handle) {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        }
    }

    /// Update the open `kind` singleton on `display_id`, or open it.
    pub fn update_or_open<V: Render + 'static>(
        cx: &mut App,
        kind: SurfaceKind,
        display_id: Option<DisplayId>,
        placement: impl FnOnce(&App) -> Placement,
        update: impl FnOnce(&mut V, &mut Context<V>),
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    ) {
        if let Some(handle) = Self::single::<V>(cx, kind, display_id)
            && handle.update(cx, |view, _, cx| update(view, cx)).is_ok()
        {
            return;
        }
        let placement = placement(cx);
        Self::open(cx, kind, display_id, placement, build).detach();
    }

    /// The outputs to open on, or the compositor's choice when none is known.
    pub fn targets(cx: &App, displays: Displays) -> Vec<Option<DisplayId>> {
        let all: Vec<_> = match displays {
            Displays::All => cx.displays().iter().map(|d| Some(d.id())).collect(),
            Displays::Primary => vec![cx.primary_display().map(|d| d.id())],
            Displays::Focused => Vec::new(),
        };
        if all.is_empty() { vec![None] } else { all }
    }

    /// The open `kind` singleton on `display_id`.
    pub fn single<V: 'static>(
        cx: &App,
        kind: SurfaceKind,
        display_id: Option<DisplayId>,
    ) -> Option<WindowHandle<V>> {
        let key = kind.single_key(display_id)?;
        let handle = *cx.try_global::<Self>()?.singles.get(&key)?;
        Self::is_alive(cx, handle).then(|| handle.downcast())?
    }

    /// Close the `kind` singletons on every output but `keep`.
    pub fn close_singles(cx: &mut App, kind: SurfaceKind, keep: &[Option<DisplayId>]) {
        let singles = &mut cx.default_global::<Self>().singles;
        let closing: Vec<_> = singles
            .extract_if(|(name, display_id), _| *name == kind.name && !keep.contains(display_id))
            .map(|(_, handle)| handle)
            .collect();
        for handle in closing {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn is_alive(cx: &App, handle: AnyWindowHandle) -> bool {
        cx.windows().contains(&handle)
    }

    /// A panel or the launcher is open and holds the keyboard, so the
    /// compositor reports no focused toplevel.
    pub fn holds_keyboard_focus(cx: &App) -> bool {
        Self::active_panel(cx).is_some()
            || Self::single::<crate::launcher::Launcher>(cx, SurfaceKind::LAUNCHER, None).is_some()
    }

    fn record_display(cx: &mut App, handle: AnyWindowHandle, display_id: Option<DisplayId>) {
        if let Some(display_id) = display_id {
            let open = cx.windows();
            let displays = &mut cx.default_global::<Self>().displays;
            displays.retain(|handle, _| open.contains(handle));
            displays.insert(handle, display_id);
        }
    }

    pub fn display_for_window(cx: &App, window: &Window) -> Option<DisplayId> {
        cx.try_global::<Self>()?
            .displays
            .get(&window.window_handle())
            .copied()
    }

    /// The output `window` was opened on. Prefer this to `window.display()`,
    /// which is unreliable for layer-shell windows.
    pub fn display(cx: &App, window: &Window) -> Option<Rc<dyn PlatformDisplay>> {
        Self::display_for_window(cx, window)
            .and_then(|display_id| cx.find_display(display_id))
            .or_else(|| window.display(cx))
    }

    /// `window`'s output in logical pixels and in its own coordinates, as a
    /// layer surface sees them: gpui sizes it by the integer `wl_output.scale`
    /// (two thirds of the truth at 1.5) and places it by that scale too.
    pub fn display_bounds(cx: &App, window: &Window) -> Option<Bounds<Pixels>> {
        let display = Self::display(cx, window)?;
        let size = crate::state::logical_display_size(Some(display.id()), cx);
        Some(Bounds::new(
            Point::default(),
            size.unwrap_or(display.bounds().size),
        ))
    }

    /// How deep the shell's own exclusive zones are on each edge: the bar,
    /// the frame's strips and, `with_dock`, a dock that reserves its space.
    /// The compositor lays a new layer surface out inside these and counts
    /// its margins from there, which gpui's display bounds do not know.
    /// Each is capped on `display_id` as its window is.
    pub fn reserved_edges(
        display_id: Option<DisplayId>,
        cx: &App,
        with_dock: bool,
    ) -> gpui::Edges<Pixels> {
        let config = crate::config::Config::global(cx);
        let mut edges = gpui::Edges::all(px(0.));
        let half = |vertical| f32::from(crate::state::max_zone(display_id, vertical, cx));
        let (gap, thickness) = config.bar.fit(half(config.bar.is_vertical()));
        *config.bar.position.of(&mut edges) += px(gap + thickness);
        for (edge, _) in crate::frame::strips(config) {
            *edge.of(&mut edges) += px(crate::frame::thickness(half));
        }
        if with_dock {
            *config.dock.position.of(&mut edges) += crate::dock::reserved(display_id, cx);
        }
        edges
    }

    fn schedule_tooltip(zone: Entity<TooltipZone>, cx: &mut App) {
        Self::hide_tooltip(cx);
        let this = cx.default_global::<Self>();
        this.tooltip = Some((zone.entity_id(), None));
        let latest = this.tooltip_delay.clone();
        let delay = cx.background_executor().timer(TOOLTIP_DELAY);
        let zone = zone.downgrade();
        crate::task::spawn_latest(cx, &latest, delay, move |(), cx| {
            if let Some(zone) = zone.upgrade() {
                Self::open_tooltip(&zone, cx);
            }
        });
    }

    /// An xdg popup on the window of `zone`: the compositor places it and
    /// keeps it on the output.
    fn open_tooltip(zone: &Entity<TooltipZone>, cx: &mut App) {
        if Self::holds_keyboard_focus(cx) {
            return;
        }
        let id = zone.entity_id();
        let zone = zone.read(cx);
        let (edge, parent, text) = (zone.edge, zone.window, zone.text.clone());
        let Some(item) = zone.bounds.get() else {
            return;
        };
        let tooltip = tooltip(text);
        let Ok((size, popup)) = parent.update(cx, |_, window, _| {
            let popup = tooltip_popup(edge, item, window.viewport_size(), parent);
            (tooltip.chip_size(window).map(|side| side.ceil()), popup)
        }) else {
            return;
        };
        let options = WindowOptions {
            titlebar: None,
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(Point::default(), size))),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::AnchoredPopup(popup),
            focus: false,
            ..Default::default()
        };
        let open = cx.open_window(options, move |window, cx| {
            window.set_input_region(Some(&[]));
            window.set_rem_size(cx.theme().font_size());
            let handle = window.window_handle().downcast();
            let shown = &mut cx.default_global::<Self>().tooltip;
            match shown.as_mut().filter(|(zone, _)| *zone == id) {
                Some((_, shown)) => *shown = handle,
                // The pointer left while it opened.
                None => window.remove_window(),
            }
            cx.new(|_| tooltip)
        });
        cx.spawn(async move |_| {
            if let Err(err) = open.await {
                tracing::debug!("No tooltip: {err:#}");
            }
        })
        .detach();
    }

    fn update_tooltip(zone: EntityId, text: TooltipText, cx: &mut App) {
        if let Some((shown, Some(handle))) = cx.default_global::<Self>().tooltip
            && shown == zone
        {
            let _ = handle.update(cx, |view, window, cx| {
                *view = tooltip(text);
                window.resize(view.chip_size(window).map(|side| side.ceil()));
                cx.notify();
            });
        }
    }

    fn leave_tooltip(zone: EntityId, cx: &mut App) {
        let shown = &cx.default_global::<Self>().tooltip;
        if shown.as_ref().is_some_and(|(shown, _)| *shown == zone) {
            Self::hide_tooltip(cx);
        }
    }

    /// Close the tooltip, or stop the one that waits to open.
    pub fn hide_tooltip(cx: &mut App) {
        let this = cx.default_global::<Self>();
        this.tooltip_delay.begin();
        if let Some((_, Some(handle))) = this.tooltip.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    /// The open panel, if any.
    pub fn active_panel(cx: &App) -> Option<PanelId> {
        let (id, handle) = cx.try_global::<Self>()?.panel.as_ref()?;
        Self::is_alive(cx, *handle).then(|| id.clone())
    }

    /// Open this bar panel on `window`'s output, under `at` and sized by
    /// `cap`, or close it if it is the one open. Any other panel closes first.
    pub fn toggle_panel<V: Render + 'static>(
        cx: &mut App,
        window: &Window,
        id: PanelId,
        at: PanelAnchor,
        cap: fn() -> Size<Pixels>,
        build: impl FnOnce(&mut Context<V>) -> V + 'static,
    ) {
        let (display_id, placement) = Self::place_under(cx, window, at, cap());
        let keyboard = KeyboardInteractivity::OnDemand;
        let size = PanelSize::fit_height(cap);
        Self::toggle_panel_on_display(cx, display_id, id, size, placement, keyboard, build)
    }

    /// Where a `size` sized bar panel goes on `window`'s output, under `at`.
    fn place_under(
        cx: &App,
        window: &Window,
        at: PanelAnchor,
        size: Size<Pixels>,
    ) -> (Option<DisplayId>, Placement) {
        let edge = crate::config::Config::global(cx).bar.position;
        // gpui's Wayland displays have no visible bounds of their own.
        let display = Self::display_bounds(cx, window).unwrap_or_else(|| window.bounds());
        let usable = ui::patterns::frame::frame_hole(display, panel_gaps(cx));
        let (click, island) = match at {
            PanelAnchor::Click(click) => (click, None),
            PanelAnchor::Island(island) => (island.center(), Some(island)),
        };
        let placement = place_panel(edge, click, island, size, display, usable);
        (Self::display_for_window(cx, window), placement)
    }

    /// Let [`Self::toggle_panel_from_bar`] open `id` under this widget's
    /// island, placed by `anchor`. Call on render, where the window is known.
    pub fn anchor_panel(
        cx: &mut App,
        window: &Window,
        id: PanelId,
        bounds: &ui::BoundsSlot,
        anchor: fn(Bounds<Pixels>) -> PanelAnchor,
    ) {
        let bounds = Rc::downgrade(bounds);
        let known = cx.try_global::<Self>().is_some_and(|this| {
            this.anchors
                .iter()
                .any(|known| known.bounds.ptr_eq(&bounds))
        });
        if known {
            return;
        }
        let open = cx.windows();
        let this = cx.default_global::<Self>();
        this.anchors
            .retain(|known| known.bounds.strong_count() > 0 && open.contains(&known.window));
        this.anchors.push(IslandAnchor {
            id,
            window: window.window_handle(),
            bounds,
            anchor,
        });
    }

    /// [`Self::toggle_panel`] without a click (`gpuishell --toggle`): under
    /// its widget's island on the focused output, as a click places it, or
    /// [`Self::place_at_end`] when that bar does not show the widget. It takes
    /// the keyboard: no click on the panel gives it that.
    pub fn toggle_panel_from_bar<V: Render + 'static>(
        cx: &mut App,
        id: PanelId,
        cap: fn() -> Size<Pixels>,
        build: impl FnOnce(&mut Context<V>) -> V + 'static,
    ) {
        let focused = focused_display(cx);
        let island = cx.try_global::<Self>().and_then(|this| {
            this.anchors
                .iter()
                .filter(|island| {
                    island.id == id
                        && focused.is_some()
                        && this.displays.get(&island.window).copied() == focused
                        && Self::is_alive(cx, island.window)
                })
                .find_map(|island| {
                    let bounds = island.bounds.upgrade()?.get()?;
                    Some((island.window, (island.anchor)(bounds)))
                })
        });
        let (display_id, placement) = island
            .and_then(|(handle, at)| {
                handle
                    .update(cx, |_, window, cx| Self::place_under(cx, window, at, cap()))
                    .ok()
            })
            .unwrap_or_else(|| (None, Self::place_at_end(cx, cap())));
        let keyboard = KeyboardInteractivity::Exclusive;
        let size = PanelSize::fit_height(cap);
        Self::toggle_panel_on_display(cx, display_id, id, size, placement, keyboard, build)
    }

    /// Where a `size` sized bar panel goes without a click or an island: on the
    /// compositor's output, in the corner at the end of the bar's edge.
    fn place_at_end(cx: &App, size: Size<Pixels>) -> Placement {
        let edge = crate::config::Config::global(cx).bar.position;
        let display = Bounds::new(Point::default(), crate::state::display_extent(None, cx));
        let usable = ui::patterns::frame::frame_hole(display, panel_gaps(cx));
        place_panel(edge, display.bottom_right(), None, size, display, usable)
    }

    /// [`Self::toggle_panel`] on an explicitly selected output, at `placement`.
    /// The launcher closes for it.
    pub fn toggle_panel_on_display<V: Render + 'static>(
        cx: &mut App,
        display_id: Option<DisplayId>,
        id: PanelId,
        size: PanelSize,
        placement: Placement,
        keyboard: KeyboardInteractivity,
        build: impl FnOnce(&mut Context<V>) -> V + 'static,
    ) {
        if let Some((open, handle)) = Self::set_panel(cx, None) {
            // A panel that already closed itself does not count as a toggle.
            let was_open = cx
                .update_window(handle, |_, window, _cx| window.remove_window())
                .is_ok();
            if was_open && open == id {
                return;
            }
        }
        Self::close_singles(cx, SurfaceKind::LAUNCHER, &[]);

        let edge = crate::config::Config::global(cx).bar.position;
        cx.set_global(ui::patterns::PanelEdge(edge));

        let vertical_margin = placement
            .margin
            .map_or(px(0.), |(top, _, bottom, _)| top + bottom);
        let kind = SurfaceKind {
            keyboard,
            ..id.kind()
        };
        let mut options = window_options(&kind, display_id, placement);
        options.app_id = Some(id.app_id());
        Self::open_with(cx, kind, display_id, options, move |window, cx| {
            window.set_rem_size(cx.theme().font_size());
            let handle = window.window_handle();
            let name = id.name();
            Self::set_panel(cx, Some((id, handle)));
            let focus_handle = cx.focus_handle();
            focus_handle.focus(window, cx);
            cx.new(|cx| {
                // Panels also close themselves (Escape, picking an entry).
                cx.on_release(move |_, cx| Self::forget_panel(cx, handle))
                    .detach();
                // The focused part of the content can go away: a button in a
                // row leaves the focus to its row.
                cx.on_focus_lost(window, |host: &mut PanelHost<V>, window, cx| {
                    window
                        .focus_lost_restore_target(cx)
                        .unwrap_or_else(|| host.focus_handle.clone())
                        .focus(window, cx);
                })
                .detach();
                PanelHost {
                    name,
                    content: cx.new(build),
                    focus_handle,
                    size,
                    vertical_margin,
                    fit: WindowFit::default(),
                }
            })
        })
        .detach();
    }

    /// Replace the tracked panel, returning the previous one.
    fn set_panel(
        cx: &mut App,
        panel: Option<(PanelId, AnyWindowHandle)>,
    ) -> Option<(PanelId, AnyWindowHandle)> {
        let this = cx.default_global::<Self>();
        this.panel_open.set_neq(panel.is_some());
        std::mem::replace(&mut this.panel, panel)
    }

    /// Stop tracking `handle` once its window is gone.
    fn forget_panel(cx: &mut App, handle: AnyWindowHandle) {
        let this = cx.default_global::<Self>();
        if this.panel.as_ref().is_some_and(|(_, open)| *open == handle) {
            Self::set_panel(cx, None);
        }
    }

    /// Whether a panel is open, as a signal.
    pub fn panel_open_signal(cx: &mut App) -> impl Signal<Item = bool> + use<> {
        cx.default_global::<Self>().panel_open.signal()
    }

    /// Close the open panel, if any.
    pub fn close_panel(cx: &mut App) {
        if let Some((_, handle)) = Self::set_panel(cx, None) {
            // A panel closing itself is mid-update and `update_window` would
            // fail, leaving it open but untracked; remove it once that ends.
            cx.defer(move |cx| {
                let _ = cx.update_window(handle, |_, window, _cx| {
                    window.remove_window();
                });
            });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{
        PanelId, PanelSize, Placement, ShellWindows, SurfaceKind, align_to_island, place_panel,
        tooltip_line,
    };
    use crate::keybinds::Cancel;
    use gpui::{
        AnyWindowHandle, App, Bounds, Context, DisplayId, Edges, FocusHandle, Focusable, Render,
        TestAppContext, Window, div, layer_shell::KeyboardInteractivity, point, prelude::*, px,
        size,
    };
    use ui::Clickable;
    use ui::patterns::BarEdge;
    use ui::patterns::frame::frame_hole;

    #[test]
    fn only_the_first_failed_window_is_an_error() {
        let (reader, writer) = std::io::pipe().unwrap();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::ERROR)
            .with_writer(std::sync::Arc::new(writer))
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let mut windows = ShellWindows::default();
            let err = anyhow::anyhow!("no adapter");
            windows.report_failure("bar", &err);
            windows.report_failure("dock", &err);
        });
        let log = std::io::read_to_string(reader).unwrap();
        assert_eq!(log.lines().count(), 1, "{log}");
        assert!(log.contains("no adapter"), "{log}");
    }

    #[test]
    fn the_install_guide_rules_name_every_namespace() {
        let guide = include_str!("../../../docs/src/content/docs/guides/installation.md");
        let mut namespaces: Vec<_> = [
            SurfaceKind::BAR,
            SurfaceKind::DOCK,
            SurfaceKind::FRAME,
            SurfaceKind::FRAME_STRIP,
            SurfaceKind::OSD,
            SurfaceKind::PULSE,
            SurfaceKind::POPUP,
            SurfaceKind::LAUNCHER,
            PanelId::Calendar.kind(),
            PanelId::ControlCenter.kind(),
            PanelId::Mpris.kind(),
            PanelId::NotificationCenter.kind(),
            PanelId::Tray(String::new()).kind(),
            PanelId::DockMenu(String::new()).kind(),
        ]
        .map(|kind| kind.namespace)
        .into();
        namespaces.sort_unstable();
        for rule in [
            "match = { namespace = \"^(",
            "layerrule = no_anim on, match:namespace ^(",
        ] {
            let (_, rest) = guide.split_once(rule).expect("the layer rule");
            let (names, _) = rest.split_once(")$").expect("its end");
            let mut documented: Vec<_> = names.split('|').collect();
            documented.sort_unstable();
            assert_eq!(documented, namespaces, "{rule}");
        }
    }

    /// A panel, with a prompt that takes the first Escape when it has one.
    struct Content {
        prompt: Option<FocusHandle>,
    }

    impl Render for Content {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let button = |id| ui::Button::new(id, id).on_click(|_, _, _| {});
            div()
                .h(px(40.))
                .children(self.prompt.as_ref().map(|focus| {
                    div()
                        .track_focus(focus)
                        .key_context("WifiPassword")
                        .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                            this.prompt = None;
                            cx.notify();
                        }))
                }))
                .children(["first", "second"].map(button))
        }
    }

    pub(crate) fn init(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(crate::config::Config::default());
            ui::Theme::set(ui::Theme::default(), cx);
            ShellWindows::init(cx);
            crate::keybinds::register(cx);
        });
    }

    pub(crate) fn toggle(id: PanelId, prompt: bool, cx: &mut App) {
        let cap = || size(px(200.), px(400.));
        let placement = Placement {
            size: cap(),
            ..Default::default()
        };
        ShellWindows::toggle_panel_on_display(
            cx,
            None,
            id,
            PanelSize::fit_height(cap),
            placement,
            KeyboardInteractivity::Exclusive,
            move |cx| Content {
                prompt: prompt.then(|| cx.focus_handle()),
            },
        );
    }

    fn open_panel(cx: &TestAppContext) -> Option<AnyWindowHandle> {
        cx.read(|cx| cx.global::<ShellWindows>().panel.as_ref().map(|p| p.1))
    }

    #[gpui::test]
    fn escape_closes_each_panel(cx: &mut TestAppContext) {
        init(cx);
        for id in [
            PanelId::Calendar,
            PanelId::ControlCenter,
            PanelId::Mpris,
            PanelId::NotificationCenter,
            PanelId::Tray("nm".into()),
            PanelId::DockMenu("firefox".into()),
        ] {
            cx.update(|cx| toggle(id.clone(), false, cx));
            cx.run_until_parked();
            let panel = open_panel(cx).expect("the panel is open");
            cx.simulate_keystrokes(panel, "escape");
            assert_eq!(open_panel(cx), None, "{id:?} is still tracked");
            assert!(cx.windows().is_empty(), "{id:?} is still open");
        }
    }

    #[gpui::test]
    fn a_prompt_takes_escape_before_its_panel(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| toggle(PanelId::ControlCenter, true, cx));
        cx.run_until_parked();
        let panel = open_panel(cx).expect("the panel is open");
        // The fit asked for the content's height; nothing paints before it lands.
        cx.simulate_window_resize(panel, size(px(200.), px(40.)));
        cx.update_window(panel, |root, window, cx| {
            let host = root.downcast::<super::PanelHost<Content>>().unwrap();
            let prompt = host.read(cx).content.read(cx).prompt.clone().unwrap();
            prompt.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();

        cx.simulate_keystrokes(panel, "escape");
        assert_eq!(open_panel(cx), Some(panel));
        cx.simulate_keystrokes(panel, "escape");
        assert_eq!(open_panel(cx), None);
    }

    #[gpui::test]
    fn tab_and_the_arrows_move_the_focus(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| toggle(PanelId::ControlCenter, true, cx));
        cx.run_until_parked();
        let panel = open_panel(cx).expect("the panel is open");
        cx.simulate_window_resize(panel, size(px(200.), px(40.)));
        let focused = |cx: &mut TestAppContext| {
            cx.update_window(panel, |_, window, cx| window.focused(cx))
                .unwrap()
                .expect("the panel holds the focus")
        };
        let host = focused(cx);
        let mut after = |key: &str| {
            cx.simulate_keystrokes(panel, key);
            focused(cx)
        };
        let first = after("tab");
        let second = after("down");
        assert!(first != host && second != host && first != second);
        assert_eq!(after("up"), first);
        assert_eq!(after("tab"), second);
        assert_eq!(after("shift-tab"), first);

        // The host takes the focus back from a prompt that closes.
        cx.update_window(panel, |root, window, cx| {
            let host = root.downcast::<super::PanelHost<Content>>().unwrap();
            let prompt = host.read(cx).content.read(cx).prompt.clone().unwrap();
            prompt.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.simulate_keystrokes(panel, "escape");
        assert_eq!(focused(cx), host);
    }

    /// The step of a command on both rows: idle, busy, done.
    struct Rows(u8);

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use ui::patterns::control_center::{DeviceRow, VpnRow};
            let handler =
                || Some(std::rc::Rc::new(|_: &mut Window, _: &mut App| {}) as ui::Handler);
            let busy = (self.0 == 1).then(|| "Working...".into());
            div()
                .h(px(200.))
                .child(DeviceRow {
                    id: "phone".into(),
                    name: "Phone".into(),
                    icon: ui::IconName::Bluetooth,
                    connected: false,
                    paired: self.0 == 2,
                    battery: None,
                    busy: busy.clone(),
                    hovered: false,
                    on_click: handler().filter(|_| busy.is_none()),
                    on_disconnect: handler(),
                    on_pair: handler(),
                    on_remove: handler(),
                })
                .child(VpnRow {
                    id: "work".into(),
                    name: "Work".into(),
                    active: self.0 != 2,
                    busy: busy.clone(),
                    on_click: handler().filter(|_| busy.is_none()),
                    on_disconnect: handler(),
                })
        }
    }

    #[gpui::test]
    fn a_row_takes_the_focus_of_the_button_that_goes_away(cx: &mut TestAppContext) {
        init(cx);
        // Down the list: a row, its button, the next row, its button.
        for (row, end) in [(1, 2), (3, 0)] {
            cx.update(|cx| {
                let cap = || size(px(300.), px(400.));
                let placement = Placement {
                    size: cap(),
                    ..Default::default()
                };
                ShellWindows::toggle_panel_on_display(
                    cx,
                    None,
                    PanelId::ControlCenter,
                    PanelSize::fit_height(cap),
                    placement,
                    KeyboardInteractivity::Exclusive,
                    |_| Rows(0),
                );
            });
            cx.run_until_parked();
            let panel = open_panel(cx).expect("the panel is open");
            cx.simulate_window_resize(panel, size(px(300.), px(200.)));
            let focused = |cx: &mut TestAppContext| {
                cx.run_until_parked();
                cx.update_window(panel, |_, window, cx| {
                    window.focused(cx).map(|focus| focus.downgrade())
                })
                .unwrap()
            };
            let step = |cx: &mut TestAppContext, step| {
                cx.update_window(panel, |root, _, cx| {
                    let host = root.downcast::<super::PanelHost<Rows>>().unwrap();
                    let rows = host.read(cx).content.clone();
                    rows.update(cx, |rows, cx| {
                        rows.0 = step;
                        cx.notify();
                    });
                })
                .unwrap();
            };
            cx.simulate_keystrokes(panel, &"tab ".repeat(row));
            let on_row = focused(cx);
            cx.simulate_keystrokes(panel, "tab");
            let button = focused(cx);
            assert!(on_row.is_some() && button.is_some() && on_row != button);
            // The command starts, then it fails (idle again) or succeeds.
            for next in [1, end] {
                step(cx, next);
                assert_eq!(focused(cx), on_row, "row {row}, step {next}");
            }
            cx.update(ShellWindows::close_panel);
            cx.run_until_parked();
        }
    }

    #[test]
    fn a_tooltip_line_shows_no_hidden_character() {
        let line = tooltip_line("\u{202e}Fake\u{1b}[31m\n \u{2066}app\u{2069}");
        assert_eq!(line, "Fake [31m app");
    }

    #[test]
    fn a_tooltip_opens_away_from_the_screen_edge() {
        use gpui::popup::{PopupAnchor as At, PopupGravity as To};

        let item = Bounds::new(point(px(40.), px(6.)), size(px(20.), px(30.)));
        let window = size(px(400.), px(60.));
        let parent = gpui::WindowId::from(1);
        let parent = gpui::WindowHandle::<Prompt>::new(parent).into();
        let across = Bounds::new(point(px(40.), px(0.)), size(px(20.), px(60.)));
        let along = Bounds::new(point(px(0.), px(6.)), size(px(400.), px(30.)));
        let gap = ui::dimension(|s| s.tooltip_anchor_gap);
        for (edge, rect, anchor, gravity, offset) in [
            (
                BarEdge::Top,
                across,
                At::Bottom,
                To::Bottom,
                point(px(0.), gap),
            ),
            (
                BarEdge::Bottom,
                across,
                At::Top,
                To::Top,
                point(px(0.), -gap),
            ),
            (
                BarEdge::Left,
                along,
                At::Right,
                To::Right,
                point(gap, px(0.)),
            ),
            (
                BarEdge::Right,
                along,
                At::Left,
                To::Left,
                point(-gap, px(0.)),
            ),
        ] {
            let popup = super::tooltip_popup(edge, item, window, parent);
            assert_eq!(popup.anchor_rect, rect, "{edge:?}");
            assert_eq!((popup.anchor, popup.gravity), (anchor, gravity), "{edge:?}");
            assert_eq!(popup.offset, offset, "{edge:?}");
            assert!(!popup.grab);
        }
    }

    /// A dock with one item, 40 px wide, that can change its name or go away.
    struct Item(Option<&'static str>);

    impl Render for Item {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let zone = self.0.map(|name| {
                let text = (name.into(), None);
                let zone = super::tooltip_zone("item", BarEdge::Bottom, text, window, cx);
                div().relative().size(px(40.)).child(zone)
            });
            div().size_full().children(zone)
        }
    }

    #[gpui::test]
    fn a_tooltip_waits_and_closes_with_its_reason(cx: &mut TestAppContext) {
        init(cx);
        let dock = cx.add_window(|_, _| Item(Some("An\napp")));
        let hover = |cx: &mut TestAppContext, x: f32| {
            let mut cx = gpui::VisualTestContext::from_window(dock.into(), cx);
            cx.simulate_mouse_move(point(px(x), px(20.)), None, gpui::Modifiers::none());
        };
        let shown = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            // The test app draws after it releases, so the release needs a second flush.
            cx.update(|_| {});
            cx.windows()
                .iter()
                .filter(|window| window.downcast::<ui::Tooltip>().is_some())
                .count()
        };
        let wait = |cx: &mut TestAppContext| cx.executor().advance_clock(super::TOOLTIP_DELAY);
        let open = |cx: &mut TestAppContext| {
            hover(cx, 100.);
            hover(cx, 20.);
            assert_eq!(shown(cx), 0, "it waits");
            wait(cx);
            assert_eq!(shown(cx), 1);
        };

        cx.update_window(dock.into(), |_, window, _| window.activate_window())
            .unwrap();
        open(cx);
        hover(cx, 100.);
        assert_eq!(shown(cx), 0, "the pointer left");

        open(cx);
        gpui::VisualTestContext::from_window(dock.into(), cx).simulate_mouse_down(
            point(px(20.), px(20.)),
            gpui::MouseButton::Left,
            gpui::Modifiers::none(),
        );
        wait(cx);
        assert_eq!(shown(cx), 0, "a press");
        gpui::VisualTestContext::from_window(dock.into(), cx).simulate_mouse_up(
            point(px(20.), px(20.)),
            gpui::MouseButton::Left,
            gpui::Modifiers::none(),
        );

        open(cx);
        cx.update(|cx| toggle(PanelId::ControlCenter, false, cx));
        assert_eq!(shown(cx), 0, "a panel opened");
        hover(cx, 100.);
        hover(cx, 20.);
        wait(cx);
        assert_eq!(shown(cx), 0, "a panel is open");
        cx.update(|cx| toggle(PanelId::ControlCenter, false, cx));

        let rename = |cx: &mut TestAppContext, name| {
            dock.update(cx, |item, _, cx| {
                item.0 = name;
                cx.notify();
            })
            .unwrap();
        };
        let width = |cx: &mut TestAppContext| {
            let windows = cx.windows();
            let mut tooltips = windows
                .iter()
                .filter(|window| window.downcast::<ui::Tooltip>().is_some());
            cx.update_window(*tooltips.next().unwrap(), |_, window, _| {
                window.bounds().size.width
            })
            .unwrap()
        };
        open(cx);
        let short = width(cx);
        rename(cx, Some("An app with a long name"));
        assert_eq!(shown(cx), 1);
        assert!(width(cx) > short, "it follows the text");
        rename(cx, None);
        assert_eq!(shown(cx), 0, "its item went away");

        rename(cx, Some("An app"));
        open(cx);
        cx.update(|cx| ShellWindows::close_views::<Item>(cx, &[]));
        assert_eq!(shown(cx), 0, "its window closed");
    }

    /// A panel with a field between two buttons, as the WiFi prompt has.
    struct Prompt(gpui::Entity<ui::TextField>);

    impl Render for Prompt {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = |id| ui::Button::new(id, id).on_click(|_, _, _| {});
            div()
                .h(px(40.))
                .child(button("cancel"))
                .child(self.0.clone())
                .child(button("connect"))
        }
    }

    #[gpui::test]
    fn the_arrows_leave_a_field_of_one_line(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| {
            ui::init(cx);
            let cap = || size(px(200.), px(400.));
            let placement = Placement {
                size: cap(),
                ..Default::default()
            };
            ShellWindows::toggle_panel_on_display(
                cx,
                None,
                PanelId::ControlCenter,
                PanelSize::fit_height(cap),
                placement,
                KeyboardInteractivity::Exclusive,
                |cx| Prompt(cx.new(ui::TextField::new)),
            );
        });
        cx.run_until_parked();
        let panel = open_panel(cx).expect("the panel is open");
        cx.simulate_window_resize(panel, size(px(200.), px(40.)));
        let in_field = |cx: &mut TestAppContext| {
            cx.update_window(panel, |root, window, cx| {
                let host = root.downcast::<super::PanelHost<Prompt>>().unwrap();
                let field = host.read(cx).content.read(cx).0.clone();
                field.focus_handle(cx).is_focused(window)
            })
            .unwrap()
        };
        for (keys, expected) in [
            ("tab tab", true),
            ("down", false),
            ("up", true),
            ("up", false),
            ("down", true),
        ] {
            cx.simulate_keystrokes(panel, keys);
            assert_eq!(in_field(cx), expected, "after {keys}");
        }
    }

    #[gpui::test]
    fn a_panel_that_opens_closes_the_launcher(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| {
            let kind = SurfaceKind::LAUNCHER;
            ShellWindows::open(cx, kind, None, Placement::default(), |_, cx| {
                cx.new(|_| Content { prompt: None })
            })
            .detach();
        });
        cx.run_until_parked();
        let launcher = cx.windows();
        assert_eq!(launcher.len(), 1);

        cx.update(|cx| toggle(PanelId::ControlCenter, false, cx));
        cx.run_until_parked();
        assert_eq!(cx.windows(), Vec::from_iter(open_panel(cx)));
        assert_ne!(cx.windows(), launcher);
    }

    #[test]
    fn singletons_are_one_per_output_or_one_in_all() {
        let output = Some(DisplayId::from(7));
        assert_eq!(SurfaceKind::BAR.single_key(output), None);
        assert_eq!(
            SurfaceKind::POPUP.single_key(output),
            Some(("notification popup", output))
        );
        assert_eq!(
            SurfaceKind::LAUNCHER.single_key(output),
            Some(("launcher", None))
        );
        assert_eq!(SurfaceKind::OSD.single_key(None), Some(("OSD", None)));
    }

    #[test]
    fn panels_keep_their_old_app_ids() {
        assert_eq!(PanelId::Mpris.app_id(), "gpuishell-panel-mpris");
        assert_eq!(
            PanelId::Tray("nm".into()).app_id(),
            "gpuishell-panel-systray-nm"
        );
        assert_eq!(
            PanelId::DockMenu("firefox".into()).app_id(),
            "gpuishell-panel-dock-context-firefox"
        );
    }

    #[test]
    fn a_panel_centres_on_its_click_wherever_the_output_sits() {
        let place = |origin: f32| {
            let display = Bounds::new(point(px(origin), px(0.)), size(px(1920.), px(1280.)));
            place_panel(
                BarEdge::Top,
                point(px(origin + 1416.), px(20.)),
                None,
                size(px(380.), px(600.)),
                display,
                frame_hole(display, Edges::all(px(12.))),
            )
        };
        assert_eq!(place(0.), place(1920.));
        assert_eq!(place(0.).margin, Some((px(12.), px(314.), px(0.), px(0.))));
    }

    #[test]
    fn a_panel_near_a_screen_edge_lines_up_with_its_island() {
        let range = (12., 1920. - 12. - 420.);
        let island = |start, end| Some((start, end));
        assert_eq!(
            align_to_island(1600., island(1700., 1840.), 420., range),
            1420.
        );
        assert_eq!(align_to_island(-100., island(40., 200.), 420., range), 40.);
        assert_eq!(align_to_island(700., island(800., 900.), 420., range), 700.);
        assert_eq!(align_to_island(1600., None, 420., range), range.1);
        assert_eq!(
            align_to_island(range.1, island(1700., 1840.), 420., range),
            range.1
        );
        assert_eq!(
            align_to_island(range.0, island(40., 200.), 420., range),
            range.0
        );

        let vertical = (12., 1080. - 12. - 540.);
        assert_eq!(
            align_to_island(680., island(900., 1000.), 540., vertical),
            460.
        );
    }
}
