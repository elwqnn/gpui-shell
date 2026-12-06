//! Story gallery - a per-component showcase browser with sidebar navigation
//! and Base16 scheme switching.
//!
//! This is where the component set gets looked at. The shell itself is a
//! Wayland layer-shell client scattered across a bar, a dock and half a
//! dozen transient popups, which makes "does this widget actually look
//! right under this palette" nearly impossible to answer in situ. The
//! gallery is a plain window that renders every component against the live
//! theme, so palette work and component work can both be seen.
//!
//! Run with: `cargo run -p story`

#![allow(
    clippy::print_stderr,
    clippy::print_stdout,
    clippy::redundant_clone,
    unused_qualifications,
    unreachable_pub
)]

mod assets;
mod layout;
mod schemes;
mod stories;

use assets::ComposedAssets;

/// Re-exports for story files - each story just writes `use crate::prelude::*`.
pub mod prelude {
    pub use gpui::{
        AnyView, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
        Render, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window,
        prelude::FluentBuilder, px,
    };
    pub use ui::*;

    pub use crate::layout::{example, example_group, panel_story};
}

use std::ops::DerefMut;

use gpui::{Bounds, Pixels, WindowBounds, WindowOptions, size};
use gpui_platform::application;
use prelude::*;
use schemes::schemes;
use strum::{Display, EnumIter, IntoEnumIterator};

// ---------------------------------------------------------------------------
// Story registry
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, Display)]
pub enum StoryCategory {
    Typography,
    #[strum(serialize = "Icons & Images")]
    IconsAndImages,
    Buttons,
    Inputs,
    #[strum(serialize = "Data Display")]
    DataDisplay,
    Feedback,
    Navigation,
    Layout,
    #[strum(serialize = "Shell Parts")]
    ShellParts,
    /// Composite shell surfaces from `ui::patterns` - bespoke, not
    /// primitives. Last in the sidebar, and kept in its own group, so the
    /// component set above it stays readable as a component set.
    #[strum(serialize = "Shell Patterns")]
    Patterns,
    Launcher,
    Bar,
    #[strum(serialize = "Control center")]
    ControlCenter,
    Notifications,
    Dock,
    #[strum(serialize = "Media panel")]
    MediaPanel,
    #[strum(serialize = "Tray menu")]
    TrayMenu,
    #[strum(serialize = "OSD")]
    Osd,
    #[strum(serialize = "Screen frame")]
    ScreenFrame,
}

pub struct StoryEntry {
    pub name: &'static str,
    pub category: StoryCategory,
    pub build: fn(&mut Window, &mut App) -> AnyView,
}

