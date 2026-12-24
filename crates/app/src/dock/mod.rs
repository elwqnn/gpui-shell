//! Dock UI: pinned + running app icons, shown as a standalone layer-shell
//! window per configured monitor.

pub mod config;
mod context_menu;
mod item;
mod placement;
mod visibility;
mod window;

pub use config::{DockConfig, DockHoverEffect, DockMonitors, DockStyle, DockVisibility};
pub(crate) use window::{Layout, reload};

use gpui::{
    AnimationExt as _, AnyElement, App, Bounds, Context, DisplayId, Pixels, Point, Render, Size,
    Window, div, point, prelude::*, px,
};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use ui::patterns::dock::{
    CellContent, DockCell, chrome_length, chrome_thickness, dock_row, hidden_strip, hover_reserve,
    menu_size,
};
use ui::{ActiveTheme, StyledExt, motion};

use crate::config::{ActiveConfig, Config, ConfigSignals, State};
use crate::state::{AppState, Watched, display_id_for_window, watch};
use item::{DockItem, build_dock_items};
use placement::*;
use visibility::*;

const DOCK_REVEAL_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(750);
const DOCK_INITIAL_HIDE_DELAY: std::time::Duration = std::time::Duration::from_millis(750);

/// The right-click menu is open.
fn dock_menu_is_open(cx: &App) -> bool {
    matches!(
        crate::windows::ShellWindows::active_panel(cx),
        Some(crate::windows::PanelId::DockMenu(_))
    )
}

/// Retain only the windows on a resolved compositor monitor. When the monitor
/// cannot be resolved, retain every window so the dock remains useful.
fn windows_for_monitor(
    windows: &[services::Window],
    monitor_name: Option<&str>,
) -> Vec<services::Window> {
    match monitor_name {
        Some(monitor_name) => windows
            .iter()
            .filter(|window| window.monitor == monitor_name)
            .cloned()
            .collect(),
        None => windows.to_vec(),
    }
}

fn dock_items(
    windows: &[services::Window],
    apps: &[services::Application],
    pinned: &[String],
    monitor_name: Option<&str>,
) -> Vec<DockItem> {
    let scoped_windows = windows_for_monitor(windows, monitor_name);
    build_dock_items(&scoped_windows, apps, pinned)
}

fn dock_item_count(
    windows: &[services::Window],
    apps: &[services::Application],
    pinned: &[String],
    monitor_name: Option<&str>,
) -> usize {
    dock_items(windows, apps, pinned, monitor_name).len()
}

fn activation_index(windows: &[services::Window], previous: Option<usize>) -> Option<usize> {
    match windows {
        [] => None,
        [window] if window.is_focused => None,
        [_] => Some(0),
        windows => Some(previous.map_or_else(
            || {
                windows
                    .iter()
                    .position(|window| window.is_focused)
                    .map_or(0, |index| (index + 1) % windows.len())
            },
            |index| (index + 1) % windows.len(),
        )),
    }
}

fn dock_item_can_be_pinned(item: &DockItem) -> bool {
    item.exec.is_some()
}

fn toggled_pins(pinned: &mut Vec<String>, item_key: &str) {
    if let Some(pos) = pinned.iter().position(|pin| pin == item_key) {
        pinned.remove(pos);
    } else {
        pinned.push(item_key.to_string());
    }
}

pub use ui::patterns::dock::icon_size;

/// The chrome, plus room on its far side for a cell the hover moves past it.
fn dock_window_size(
    position: ui::patterns::BarEdge,
    icon_size: f32,
    item_count: usize,
    hover_effect: config::DockHoverEffect,
) -> Size<gpui::Pixels> {
    let length = px(chrome_length(icon_size, item_count));
    let thickness = px(chrome_thickness(icon_size) + hover_reserve(hover_effect, icon_size));
    if position.is_vertical() {
        Size::new(thickness, length)
    } else {
        Size::new(length, thickness)
    }
}

/// The dock window's size on `display`: fitted to its `item_count` apps
/// and the launcher button, or, stretched, the whole edge less the gap it
/// keeps at both ends.
fn dock_extent(
    config: &DockConfig,
    item_count: usize,
    display: Size<gpui::Pixels>,
) -> Size<gpui::Pixels> {
    let fitted = dock_window_size(
        config.position,
        icon_size(),
        item_count.max(1) + usize::from(config.launcher),
        config.hover_effect,
    );
    if !config.stretch {
        return fitted;
    }
    let length = |extent: gpui::Pixels| (extent - px(config.edge_gap() * 2.)).max(px(1.));
    if config.position.is_vertical() {
        Size::new(fitted.width, length(display.height))
    } else {
        Size::new(length(display.width), fitted.height)
    }
}

fn grow_across(
    position: ui::patterns::BarEdge,
    size: Size<gpui::Pixels>,
    delta: gpui::Pixels,
) -> Size<gpui::Pixels> {
    if position.is_vertical() {
        Size::new(size.width + delta, size.height)
    } else {
        Size::new(size.width, size.height + delta)
    }
}

/// The edge gap is inside the window, so the hidden strip can sit on the edge.
fn dock_window_extent(
    config: &DockConfig,
    item_count: usize,
    display: Size<gpui::Pixels>,
) -> Size<gpui::Pixels> {
    let size = dock_extent(config, item_count, display);
    grow_across(config.position, size, px(config.edge_gap()))
}

/// The gap strip on the dock edge passes input to the windows under it.
fn dock_input_region(
    position: ui::patterns::BarEdge,
    window: Size<gpui::Pixels>,
    gap: gpui::Pixels,
) -> Bounds<gpui::Pixels> {
    use ui::patterns::BarEdge;
    let size = grow_across(position, window, -gap);
    let origin = match position {
        BarEdge::Top => point(px(0.), gap),
        BarEdge::Left => point(gap, px(0.)),
        BarEdge::Bottom | BarEdge::Right => point(px(0.), px(0.)),
    };
    Bounds { origin, size }
}

