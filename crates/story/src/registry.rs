//! Every story by name and category, shared by the gallery and the workbench.

use strum::{Display, EnumIter};

use crate::prelude::*;
use crate::stories;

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
    Calendar,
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
        name: "Toast",
        category: StoryCategory::Feedback,
        build: stories::notification_states::toast,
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
    StoryEntry {
        name: "Launcher Cards",
        category: StoryCategory::Patterns,
        build: stories::launcher_cards::build,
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
    StoryEntry {
        name: "Launcher · 21 Config preview",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::config_preview,
    },
    StoryEntry {
        name: "Launcher · 22 QR link",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::qr_link,
    },
    StoryEntry {
        name: "Launcher · 23 Widgets",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::widgets,
    },
    StoryEntry {
        name: "Launcher · 24 File grid",
        category: StoryCategory::Launcher,
        build: stories::launcher_states::file_grid,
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
        name: "Control center · 12 Power confirm",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::power_confirm,
    },
    StoryEntry {
        name: "Control center · 13 Audio",
        category: StoryCategory::ControlCenter,
        build: stories::control_center_states::audio_devices,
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
        name: "Calendar · 01 Current month",
        category: StoryCategory::Calendar,
        build: stories::calendar_states::current_month,
    },
    StoryEntry {
        name: "Calendar · 02 Another month",
        category: StoryCategory::Calendar,
        build: stories::calendar_states::another_month,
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
        name: "OSD · 11 Over 100%",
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