pub static STORIES: &[StoryEntry] = &[
    // Typography
    StoryEntry {
        name: "Label",
        category: StoryCategory::Typography,
        build: stories::label::build,
    },
    StoryEntry {
        name: "Headline",
        category: StoryCategory::Typography,
        build: stories::headline::build,
    },
    StoryEntry {
        name: "HighlightedLabel",
        category: StoryCategory::Typography,
        build: stories::highlighted_label::build,
    },
    // Icons & Images
    StoryEntry {
        name: "Icon",
        category: StoryCategory::IconsAndImages,
        build: stories::icon::build,
    },
    StoryEntry {
        name: "DecoratedIcon",
        category: StoryCategory::IconsAndImages,
        build: stories::decorated_icon::build,
    },
    StoryEntry {
        name: "Avatar",
        category: StoryCategory::IconsAndImages,
        build: stories::avatar::build,
    },
    // Buttons
    StoryEntry {
        name: "Button",
        category: StoryCategory::Buttons,
        build: stories::button::build,
    },
    StoryEntry {
        name: "IconButton",
        category: StoryCategory::Buttons,
        build: stories::icon_button::build,
    },
    StoryEntry {
        name: "ButtonLink",
        category: StoryCategory::Buttons,
        build: stories::button_link::build,
    },
    StoryEntry {
        name: "SplitButton",
        category: StoryCategory::Buttons,
        build: stories::split_button::build,
    },
    StoryEntry {
        name: "CopyButton",
        category: StoryCategory::Buttons,
        build: stories::copy_button::build,
    },
    StoryEntry {
        name: "ToggleButtonGroup",
        category: StoryCategory::Buttons,
        build: stories::toggle_button::build,
    },
    // Inputs
    StoryEntry {
        name: "Checkbox",
        category: StoryCategory::Inputs,
        build: stories::checkbox::build,
    },
    StoryEntry {
        name: "Radio",
        category: StoryCategory::Inputs,
        build: stories::radio::build,
    },
    StoryEntry {
        name: "Slider",
        category: StoryCategory::Inputs,
        build: stories::slider::build,
    },
    StoryEntry {
        name: "Stepper",
        category: StoryCategory::Inputs,
        build: stories::stepper::build,
    },
    StoryEntry {
        name: "Switch",
        category: StoryCategory::Inputs,
        build: stories::switch::build,
    },
    StoryEntry {
        name: "TextField",
        category: StoryCategory::Inputs,
        build: stories::text_field::build,
    },
    StoryEntry {
        name: "Disclosure",
        category: StoryCategory::Inputs,
        build: stories::disclosure::build,
    },
    StoryEntry {
        name: "DropdownMenu",
        category: StoryCategory::Inputs,
        build: stories::dropdown_menu::build,
    },
    // Data Display
    StoryEntry {
        name: "List",
        category: StoryCategory::DataDisplay,
        build: stories::list::build,
    },
    StoryEntry {
        name: "VirtualList",
        category: StoryCategory::DataDisplay,
        build: stories::virtual_list::build,
    },
    StoryEntry {
        name: "VariableList",
        category: StoryCategory::DataDisplay,
        build: stories::variable_list::build,
    },
    StoryEntry {
        name: "TreeView",
        category: StoryCategory::DataDisplay,
        build: stories::tree_view::build,
    },
    StoryEntry {
        name: "Progress",
        category: StoryCategory::DataDisplay,
        build: stories::progress::build,
    },
    StoryEntry {
        name: "Indicator",
        category: StoryCategory::DataDisplay,
        build: stories::indicator::build,
    },
    StoryEntry {
        name: "Chip",
        category: StoryCategory::DataDisplay,
        build: stories::chip::build,
    },
    StoryEntry {
        name: "DescriptionList",
        category: StoryCategory::DataDisplay,
        build: stories::description_list::build,
    },
    StoryEntry {
        name: "KeyBinding",
        category: StoryCategory::DataDisplay,
        build: stories::keybinding::build,
    },
    StoryEntry {
        name: "KeybindingHint",
        category: StoryCategory::DataDisplay,
        build: stories::keybinding_hint::build,
    },
    // Feedback
    StoryEntry {
        name: "Banner",
        category: StoryCategory::Feedback,
        build: stories::banner::build,
    },
    StoryEntry {
        name: "Callout",
        category: StoryCategory::Feedback,
        build: stories::callout::build,
    },
    StoryEntry {
        name: "Skeleton",
        category: StoryCategory::Feedback,
        build: stories::skeleton::build,
    },
    StoryEntry {
        name: "Spinner",
        category: StoryCategory::Feedback,
        build: stories::spinner::build,
    },
    StoryEntry {
        name: "HoverCard",
        category: StoryCategory::Feedback,
        build: stories::hover_card::build,
    },
    StoryEntry {
        name: "Tooltip",
        category: StoryCategory::Feedback,
        build: stories::tooltip::build,
    },
    // Navigation
    StoryEntry {
        name: "Breadcrumb",
        category: StoryCategory::Navigation,
        build: stories::breadcrumb::build,
    },
    StoryEntry {
        name: "Pagination",
        category: StoryCategory::Navigation,
        build: stories::pagination::build,
    },
    StoryEntry {
        name: "Tab",
        category: StoryCategory::Navigation,
        build: stories::tab::build,
    },
    StoryEntry {
        name: "Menu",
        category: StoryCategory::Navigation,
        build: stories::menu::build,
    },
    // Layout
    StoryEntry {
        name: "Accordion",
        category: StoryCategory::Layout,
        build: stories::accordion::build,
    },
    StoryEntry {
        name: "Divider",
        category: StoryCategory::Layout,
        build: stories::divider::build,
    },
    StoryEntry {
        name: "GradientFade",
        category: StoryCategory::Layout,
        build: stories::gradient_fade::build,
    },
    StoryEntry {
        name: "Modal",
        category: StoryCategory::Layout,
        build: stories::modal::build,
    },
    StoryEntry {
        name: "Popover",
        category: StoryCategory::Layout,
        build: stories::popover::build,
    },
    StoryEntry {
        name: "Sheet",
        category: StoryCategory::Layout,
        build: stories::sheet::build,
    },
    StoryEntry {
        name: "Squircle",
        category: StoryCategory::Layout,
        build: stories::squircle::build,
    },
    // Shell Parts
    StoryEntry {
        name: "shell/list-row",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::list_row,
    },
    StoryEntry {
        name: "shell/menu-row",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::menu_row,
    },
    StoryEntry {
        name: "shell/panel-header",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::panel_header,
    },
    StoryEntry {
        name: "shell/section-label",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::section_label,
    },
    StoryEntry {
        name: "shell/icon-button",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::icon_button,
    },
    StoryEntry {
        name: "shell/button",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::button,
    },
    StoryEntry {
        name: "inspector/primary-button",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::primary_button,
    },
    StoryEntry {
        name: "shell/toggle-tile",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::toggle_tile,
    },
    StoryEntry {
        name: "shell/slider",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::slider,
    },
    StoryEntry {
        name: "shell/track",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::track,
    },
    StoryEntry {
        name: "inspector/meter",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::meter,
    },
    StoryEntry {
        name: "shell/text-field",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::text_field,
    },
    StoryEntry {
        name: "shell/banner",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::banner,
    },
    StoryEntry {
        name: "shell/empty-state",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::empty_state,
    },
    StoryEntry {
        name: "shell/tooltip",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::tooltip,
    },
    StoryEntry {
        name: "shell/divider",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::divider,
    },
    StoryEntry {
        name: "shell/avatar",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::avatar,
    },
    StoryEntry {
        name: "inspector/keycap",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::keycap,
    },
    StoryEntry {
        name: "inspector/tag",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::tag,
    },
    StoryEntry {
        name: "inspector/dot",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::dot,
    },
    StoryEntry {
        name: "glyph-curved",
        category: StoryCategory::ShellParts,
        build: stories::shell_parts::glyphs,
    },
    // Shell Patterns
    StoryEntry {
        name: "Launcher",
        category: StoryCategory::Patterns,
        build: stories::launcher::build,
    },
    StoryEntry {
        name: "Bar",
        category: StoryCategory::Patterns,
        build: stories::bar::build,
    },
    StoryEntry {
        name: "Panel",
        category: StoryCategory::Patterns,
        build: stories::panel::build,
    },
    StoryEntry {
        name: "OSD",
        category: StoryCategory::Patterns,
        build: stories::osd::build,
    },
    // Launcher
    StoryEntry {
        name: "Launcher · 01 Home",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::home,
    },
    StoryEntry {
        name: "Launcher · 02 Applications",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::applications,
    },
    StoryEntry {
        name: "Launcher · 03 App detail",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::app_detail,
    },
    StoryEntry {
        name: "Launcher · 04 Action menu",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::action_menu,
    },
    StoryEntry {
        name: "Launcher · 05 Calculator",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::calculator,
    },
    StoryEntry {
        name: "Launcher · 06 Help",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::help,
    },
    StoryEntry {
        name: "Launcher · 07 Shell",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::shell,
    },
    StoryEntry {
        name: "Launcher · 08 Web",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::web,
    },
    StoryEntry {
        name: "Launcher · 09 Workspaces",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::workspaces,
    },
    StoryEntry {
        name: "Launcher · 10 Wallpaper",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::wallpaper_state,
    },
    StoryEntry {
        name: "Launcher · 11 Themes",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::themes,
    },
    StoryEntry {
        name: "Launcher · 12 Services",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::services,
    },
    StoryEntry {
        name: "Launcher · 13 Service page",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::service_page,
    },
    StoryEntry {
        name: "Launcher · 14 System Info",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::system_info,
    },
    StoryEntry {
        name: "Launcher · 15 Media",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::media,
    },
    StoryEntry {
        name: "Launcher · 16 Clipboard",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::clipboard,
    },
    StoryEntry {
        name: "Launcher · 17 Config",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::config,
    },
    StoryEntry {
        name: "Launcher · 18 Config section",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::config_section,
    },
    StoryEntry {
        name: "Launcher · 19 Config choice",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::config_choice,
    },
    StoryEntry {
        name: "Launcher · 20 No results",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::no_results,
    },
    // Bar
    StoryEntry {
        name: "Bar · Top · default",
        category: StoryCategory::Bar,
        build: stories::bar_states::top_default,
    },
    StoryEntry {
        name: "Bar · Top · busy",
        category: StoryCategory::Bar,
        build: stories::bar_states::top_busy,
    },
    StoryEntry {
        name: "Bar · Left · default",
        category: StoryCategory::Bar,
        build: stories::bar_states::left_default,
    },
    StoryEntry {
        name: "Bar · Left · busy",
        category: StoryCategory::Bar,
        build: stories::bar_states::left_busy,
    },
    StoryEntry {
        name: "Bar · Top · busy · color pairs",
        category: StoryCategory::Bar,
        build: stories::bar_states::top_busy_pairs,
    },
    // Control center
    StoryEntry {
        name: "Control center · 01 Default",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::default,
    },
    StoryEntry {
        name: "Control center · 02 Charging",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::charging,
    },
    StoryEntry {
        name: "Control center · 03 WiFi",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::wifi_list,
    },
    StoryEntry {
        name: "Control center · 04 WiFi connecting",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::wifi_connecting,
    },
    StoryEntry {
        name: "Control center · 05 WiFi password",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::wifi_password,
    },
    StoryEntry {
        name: "Control center · 06 Password error",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::password_error,
    },
    StoryEntry {
        name: "Control center · 07 Bluetooth",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::bluetooth_list,
    },
    StoryEntry {
        name: "Control center · 08 Bluetooth empty",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::bluetooth_empty,
    },
    StoryEntry {
        name: "Control center · 09 VPN",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::vpn_list,
    },
    StoryEntry {
        name: "Control center · 10 Power",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::power_open,
    },
    StoryEntry {
        name: "Control center · 11 Tooltip",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::tooltip,
    },
    StoryEntry {
        name: "Notification center · 01 List",
        category: StoryCategory::Notifications,
        build: stories::notification_states::list,
    },
    StoryEntry {
        name: "Notification center · 02 Do not disturb",
        category: StoryCategory::Notifications,
        build: stories::notification_states::do_not_disturb,
    },
    StoryEntry {
        name: "Notification center · 03 Empty",
        category: StoryCategory::Notifications,
        build: stories::notification_states::empty,
    },
    StoryEntry {
        name: "Notification popups · 04 At rest",
        category: StoryCategory::Notifications,
        build: stories::notification_states::at_rest,
    },
    StoryEntry {
        name: "Notification popups · 05 Hovered",
        category: StoryCategory::Notifications,
        build: stories::notification_states::hovered,
    },
    StoryEntry {
        name: "Notification popups · 06 Critical",
        category: StoryCategory::Notifications,
        build: stories::notification_states::critical,
    },
    StoryEntry {
        name: "Dock · 01 Floating bottom",
        category: StoryCategory::Dock,
        build: stories::dock_states::floating_bottom,
    },
    StoryEntry {
        name: "Dock · 02 Hover lift",
        category: StoryCategory::Dock,
        build: stories::dock_states::hover_lift,
    },
    StoryEntry {
        name: "Dock · 03 Hover magnify",
        category: StoryCategory::Dock,
        build: stories::dock_states::hover_magnify,
    },
    StoryEntry {
        name: "Dock · 04 Attached",
        category: StoryCategory::Dock,
        build: stories::dock_states::attached,
    },
    StoryEntry {
        name: "Dock · 05 Attached and stretched",
        category: StoryCategory::Dock,
        build: stories::dock_states::attached_stretched,
    },
    StoryEntry {
        name: "Dock · 06 Left",
        category: StoryCategory::Dock,
        build: stories::dock_states::left,
    },
    StoryEntry {
        name: "Dock · 07 With launcher cell",
        category: StoryCategory::Dock,
        build: stories::dock_states::launcher_cell,
    },
    StoryEntry {
        name: "Dock · 08 App without icon",
        category: StoryCategory::Dock,
        build: stories::dock_states::app_without_icon,
    },
    StoryEntry {
        name: "Dock · 09 Hidden strip",
        category: StoryCategory::Dock,
        build: stories::dock_states::hidden,
    },
    StoryEntry {
        name: "Dock context menu · 10 Pinned, not running",
        category: StoryCategory::Dock,
        build: stories::dock_states::menu_not_running,
    },
    StoryEntry {
        name: "Dock context menu · 11 One window",
        category: StoryCategory::Dock,
        build: stories::dock_states::menu_one_window,
    },
    StoryEntry {
        name: "Dock context menu · 12 Three windows",
        category: StoryCategory::Dock,
        build: stories::dock_states::menu_three_windows,
    },
    StoryEntry {
        name: "Media panel · 01 Two players",
        category: StoryCategory::MediaPanel,
        build: stories::media_states::two_players_story,
    },
    StoryEntry {
        name: "Media panel · 02 Player without controls",
        category: StoryCategory::MediaPanel,
        build: stories::media_states::no_controls_story,
    },
    StoryEntry {
        name: "Media panel · 03 Empty",
        category: StoryCategory::MediaPanel,
        build: stories::media_states::empty,
    },
    StoryEntry {
        name: "Tray menu · 04 Menu",
        category: StoryCategory::TrayMenu,
        build: stories::tray_states::menu_story,
    },
    StoryEntry {
        name: "Tray menu · 05 Submenu expanded",
        category: StoryCategory::TrayMenu,
        build: stories::tray_states::submenu_story,
    },
    StoryEntry {
        name: "Tray menu · 06 Empty",
        category: StoryCategory::TrayMenu,
        build: stories::tray_states::empty,
    },
    StoryEntry {
        name: "OSD · 07 Volume right",
        category: StoryCategory::Osd,
        build: stories::osd_states::volume_right,
    },
    StoryEntry {
        name: "OSD · 08 Volume bottom",
        category: StoryCategory::Osd,
        build: stories::osd_states::volume_bottom,
    },
    StoryEntry {
        name: "OSD · 09 Brightness",
        category: StoryCategory::Osd,
        build: stories::osd_states::brightness,
    },
    StoryEntry {
        name: "OSD · 10 Muted",
        category: StoryCategory::Osd,
        build: stories::osd_states::muted,
    },
    StoryEntry {
        name: "OSD · 11 Over 100 %",
        category: StoryCategory::Osd,
        build: stories::osd_states::over_100,
    },
    StoryEntry {
        name: "Screen frame · 12 With the floating bar",
        category: StoryCategory::ScreenFrame,
        build: stories::frame_states::floating_bar,
    },
    StoryEntry {
        name: "Screen frame · 13 With an attached bar",
        category: StoryCategory::ScreenFrame,
        build: stories::frame_states::attached_bar,
    },
    StoryEntry {
        name: "Screen frame · 14 With an attached dock",
        category: StoryCategory::ScreenFrame,
        build: stories::frame_states::attached_dock,
    },
];