/// Top, right, bottom, left.
fn dock_margin(config: &DockConfig) -> (gpui::Pixels, gpui::Pixels, gpui::Pixels, gpui::Pixels) {
    use ui::patterns::BarEdge;
    let gap = px(config.edge_gap());
    let mut margin = (gap, gap, gap, gap);
    match config.position {
        BarEdge::Top => margin.0 = px(0.),
        BarEdge::Right => margin.1 = px(0.),
        BarEdge::Bottom => margin.2 = px(0.),
        BarEdge::Left => margin.3 = px(0.),
    }
    margin
}

/// The dock's extent across its edge: what it reserves when asked to.
fn dock_thickness(config: &DockConfig, size: Size<gpui::Pixels>) -> gpui::Pixels {
    if config.position.is_vertical() {
        size.width
    } else {
        size.height
    }
}

/// How many cells the dock shows with `items` apps: none when it is off or
/// empty. A side of the frame keeps one, since the frame leaves that edge to it.
fn cells(config: &Config, items: usize) -> usize {
    let dock = &config.dock;
    if !dock.enabled {
        return 0;
    }
    let side = config.has_frame() && config.dock_is_frame_side();
    (items + usize::from(dock.launcher)).max(usize::from(side))
}

/// The space a dock with `reserve_space` keeps windows off, its edge gap
/// included and capped on `display_id`.
fn zone(config: &Config, items: usize, display_id: Option<DisplayId>, cx: &App) -> Pixels {
    let dock = &config.dock;
    let thickness = thickness(dock, cells(config, items));
    if !dock.reserve_space || thickness == 0. {
        return px(0.);
    }
    px(thickness + dock.edge_gap()).min(crate::state::max_zone(
        display_id,
        dock.position.is_vertical(),
        cx,
    ))
}

/// [`zone`] of the dock on `display_id`, as it is now.
pub fn reserved(display_id: Option<DisplayId>, cx: &App) -> Pixels {
    let dock = &cx.config().dock;
    if !dock.enabled || !dock.reserve_space {
        return px(0.);
    }
    let state = AppState::compositor(cx).get();
    let items = dock_item_count(
        &state.windows,
        AppState::applications(cx).all(),
        State::pinned(cx),
        monitor_name_for_display(display_id, &state, cx).as_deref(),
    );
    zone(cx.config(), items, display_id, cx)
}

/// The dock's extent across its edge with `cells` in it, 0 without any.
pub fn thickness(config: &DockConfig, cells: usize) -> f32 {
    if !config.enabled || cells == 0 {
        return 0.;
    }
    let size = dock_window_size(config.position, icon_size(), 1, config.hover_effect);
    f32::from(dock_thickness(config, size))
}

/// The dock's own view, rendered in a standalone layer-shell window.
pub(super) struct Dock {
    display_id: Option<DisplayId>,
    state: Watched<services::CompositorState>,
    cycle_index: HashMap<String, usize>,
    revealed: bool,
    hidden_by_rule: bool,
    pointer_inside: bool,
    /// A rehide timer is waiting for the dock's menu to close.
    menu_hold: bool,
    /// The pending hide after the dock turns hidden by rule.
    hide_timer: services::Latest,
    /// The pending hide after a reveal; arming it also cancels `hide_timer`.
    rehide_timer: services::Latest,
    input_region: crate::windows::InputRegion,
    /// The exclusive zone last set, while the dock reserves its space.
    zone: Option<Pixels>,
    /// The hidden strip showed last frame, so the next full render slides in.
    strip_shown: bool,
    fit: crate::windows::WindowFit,
    /// Reveals from the strip so far; keys the slide-in.
    reveals: usize,
    /// Apps just launched from the dock, bouncing until [`launch_bounce`] ends.
    launching: HashSet<String>,
}

/// About the rise of a bouncy spring, so the icon turns back at its peak.
fn launch_bounce() -> Duration {
    Duration::from_secs_f32(ui::tokens().motion.bouncy.settle_ms / 2000.)
}

impl Dock {
    pub(super) fn new(display_id: Option<DisplayId>, cx: &mut Context<Self>) -> Self {
        let state = Watched::new_with(
            cx,
            AppState::compositor,
            |this| &mut this.state,
            |this, _, cx| this.update_visibility(cx),
        );
        let signals = ConfigSignals::global(cx);
        let (dock, pinned) = (signals.dock.signal_cloned(), signals.pinned.signal_cloned());
        watch(cx, dock, |this, _, cx| {
            this.update_visibility(cx);
            cx.notify();
        });
        watch(cx, pinned, |this, _, cx| {
            this.update_visibility(cx);
            cx.notify();
        });

        let mut dock = Self {
            display_id,
            state,
            cycle_index: HashMap::new(),
            revealed: true,
            hidden_by_rule: false,
            pointer_inside: false,
            menu_hold: false,
            hide_timer: Default::default(),
            rehide_timer: Default::default(),
            input_region: Default::default(),
            zone: None,
            strip_shown: false,
            fit: Default::default(),
            reveals: 0,
            launching: HashSet::new(),
        };
        dock.update_visibility(cx);
        dock
    }

    fn current_monitor_name(&self, cx: &App) -> Option<String> {
        monitor_name_for_display(self.display_id, &self.state, cx)
    }

    fn dock_size(&self, item_count: usize, cx: &App) -> Size<gpui::Pixels> {
        dock_extent(
            &cx.config().dock,
            item_count,
            crate::state::display_extent(self.display_id, cx),
        )
    }

    /// Re-run the hide rule against the latest compositor state and config.
    fn update_visibility(&mut self, cx: &mut Context<Self>) {
        let dock_size = self.dock_size(self.items(cx).len(), cx);
        let hide_behavior = self.hide_behavior(dock_size, cx);
        let is_hidden_by_rule = hide_behavior.hides();
        match initial_hide_action(self.hidden_by_rule, hide_behavior) {
            InitialHideAction::Reveal => {
                self.hide_timer.begin();
                self.revealed = true;
            }
            InitialHideAction::Keep => {
                self.revealed = revealed_after_visibility_update(
                    self.hidden_by_rule,
                    self.revealed,
                    is_hidden_by_rule,
                );
            }
            InitialHideAction::HideNow => self.revealed = false,
            InitialHideAction::ScheduleDelayedHide => self.schedule_hide(false, cx),
        }
        self.hidden_by_rule = is_hidden_by_rule;

        if self.pointer_inside {
            self.revealed = true;
        }

        // Stay revealed while a dock menu is open; the timer re-arms until it closes.
        if dock_menu_is_open(cx) {
            self.revealed = true;
            if !self.menu_hold {
                self.menu_hold = true;
                self.schedule_hide(true, cx);
            }
        }
    }

    /// Whether the dock should be hidden for the configured visibility mode.
    fn hide_behavior(&self, dock_size: Size<gpui::Pixels>, cx: &App) -> DockHideBehavior {
        let monitor_name = self.current_monitor_name(cx);
        let focused_window = self.state.active_window();

        // Our own window holds the keyboard; the windows underneath did not move.
        if focused_window.is_none() && crate::windows::ShellWindows::holds_keyboard_focus(cx) {
            return if self.hidden_by_rule {
                DockHideBehavior::Immediate
            } else {
                DockHideBehavior::Visible
            };
        }

        let intelligent_hide =
            || focused_window_is_on_other_monitor(focused_window, monitor_name.as_deref());

        match cx.config().dock.effective_visibility() {
            config::DockVisibility::AlwaysVisible => DockHideBehavior::Visible,
            config::DockVisibility::IntelligentHide => {
                if intelligent_hide() {
                    DockHideBehavior::Delayed
                } else {
                    DockHideBehavior::Visible
                }
            }
            config::DockVisibility::DodgeWindows => dodge_windows_hide_behavior(
                &self.state.windows,
                monitor_name.as_deref().and_then(|monitor_name| {
                    self.state
                        .monitors
                        .iter()
                        .find(|monitor| monitor.name == monitor_name)
                }),
                cx.config().dock.geometry(),
                dock_size,
            ),
        }
    }

    fn set_pointer_inside(&mut self, inside: bool, cx: &mut Context<Self>) {
        if inside == self.pointer_inside {
            return;
        }
        self.pointer_inside = inside;
        if inside {
            self.cancel_hide();
        } else if self.hidden_by_rule {
            self.schedule_hide(true, cx);
        }
    }

    fn cancel_hide(&self) {
        self.hide_timer.begin();
        self.rehide_timer.begin();
    }

    /// Hide after a delay unless the pointer or a newer timer keeps the dock;
    /// an open dock menu re-arms it. A rehide follows a reveal, the other an
    /// initial hide by rule.
    fn schedule_hide(&mut self, rehide: bool, cx: &mut Context<Self>) {
        let (latest, delay) = if rehide {
            self.hide_timer.begin();
            (self.rehide_timer.clone(), DOCK_REVEAL_TIMEOUT)
        } else {
            (self.hide_timer.clone(), DOCK_INITIAL_HIDE_DELAY)
        };
        let timer = cx.background_executor().timer(delay);
        let dock = cx.weak_entity();
        crate::task::spawn_latest(cx, &latest, timer, move |(), cx| {
            dock.update(cx, |this, cx| {
                if !this.pointer_inside && dock_menu_is_open(cx) {
                    this.schedule_hide(rehide, cx);
                    return;
                }
                if rehide {
                    this.menu_hold = false;
                }
                if !this.pointer_inside && this.hidden_by_rule {
                    this.revealed = false;
                    cx.notify();
                }
            })
            .ok();
        });
    }

    fn items(&self, cx: &App) -> Vec<DockItem> {
        let apps = AppState::applications(cx).all();
        dock_items(
            &self.state.windows,
            apps,
            State::pinned(cx),
            self.current_monitor_name(cx).as_deref(),
        )
    }

    /// Launch a pinned app, focus a single window, or cycle a window group.
    fn activate(&mut self, item: &DockItem, cx: &mut Context<Self>) {
        let index = activation_index(&item.windows, self.cycle_index.get(&item.key).copied());
        // Its one window already has focus.
        if !item.windows.is_empty() && index.is_none() {
            return;
        }
        if let Some(index) = index
            && item.windows.len() > 1
        {
            self.cycle_index.insert(item.key.clone(), index);
        }
        let window = index.map(|index| &item.windows[index]);
        let app = item
            .exec
            .as_ref()
            .map(|_| services::Target::App(item.key.clone()));
        if window.is_none() && app.is_some() && motion::Transition::Bounce.runs(cx) {
            let key = item.key.clone();
            self.launching.insert(key.clone());
            cx.notify();
            crate::task::after(cx, launch_bounce(), move |this, cx| {
                this.launching.remove(&key);
                cx.notify();
            });
        }
        crate::state::focus_or_launch(window, app, cx);
    }

    fn cell(&self, content: CellContent, windows: Vec<bool>, cx: &App) -> DockCell {
        let dock = &cx.config().dock;
        DockCell {
            edge: dock.position,
            icon_size: icon_size(),
            hover: dock.hover_effect,
            hovered: false,
            pressed: false,
            content,
            windows,
            bounce: false,
        }
    }

    fn render_item(
        &self,
        item: &DockItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let content = match &item.icon_path {
            Some(path) => CellContent::Image(path.clone().into()),
            None => CellContent::letter(&item.name),
        };
        let windows = item
            .windows
            .iter()
            .map(|window| window.is_focused)
            .collect();
        let bounds = ui::BoundsSlot::default();
        let item_key = item.key.clone();
        let bounce = self.launching.contains(&item.key);
        DockCell {
            bounce,
            ..self.cell(content, windows, cx)
        }
        .render(item.key.clone(), window, cx)
        .relative()
        .cursor_pointer()
        .child(ui::bounds_of(&bounds))
        .child(crate::windows::tooltip_zone(
            item.key.clone(),
            cx.config().dock.position,
            (item.name.clone().into(), None),
            window,
            cx,
        ))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _event, _window, cx| {
                if let Some(item) = this.items(cx).into_iter().find(|item| item.key == item_key) {
                    this.activate(&item, cx);
                }
            }),
        )
        .on_mouse_down(gpui::MouseButton::Right, {
            let item = item.clone();
            cx.listener(move |_this, event: &gpui::MouseDownEvent, window, cx| {
                let dock = &cx.config().dock;
                let body = grow_across(dock.position, window.viewport_size(), -px(dock.edge_gap()));
                let anchor = menu_anchor(
                    dock.position,
                    icon_size(),
                    bounds.get(),
                    event.position,
                    body,
                );
                let rows = context_menu::row_count(&item);
                let size = crate::windows::PanelSize::fit_height(move || menu_size(rows));
                let placement = dock_panel_placement_from_event(
                    dock.geometry(),
                    anchor,
                    window,
                    cx,
                    body,
                    size.initial(),
                );
                let id = crate::windows::PanelId::DockMenu(item.key.clone());
                let item = item.clone();
                let display_id = display_id_for_window(window, cx);
                crate::windows::ShellWindows::toggle_panel_on_display(
                    cx,
                    display_id,
                    id,
                    size,
                    placement,
                    gpui::layer_shell::KeyboardInteractivity::OnDemand,
                    move |_| context_menu::DockContextMenu { item },
                );
            })
        })
        .into_any_element()
    }

    fn render_launcher(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let icon = cx.config().bar.modules.launcher_btn.icon();
        self.cell(CellContent::Glyph(icon), Vec::new(), cx)
            .render("dock-launcher", window, cx)
            .cursor_pointer()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|_this, _event, _window, cx| crate::launcher::toggle(None, cx)),
            )
            .into_any_element()
    }
}