// ---------------------------------------------------------------------------
// Gallery
// ---------------------------------------------------------------------------

struct Gallery {
    selected_index: usize,
    current_view: Option<AnyView>,
    scroll: gpui::ScrollHandle,
    /// `STORY_SCROLL=600`: start the content pane scrolled down, for a
    /// screenshot of an example further down the page.
    scroll_to: Option<Pixels>,
}

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let selected_index = initial_story();
        Self {
            selected_index,
            current_view: Some((STORIES[selected_index].build)(window, cx.deref_mut())),
            scroll: gpui::ScrollHandle::new(),
            scroll_to: std::env::var("STORY_SCROLL")
                .ok()
                .and_then(|v| v.parse().ok())
                .map(px),
        }
    }

    fn select_story(&mut self, index: usize, cx: &mut Context<Self>) {
        if index != self.selected_index && index < STORIES.len() {
            self.selected_index = index;
            self.current_view = None;
            cx.notify();
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Lazily rebuild the story view when the selection changed.
        if self.current_view.is_none() {
            self.current_view = Some((STORIES[self.selected_index].build)(window, cx.deref_mut()));
        }
        let view = self.current_view.clone().unwrap();
        let colors = cx.theme().colors();
        if std::env::var_os("STORY_BARE").is_some() {
            return gpui::div()
                .size_full()
                .ui_font()
                .bg(colors.background)
                .child(view)
                .into_any_element();
        }
        let translucent = cx.theme().opacity() < 1.0;
        let weak = cx.entity().downgrade();
        if let Some(offset) = self.scroll_to {
            // Every frame, since the first layout clamps it to an empty page.
            self.scroll.set_offset(gpui::point(px(0.), -offset));
        }

        h_flex()
            .size_full()
            .ui_font()
            .bg(colors.background)
            // ---- Sidebar ----
            .child(
                v_flex()
                    .w(px(240.0))
                    .h_full()
                    .flex_shrink_0()
                    .border_r_1()
                    .border_color(colors.border)
                    .bg(colors.surface_background)
                    .child(
                        v_flex()
                            .p(Spacing::Medium.pixels())
                            .gap(Spacing::Medium.pixels())
                            .child(Headline::new("gpui-shell components").size(HeadlineSize::Small))
                            .child(self.render_theme_switcher(cx))
                            .child(self.render_shape_controls(cx))
                            .child(Divider::horizontal()),
                    )
                    .child(
                        v_flex()
                            .id("sidebar-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .p(Spacing::Medium.pixels())
                            .pt_0()
                            .gap(Spacing::Medium.pixels())
                            .children(self.render_sidebar_groups(&weak)),
                    ),
            )
            // ---- Content pane ----
            .child(
                gpui::div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .children(translucent.then(|| backdrop(cx)))
                    .child(
                        v_flex()
                            .id("content-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .p(Spacing::XXLarge.pixels())
                            .gap(Spacing::Large.pixels())
                            .child(
                                Headline::new(STORIES[self.selected_index].name)
                                    .size(HeadlineSize::Medium),
                            )
                            .child(Divider::horizontal())
                            .child(view),
                    ),
            )
            .into_any_element()
    }
}

/// Something loud behind the content, so a translucent surface has
/// something to be translucent over.
fn backdrop(cx: &App) -> impl IntoElement {
    let colors = cx.theme().colors();
    let status = &colors.status;
    let blob = |color: gpui::Hsla, size: f32, top: f32, left: f32| {
        gpui::div()
            .absolute()
            .top(px(top))
            .left(px(left))
            .size(px(size))
            .rounded(px(size / 2.))
            .bg(color)
    };
    gpui::div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(gpui::linear_gradient(
            135.,
            gpui::linear_color_stop(colors.accent, 0.),
            gpui::linear_color_stop(status.error, 1.),
        ))
        .child(blob(status.success, 260., 40., 120.))
        .child(blob(status.warning, 180., 220., 420.))
        .child(blob(colors.text, 140., 90., 640.))
        .child(blob(status.info, 320., 320., 180.))
        .children((0..14).map(|i| {
            gpui::div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(i as f32 * 90.))
                .w(px(12.))
                .bg(colors.background)
        }))
        // A light wash keeps the story captions legible over the noise.
        .child(
            gpui::div()
                .absolute()
                .inset_0()
                .bg(colors.background.fade(Opacity::Subtle)),
        )
}

impl Gallery {
    fn render_sidebar_groups(&self, weak: &gpui::WeakEntity<Self>) -> Vec<impl IntoElement> {
        let mut groups = Vec::new();

        for category in StoryCategory::iter() {
            let entries: Vec<(usize, &StoryEntry)> = STORIES
                .iter()
                .enumerate()
                .filter(|(_, s)| s.category == category)
                .collect();

            if entries.is_empty() {
                continue;
            }

            let mut group = v_flex().gap(Spacing::XSmall.pixels()).child(
                Label::new(category.to_string())
                    .size(TextSize::XSmall)
                    .color(Color::Muted),
            );

            for (index, entry) in entries {
                let is_selected = index == self.selected_index;
                let weak = weak.clone();
                group = group.child(
                    ListItem::new(SharedString::from(format!("story-{}", entry.name)))
                        .child(Label::new(entry.name))
                        .toggle_state(is_selected)
                        .inset(true)
                        .spacing(ListItemSpacing::Dense)
                        .on_click(move |_event, _window, cx| {
                            weak.update(cx, |this, cx| {
                                this.select_story(index, cx);
                            })
                            .ok();
                        }),
                );
            }

            groups.push(group);
        }
        groups
    }

    /// Scheme picker. Swaps the Base16 palette in place, which is exactly
    /// what the shell does when the user picks a scheme - so what the
    /// gallery shows is what the bar will show.
    fn render_theme_switcher(&self, cx: &Context<Self>) -> impl IntoElement {
        let current = cx.theme().name.clone();
        let weak = cx.entity().downgrade();

        h_flex()
            .gap(Spacing::XSmall.pixels())
            .flex_wrap()
            .children(schemes().iter().map(move |scheme| {
                let is_current = scheme.name == current;
                let weak = weak.clone();
                let name = scheme.name.clone();
                let palette = scheme.palette;
                Button::new(
                    SharedString::from(format!("theme-{}", scheme.name)),
                    scheme.name.clone(),
                )
                .size(ButtonSize::Compact)
                .style(if is_current {
                    ButtonStyle::Filled
                } else {
                    ButtonStyle::Subtle
                })
                .toggle_state(is_current)
                .on_click(move |_event, _window, cx| {
                    let mut theme = cx.theme().clone();
                    theme.set_palette(name.clone(), palette);
                    Theme::set(theme, cx);
                    weak.update(cx, |_, cx| cx.notify()).ok();
                })
            }))
    }

    /// Radius scale and surface opacity, the two theme knobs that are not
    /// colours. Every pattern and component should survive each stop.
    fn render_shape_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        const SCALES: [f32; 5] = [0.0, 0.5, 1.0, 1.5, 2.0];
        const OPACITIES: [f32; 4] = [1.0, 0.85, 0.7, 0.5];
        let theme = cx.theme();
        let (scale, opacity) = (theme.radius_scale(), theme.opacity());
        let weak = cx.entity().downgrade();

        let row = |label: &'static str, buttons: Vec<Button>| {
            h_flex()
                .gap(Spacing::XSmall.pixels())
                .items_center()
                .child(
                    Label::new(label)
                        .size(TextSize::XSmall)
                        .color(Color::Muted)
                        .into_element(),
                )
                .children(buttons)
        };
        let button =
            |id: String, label: String, current: bool, apply: fn(&mut Theme, f32), value: f32| {
                let weak = weak.clone();
                Button::new(SharedString::from(id), label)
                    .size(ButtonSize::Compact)
                    .style(if current {
                        ButtonStyle::Filled
                    } else {
                        ButtonStyle::Subtle
                    })
                    .toggle_state(current)
                    .on_click(move |_event, _window, cx| {
                        let mut theme = cx.theme().clone();
                        apply(&mut theme, value);
                        Theme::set(theme, cx);
                        weak.update(cx, |_, cx| cx.notify()).ok();
                    })
            };

        v_flex()
            .gap(Spacing::XSmall.pixels())
            .child(row(
                "Radius",
                SCALES
                    .iter()
                    .map(|value| {
                        button(
                            format!("radius-{value}"),
                            format!("{value}"),
                            (scale - value).abs() < f32::EPSILON,
                            Theme::set_radius_scale,
                            *value,
                        )
                    })
                    .collect(),
            ))
            .child(row(
                "Opacity",
                OPACITIES
                    .iter()
                    .map(|value| {
                        button(
                            format!("opacity-{value}"),
                            format!("{}%", (value * 100.) as u32),
                            (opacity - value).abs() < f32::EPSILON,
                            Theme::set_opacity,
                            *value,
                        )
                    })
                    .collect(),
            ))
    }
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