/// The point the menu opens from: the item's centre along the dock, the
/// chrome's far side across it.
fn menu_anchor(
    position: ui::patterns::BarEdge,
    icon_size: f32,
    item: Option<Bounds<Pixels>>,
    click: Point<Pixels>,
    viewport: Size<Pixels>,
) -> Point<Pixels> {
    use ui::patterns::BarEdge;
    let centre = item.map_or(click, |item| item.center());
    let chrome = px(chrome_thickness(icon_size));
    match position {
        BarEdge::Bottom => point(centre.x, viewport.height - chrome),
        BarEdge::Top => point(centre.x, chrome),
        BarEdge::Left => point(chrome, centre.y),
        BarEdge::Right => point(viewport.width - chrome, centre.y),
    }
}

impl Render for Dock {
    #[allow(refining_impl_trait)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use ui::patterns::BarEdge;
        window.set_rem_size(cx.theme().font_size());
        let position = cx.config().dock.position;
        let items = self.items(cx);
        let dock_size = self.dock_size(items.len(), cx);
        let is_vertical = position.is_vertical();

        if cx.config().dock.reserve_space {
            let zone = zone(cx.config(), items.len(), self.display_id, cx);
            if self.zone.replace(zone) != Some(zone) {
                window.set_exclusive_zone(zone);
                cx.defer(crate::notification::popup::reopen);
            }
        }
        if cells(cx.config(), items.len()) == 0 {
            self.input_region.set(window, Vec::new());
            // No leave event comes from a window that takes no input.
            self.pointer_inside = false;
            return div().into_any_element();
        }

        if !self.revealed {
            let strip_size = hidden_strip_size(position, dock_size);
            self.fit.request(window, strip_size);
            self.input_region.set(
                window,
                vec![dock_input_region(position, strip_size, px(0.))],
            );
            self.strip_shown = true;
            return hidden_strip(position, cx)
                .id("dock-hidden-strip")
                .on_mouse_move(cx.listener(|this, _event, _window, cx| {
                    this.pointer_inside = true;
                    this.cancel_hide();
                    this.revealed = true;
                    cx.notify();
                }))
                .into_any_element();
        }

        if std::mem::take(&mut self.strip_shown) {
            self.reveals += 1;
        }
        let (chrome_style, launcher, gap, icon_size) = {
            let dock = &cx.config().dock;
            (
                dock.chrome_style(),
                dock.launcher,
                px(dock.edge_gap()),
                icon_size(),
            )
        };
        // A stretched dock's length is the compositor's to set between the
        // anchors; asking for it again every frame would only argue with it.
        let wanted = if chrome_style.stretch {
            let viewport = window.viewport_size();
            if is_vertical {
                Size::new(dock_size.width, viewport.height)
            } else {
                Size::new(viewport.width, dock_size.height)
            }
        } else {
            dock_size
        };
        let wanted = grow_across(position, wanted, gap);
        self.fit.request(window, wanted);
        self.input_region
            .set(window, vec![dock_input_region(position, wanted, gap)]);
        let elements: Vec<AnyElement> = items
            .iter()
            .map(|item| self.render_item(item, window, cx))
            .collect();
        let launcher = launcher.then(|| self.render_launcher(window, cx));
        let chrome = dock_row(chrome_style, launcher, elements, cx);
        // Slides in from off screen after a reveal from the strip: a whole-dock
        // distance, not an enter lift, on a spring so a quick hide retargets it.
        let away = chrome_thickness(icon_size) + f32::from(gap);
        let edge = position;
        let chrome = chrome.with_spring(
            ("dock-reveal", self.reveals),
            motion::spring(motion::Transition::Enter, motion::smooth())
                .to(1.)
                .from(if self.reveals > 0 { 0. } else { 1. }),
            move |chrome, t| {
                let shift = edge.toward(away * (1. - t));
                chrome.left(shift.x).top(shift.y)
            },
        );

        let root = div()
            .id("dock")
            .size_full()
            .flex()
            .ui_font()
            .map(|root| match position {
                BarEdge::Bottom => root.flex_col().justify_end().pb(gap),
                BarEdge::Top => root.flex_col().pt(gap),
                BarEdge::Left => root.pl(gap),
                BarEdge::Right => root.justify_end().pr(gap),
            });
        crate::windows::track_pointer(root, cx, Self::set_pointer_inside)
            .child(chrome)
            .into_any_element()
    }
}

/// Toggle whether `item_key` (a desktop file id) is in the pinned list,
/// persisting the change.
pub(crate) fn toggle_pin(item_key: &str, cx: &mut App) {
    let mut pinned = State::pinned(cx).to_vec();
    toggled_pins(&mut pinned, item_key);
    State::set_pinned(pinned, cx);
}

#[cfg(test)]
mod tests {
    use super::config::{DockAlign, DockConfig, DockGeometry, DockStyle};
    use super::{
        DockHideBehavior, DockHoverEffect, InitialHideAction, activation_index,
        dock_bounds_in_compositor_space, dock_extent, dock_input_region, dock_item_can_be_pinned,
        dock_item_count, dock_margin, dock_panel_placement, dock_thickness, dock_window_extent,
        dock_window_size, dodge_windows_hide_behavior, focused_window_is_on_other_monitor,
        geometry_overlaps_dock, hidden_strip_size, initial_hide_action, menu_anchor, menu_size,
        revealed_after_visibility_update, toggled_pins, windows_for_monitor,
    };
    use gpui::{Bounds, Size, layer_shell::Anchor, point, px};
    use std::path::PathBuf;
    use ui::patterns::BarEdge;

    fn app(name: &str, desktop_file: &str) -> services::Application {
        services::Application {
            name: name.to_string(),
            exec: name.to_string(),
            icon: None,
            icon_path: None,
            description: None,
            desktop_file: PathBuf::from(format!("/usr/share/applications/{desktop_file}")),
            startup_wm_class: None,
            categories: Vec::new(),
            keywords: Vec::new(),
            mime_types: Vec::new(),
            terminal: false,
        }
    }

    fn window(id: &str, monitor: &str) -> services::Window {
        services::Window {
            id: id.to_string(),
            app_id: "test-app".to_string(),
            title: "Test window".to_string(),
            monitor: monitor.to_string(),
            workspace_id: 1,
            ..Default::default()
        }
    }

    #[test]
    fn intelligent_hide_only_hides_for_a_focused_window_on_another_monitor() {
        let focused = window("focused", "HDMI-A-1");

        assert!(!focused_window_is_on_other_monitor(None, Some("HDMI-A-1")));
        assert!(!focused_window_is_on_other_monitor(
            Some(&focused),
            Some("HDMI-A-1")
        ));
        assert!(focused_window_is_on_other_monitor(
            Some(&focused),
            Some("eDP-1")
        ));
        assert!(focused_window_is_on_other_monitor(Some(&focused), None));
    }

    #[test]
    fn dodge_windows_hides_only_for_strictly_overlapping_geometry() {
        let dock = Bounds::new(point(px(100.0), px(900.0)), gpui::size(px(200.0), px(50.0)));

        assert!(geometry_overlaps_dock(
            services::WindowGeometry {
                x: 150,
                y: 850,
                width: 200,
                height: 100,
            },
            dock,
        ));
        assert!(!geometry_overlaps_dock(
            services::WindowGeometry {
                x: 300,
                y: 900,
                width: 100,
                height: 50,
            },
            dock,
        ));
        assert!(!geometry_overlaps_dock(
            services::WindowGeometry {
                x: 100,
                y: 950,
                width: 200,
                height: 50,
            },
            dock,
        ));
    }

    /// A 1920x1080 monitor at the origin showing workspace 1.
    fn monitor() -> services::Monitor {
        services::Monitor {
            name: "eDP-1".to_string(),
            active_workspace_id: 1,
            width: 1920,
            height: 1080,
            scale: 1.0,
            ..Default::default()
        }
    }