/// Startup state from the environment, so a screenshot run needs no clicks:
/// `STORY=Bar STORY_RADIUS_SCALE=0 STORY_OPACITY=0.7 STORY_SCHEME="Gruvbox Dark"`.
fn apply_env(cx: &mut App) {
    let mut theme = cx.theme().clone();
    if let Some(scheme) = std::env::var("STORY_SCHEME").ok().and_then(|name| {
        schemes()
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&name))
    }) {
        theme.set_palette(scheme.name.clone(), scheme.palette);
    }
    if let Some(scale) = std::env::var("STORY_RADIUS_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        theme.set_radius_scale(scale);
    }
    if let Some(opacity) = std::env::var("STORY_OPACITY")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        theme.set_opacity(opacity);
    }
    Theme::set(theme, cx);
}

/// `STORY_SIZE=1100x1150` for a taller window when a story does not fit.
fn window_size() -> gpui::Size<Pixels> {
    std::env::var("STORY_SIZE")
        .ok()
        .and_then(|value| {
            let (w, h) = value.split_once('x')?;
            Some(size(px(w.parse().ok()?), px(h.parse().ok()?)))
        })
        .unwrap_or_else(|| size(px(1100.0), px(760.0)))
}

/// The story `STORY` names, or the first one.
fn initial_story() -> usize {
    std::env::var("STORY")
        .ok()
        .and_then(|name| {
            STORIES
                .iter()
                .position(|story| story.name.eq_ignore_ascii_case(&name))
        })
        .unwrap_or(0)
}

fn main() {
    application()
        .with_assets(ComposedAssets)
        .run(|cx: &mut App| {
            ::assets::Assets
                .load_fonts(cx)
                .expect("the embedded fonts load");
            Theme::init(cx);
            ui::init(cx);
            apply_env(cx);

            let bounds = Bounds::centered(None, window_size(), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    app_id: Some("story".into()),
                    ..Default::default()
                },
                |window, cx| {
                    window.set_rem_size(cx.theme().font_size());
                    cx.new(|cx| Gallery::new(window, cx))
                },
            )
            .unwrap();

            cx.activate(true);
        });
}