    fn placed(
        window: services::Window,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> services::Window {
        services::Window {
            geometry: Some(services::WindowGeometry {
                x,
                y,
                width,
                height,
            }),
            ..window
        }
    }

    /// The floating inset the tests place the dock at.
    const GAP: f32 = 8.0;
    fn geometry(position: BarEdge) -> DockGeometry {
        DockGeometry {
            position,
            gap: GAP,
            align: DockAlign::Center,
        }
    }
    const DOCK: Size<gpui::Pixels> = Size {
        width: px(200.0),
        height: px(61.0),
    };

    #[test]
    fn dodge_windows_hides_for_any_window_covering_the_dock_on_the_current_workspace() {
        let monitor = monitor();
        let dodge = |windows: &[services::Window]| {
            dodge_windows_hide_behavior(windows, Some(&monitor), geometry(BarEdge::Bottom), DOCK)
        };
        let tiled = placed(window("tiled", "eDP-1"), 0, 0, 1920, 1080);
        let floating = placed(window("floating", "eDP-1"), 100, 100, 400, 300);

        assert_eq!(dodge(&[]), DockHideBehavior::Visible);
        assert_eq!(
            dodge(std::slice::from_ref(&floating)),
            DockHideBehavior::Visible
        );
        // Unfocused windows count too: the dock dodges what is on screen.
        assert_eq!(
            dodge(&[floating.clone(), tiled.clone()]),
            DockHideBehavior::Immediate
        );

        let elsewhere = services::Window {
            workspace_id: 2,
            ..tiled.clone()
        };
        let other_monitor = services::Window {
            monitor: "HDMI-A-1".to_string(),
            ..tiled.clone()
        };
        let minimized = services::Window {
            is_minimized: true,
            ..tiled.clone()
        };
        assert_eq!(
            dodge(&[elsewhere, other_monitor, minimized]),
            DockHideBehavior::Visible
        );
        assert_eq!(
            dodge_windows_hide_behavior(&[tiled], None, geometry(BarEdge::Bottom), DOCK),
            DockHideBehavior::Visible
        );
    }

    #[test]
    fn dodge_windows_treats_unplaced_windows_as_covering_the_dock() {
        let monitor = monitor();
        let niri_window = window("column", "eDP-1");

        assert_eq!(
            dodge_windows_hide_behavior(
                std::slice::from_ref(&niri_window),
                Some(&monitor),
                geometry(BarEdge::Bottom),
                DOCK
            ),
            DockHideBehavior::Immediate
        );
        let elsewhere = services::Window {
            workspace_id: 2,
            ..niri_window
        };
        assert_eq!(
            dodge_windows_hide_behavior(
                &[elsewhere],
                Some(&monitor),
                geometry(BarEdge::Bottom),
                DOCK
            ),
            DockHideBehavior::Visible
        );
    }

    #[test]
    fn dock_bounds_follow_the_monitor_scale() {
        let monitor = services::Monitor {
            width: 3840,
            height: 2160,
            scale: 2.0,
            ..monitor()
        };

        let dock_bounds =
            dock_bounds_in_compositor_space(geometry(BarEdge::Bottom), DOCK, &monitor);

        // Logical 1920x1080: centered, 8px above the bottom edge.
        assert_eq!(dock_bounds.origin, point(px(860.0), px(1011.0)));
    }

    #[test]
    fn visibility_transition_keeps_a_pointer_revealed_dock_open_until_rehide() {
        assert!(!revealed_after_visibility_update(false, true, true));
        assert!(revealed_after_visibility_update(true, true, true));
        assert!(!revealed_after_visibility_update(true, false, true));
        assert!(revealed_after_visibility_update(true, false, false));
    }

    #[test]
    fn initial_intelligent_hide_is_delayed_but_dodge_overlap_hides_immediately() {
        assert_eq!(
            initial_hide_action(false, DockHideBehavior::Delayed),
            InitialHideAction::ScheduleDelayedHide
        );
        assert_eq!(
            initial_hide_action(false, DockHideBehavior::Immediate),
            InitialHideAction::HideNow
        );
        assert_eq!(
            initial_hide_action(true, DockHideBehavior::Delayed),
            InitialHideAction::Keep
        );
        assert_eq!(
            initial_hide_action(true, DockHideBehavior::Visible),
            InitialHideAction::Reveal
        );
    }

    #[test]
    fn the_dock_input_region_leaves_out_the_edge_gap() {
        let region = |position, gap: f32| {
            let r = dock_input_region(position, Size::new(px(300.0), px(73.0)), px(gap));
            (r.origin.x, r.origin.y, r.size.width, r.size.height)
        };
        let side = |position, gap: f32| {
            let r = dock_input_region(position, Size::new(px(73.0), px(300.0)), px(gap));
            (r.origin.x, r.origin.y, r.size.width, r.size.height)
        };
        let full = (px(0.0), px(0.0), px(300.0), px(73.0));
        let full_side = (px(0.0), px(0.0), px(73.0), px(300.0));

        assert_eq!(
            region(BarEdge::Bottom, 12.0),
            (px(0.0), px(0.0), px(300.0), px(61.0))
        );
        assert_eq!(
            region(BarEdge::Top, 12.0),
            (px(0.0), px(12.0), px(300.0), px(61.0))
        );
        assert_eq!(
            side(BarEdge::Left, 12.0),
            (px(12.0), px(0.0), px(61.0), px(300.0))
        );
        assert_eq!(
            side(BarEdge::Right, 12.0),
            (px(0.0), px(0.0), px(61.0), px(300.0))
        );
        assert_eq!(region(BarEdge::Bottom, 0.0), full);
        assert_eq!(region(BarEdge::Top, 0.0), full);
        assert_eq!(side(BarEdge::Left, 0.0), full_side);
        assert_eq!(side(BarEdge::Right, 0.0), full_side);
    }

    #[test]
    fn hidden_strip_resizes_along_the_dock_edge() {
        let dock_size = Size::new(px(200.0), px(61.0));

        assert_eq!(
            hidden_strip_size(BarEdge::Bottom, dock_size),
            Size::new(px(200.0), px(8.0))
        );
        assert_eq!(
            hidden_strip_size(BarEdge::Left, dock_size),
            Size::new(px(8.0), px(61.0))
        );
    }

    #[test]
    fn dodge_windows_uses_compositor_coordinates_for_nonzero_monitor_origins() {
        let monitor = services::Monitor {
            name: "HDMI-A-1".to_string(),
            x: 1920,
            y: 100,
            width: 2560,
            height: 1440,
            scale: 1.0,
            ..Default::default()
        };
        let dock_bounds = dock_bounds_in_compositor_space(
            geometry(BarEdge::Bottom),
            Size::new(px(200.0), px(61.0)),
            &monitor,
        );

        assert_eq!(dock_bounds.origin, point(px(3100.0), px(1471.0)));
        assert!(geometry_overlaps_dock(
            services::WindowGeometry {
                x: 3100,
                y: 1450,
                width: 200,
                height: 100,
            },
            dock_bounds,
        ));
    }

    #[test]
    fn windows_for_monitor_only_keeps_windows_on_that_monitor() {
        let windows = vec![window("1", "eDP-1"), window("2", "HDMI-A-1")];

        let scoped = windows_for_monitor(&windows, Some("HDMI-A-1"));

        assert_eq!(scoped.len(), 1);
        assert_eq!(scoped[0].id, "2");
    }

    #[test]
    fn windows_for_monitor_without_a_resolved_monitor_keeps_all_windows() {
        let windows = vec![window("1", "eDP-1"), window("2", "HDMI-A-1")];

        let scoped = windows_for_monitor(&windows, None);

        assert_eq!(scoped, windows);
    }

    #[test]
    fn dock_item_count_includes_pinned_and_monitor_local_unpinned_items() {
        let windows = vec![window("1", "HDMI-A-1"), window("2", "eDP-1")];
        let apps = vec![app("Pinned", "pinned.desktop")];

        let count = dock_item_count(
            &windows,
            &apps,
            &["pinned.desktop".to_string()],
            Some("HDMI-A-1"),
        );

        assert_eq!(count, 2);
    }

    #[test]
    fn dock_window_size_matches_horizontal_item_extent() {
        let size = dock_window_size(BarEdge::Bottom, 40.0, 2, DockHoverEffect::None);

        assert_eq!(size, Size::new(px(104.0), px(62.0)));
    }

    #[test]
    fn dock_window_size_puts_the_indicator_across_a_vertical_dock() {
        let size = dock_window_size(BarEdge::Left, 40.0, 2, DockHoverEffect::None);

        assert_eq!(size, Size::new(px(62.0), px(104.0)));
    }

    #[test]
    fn a_lift_stays_inside_the_dock_padding() {
        let horizontal = dock_window_size(BarEdge::Bottom, 40.0, 2, DockHoverEffect::Lift);
        let vertical = dock_window_size(BarEdge::Left, 40.0, 2, DockHoverEffect::Lift);

        assert_eq!(horizontal, Size::new(px(104.0), px(62.0)));
        assert_eq!(vertical, Size::new(px(62.0), px(104.0)));
    }

    /// Stretched, the dock runs the length of its edge less the gap at both
    /// ends, keeps its fitted thickness, and reserves that thickness.
    #[test]
    fn a_stretched_dock_spans_its_edge_and_reserves_its_thickness() {
        let display = Size::new(px(1920.0), px(1080.0));
        let fitted = DockConfig {
            hover_effect: DockHoverEffect::None,
            ..Default::default()
        };
        assert_eq!(
            dock_extent(&fitted, 2, display),
            Size::new(px(104.0), px(62.0))
        );

        let floating = DockConfig {
            stretch: true,
            ..fitted.clone()
        };
        let size = dock_extent(&floating, 2, display);
        assert_eq!(size, Size::new(px(1896.0), px(62.0)));
        assert_eq!(dock_thickness(&floating, size), px(62.0));

        let attached = DockConfig {
            style: DockStyle::Attached,
            position: BarEdge::Left,
            ..floating
        };
        let size = dock_extent(&attached, 2, display);
        assert_eq!(size, Size::new(px(62.0), px(1080.0)));
        assert_eq!(dock_thickness(&attached, size), px(62.0));
    }

    /// An attached dock sits on the edge itself, so the geometry the dodge
    /// rule and the menus work from has no inset.
    #[test]
    fn an_attached_dock_has_no_edge_gap() {
        let attached = DockConfig {
            style: DockStyle::Attached,
            ..Default::default()
        };
        let bounds = dock_bounds_in_compositor_space(attached.geometry(), DOCK, &monitor());
        assert_eq!(bounds.origin, point(px(860.0), px(1019.0)));
    }

    /// A fitted dock aligned to an end keeps its gap from that end.
    #[test]
    fn an_aligned_dock_sits_at_its_end_of_the_edge() {
        let aligned = |align| DockGeometry {
            align,
            ..geometry(BarEdge::Bottom)
        };
        let start = dock_bounds_in_compositor_space(aligned(DockAlign::Start), DOCK, &monitor());
        assert_eq!(start.origin, point(px(8.0), px(1011.0)));
        let end = dock_bounds_in_compositor_space(aligned(DockAlign::End), DOCK, &monitor());
        assert_eq!(end.origin, point(px(1712.0), px(1011.0)));
    }

    #[test]
    fn the_dock_window_has_no_margin_on_its_edge() {
        let display = Size::new(px(1920.0), px(1080.0));
        let floating = DockConfig {
            hover_effect: DockHoverEffect::None,
            ..Default::default()
        };
        let (gap, zero) = (px(12.0), px(0.0));
        assert_eq!(dock_margin(&floating), (gap, gap, zero, gap));
        let size = dock_window_extent(&floating, 2, display);
        assert_eq!(size, Size::new(px(104.0), px(74.0)));
        assert_eq!(dock_thickness(&floating, size), px(74.0));

        let left = DockConfig {
            position: BarEdge::Left,
            ..floating.clone()
        };
        assert_eq!(dock_margin(&left), (gap, gap, gap, zero));
        let top = DockConfig {
            position: BarEdge::Top,
            ..floating.clone()
        };
        assert_eq!(dock_margin(&top), (zero, gap, gap, gap));

        let attached = DockConfig {
            style: DockStyle::Attached,
            position: BarEdge::Right,
            ..floating
        };
        assert_eq!(dock_margin(&attached), (zero, zero, zero, zero));
        assert_eq!(
            dock_window_extent(&attached, 2, display),
            Size::new(px(62.0), px(104.0))
        );
    }

    /// Off or empty, the dock has no thickness, so it reserves nothing. The
    /// launcher button is content, and so is a side of the frame.
    #[test]
    fn a_dock_that_is_off_or_empty_has_no_thickness() {
        let shell = |dock: DockConfig, framed| crate::config::Config {
            dock,
            frame: crate::frame::FrameConfig { enabled: framed },
            ..Default::default()
        };
        let depth = |config: &crate::config::Config, items| {
            super::thickness(&config.dock, super::cells(config, items))
        };
        let on = DockConfig::default();
        assert_eq!(depth(&shell(on.clone(), true), 0), 0.);
        assert!(depth(&shell(on.clone(), true), 1) > 0.);

        let off = DockConfig {
            enabled: false,
            launcher: true,
            ..on.clone()
        };
        assert_eq!(depth(&shell(off, true), 3), 0.);

        let launcher = DockConfig {
            launcher: true,
            ..on.clone()
        };
        assert!(depth(&shell(launcher, false), 0) > 0.);

        let taskbar = DockConfig {
            style: DockStyle::Attached,
            stretch: true,
            reserve_space: true,
            ..on
        };
        assert_eq!(depth(&shell(taskbar.clone(), false), 0), 0.);
        assert!(depth(&shell(taskbar, true), 0) > 0.);
    }

    /// The launcher button takes an icon slot of its own.
    #[test]
    fn the_launcher_button_widens_a_fitted_dock_by_one_slot() {
        let display = Size::new(px(1920.0), px(1080.0));
        let plain = DockConfig {
            hover_effect: DockHoverEffect::None,
            ..Default::default()
        };
        let with_launcher = DockConfig {
            launcher: true,
            ..plain.clone()
        };
        assert_eq!(
            dock_extent(&with_launcher, 2, display).width,
            dock_extent(&plain, 3, display).width
        );
    }

    #[test]
    fn dock_window_size_reserves_magnify_lift_for_each_orientation() {
        let horizontal = dock_window_size(BarEdge::Bottom, 40.0, 2, DockHoverEffect::MagnifyLift);
        let vertical = dock_window_size(BarEdge::Left, 40.0, 2, DockHoverEffect::MagnifyLift);

        assert_eq!(horizontal, Size::new(px(104.0), px(74.0)));
        assert_eq!(vertical, Size::new(px(74.0), px(104.0)));
    }

    #[test]
    fn activation_noops_for_the_already_focused_single_window() {
        let focused = services::Window {
            is_focused: true,
            ..window("1", "eDP-1")
        };

        assert_eq!(activation_index(&[focused], None), None);
    }

    #[test]
    fn activation_starts_after_the_focused_group_window_then_cycles() {
        let windows = vec![
            window("1", "eDP-1"),
            services::Window {
                is_focused: true,
                ..window("2", "eDP-1")
            },
            window("3", "eDP-1"),
        ];

        assert_eq!(activation_index(&windows, None), Some(2));
        assert_eq!(activation_index(&windows, Some(2)), Some(0));
        assert_eq!(activation_index(&windows, Some(0)), Some(1));
    }

    #[test]
    fn only_launchable_items_can_be_pinned() {
        let launchable = super::DockItem {
            key: "kitty.desktop".to_string(),
            name: "Kitty".to_string(),
            icon_path: None,
            is_pinned: false,
            windows: Vec::new(),
            exec: Some("kitty".to_string()),
        };
        let unmatched = super::DockItem {
            exec: None,
            ..launchable.clone()
        };

        assert!(dock_item_can_be_pinned(&launchable));
        assert!(!dock_item_can_be_pinned(&unmatched));
    }

    #[test]
    fn toggled_pins_adds_missing_items_and_removes_existing_items() {
        let mut pinned = vec!["firefox.desktop".to_string()];

        toggled_pins(&mut pinned, "kitty.desktop");
        assert_eq!(pinned, ["firefox.desktop", "kitty.desktop"]);

        toggled_pins(&mut pinned, "firefox.desktop");
        assert_eq!(pinned, ["kitty.desktop"]);
    }

    /// The anchor is the item's centre on the chrome's far side, whatever
    /// room the hover effect adds to the window.
    #[test]
    fn the_menu_anchor_sits_on_the_far_side_of_the_chrome() {
        let item = Some(Bounds::new(
            point(px(64.0), px(4.0)),
            Size::new(px(40.0), px(40.0)),
        ));
        let click = point(px(0.0), px(0.0));
        let horizontal = Size::new(px(104.0), px(65.0));
        let vertical = Size::new(px(65.0), px(104.0));

        assert_eq!(
            menu_anchor(BarEdge::Bottom, 40.0, item, click, horizontal),
            point(px(84.0), px(3.0))
        );
        assert_eq!(
            menu_anchor(BarEdge::Top, 40.0, item, click, horizontal),
            point(px(84.0), px(62.0))
        );
        assert_eq!(
            menu_anchor(BarEdge::Left, 40.0, item, click, vertical),
            point(px(62.0), px(24.0))
        );
        assert_eq!(
            menu_anchor(BarEdge::Right, 40.0, item, click, vertical),
            point(px(3.0), px(24.0))
        );
    }

    fn open_menu(
        position: BarEdge,
        anchor: gpui::Point<gpui::Pixels>,
        dock: Size<gpui::Pixels>,
    ) -> (f32, f32, f32, f32) {
        let display = Bounds::new(point(px(0.0), px(0.0)), Size::new(px(1000.0), px(800.0)));
        margin_of(dock_panel_placement(
            geometry(position),
            anchor,
            dock,
            menu_size(2),
            display,
            display,
        ))
    }

    fn margin_of(placement: crate::windows::Placement) -> (f32, f32, f32, f32) {
        let (top, right, bottom, left) = placement.margin.expect("a menu has margins");
        (top.into(), right.into(), bottom.into(), left.into())
    }

    const HORIZONTAL: Size<gpui::Pixels> = Size {
        width: px(104.0),
        height: px(61.0),
    };
    const VERTICAL: Size<gpui::Pixels> = Size {
        width: px(61.0),
        height: px(104.0),
    };

    /// On every side the menu is centred on the item, 8 px off the chrome.
    #[test]
    fn the_dock_menu_opens_8_px_from_the_dock_on_each_side() {
        // Bottom dock top at 731: the menu ends at 723.
        assert_eq!(
            open_menu(BarEdge::Bottom, point(px(78.0), px(0.0)), HORIZONTAL),
            (0.0, 0.0, 77.0, 416.0)
        );
        // Top dock ends at 69.
        assert_eq!(
            open_menu(BarEdge::Top, point(px(26.0), px(61.0)), HORIZONTAL),
            (77.0, 0.0, 0.0, 364.0)
        );
        // Left dock ends at 69; the item centre is at 426.
        assert_eq!(
            open_menu(BarEdge::Left, point(px(61.0), px(78.0)), VERTICAL),
            (352.5, 0.0, 0.0, 77.0)
        );
        // Right dock starts at 931; the item centre is at 374.
        assert_eq!(
            open_menu(BarEdge::Right, point(px(0.0), px(26.0)), VERTICAL),
            (300.5, 0.0, 0.0, 703.0)
        );
    }

    /// A reserved dock is outside the usable area the menu is placed in,
    /// so the menu keeps its gap from the edge of that area.
    #[test]
    fn dock_context_menu_keeps_its_gap_from_a_reserved_dock() {
        let display = Bounds::new(point(px(0.0), px(0.0)), Size::new(px(1000.0), px(800.0)));
        // A 32px bar at the top and the dock's 69px at the bottom are reserved.
        let usable = Bounds::new(point(px(0.0), px(32.0)), Size::new(px(1000.0), px(699.0)));
        let placement = dock_panel_placement(
            geometry(BarEdge::Bottom),
            point(px(78.0), px(0.0)),
            HORIZONTAL,
            menu_size(2),
            display,
            usable,
        );
        assert_eq!(placement.anchor, Anchor::BOTTOM | Anchor::LEFT);
        assert_eq!(margin_of(placement), (0.0, 0.0, 8.0, 416.0));

        let placement = dock_panel_placement(
            geometry(BarEdge::Top),
            point(px(26.0), px(61.0)),
            HORIZONTAL,
            menu_size(2),
            display,
            Bounds::new(point(px(0.0), px(69.0)), Size::new(px(1000.0), px(731.0))),
        );
        assert_eq!(placement.anchor, Anchor::TOP | Anchor::LEFT);
        assert_eq!(margin_of(placement), (8.0, 0.0, 0.0, 364.0));
    }

    #[test]
    fn dock_context_menu_stays_inside_the_usable_bounds() {
        let placement = dock_panel_placement(
            geometry(BarEdge::Bottom),
            point(px(130.0), px(0.0)),
            HORIZONTAL,
            menu_size(2),
            Bounds::new(point(px(0.0), px(0.0)), Size::new(px(300.0), px(200.0))),
            Bounds::new(point(px(20.0), px(10.0)), Size::new(px(260.0), px(170.0))),
        );

        assert_eq!(placement.anchor, Anchor::BOTTOM | Anchor::LEFT);
        assert_eq!(margin_of(placement), (0.0, 0.0, 23.0, 40.0));
    }
}
