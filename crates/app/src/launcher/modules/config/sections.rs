//! `Editable` for every config section the editor covers. Kept together so
//! the key list is easy to check against the structs and the docs.

use gpui::App;
use strum::IntoEnumIterator;
use ui::IconName;

use super::bar_preview::bar_preview;
use super::dock_preview::dock_preview;
use super::frame_preview::frame_preview;
use super::launcher_preview::launcher_preview;
use super::layout_page::LayoutPage;
use super::notification_preview::notification_preview;
use super::osd_preview::osd_preview;
use super::profile::apply_profile;
use super::schema::{ConfigPath, Editable, Field, Group, TextHint, flatten, lens, token};
use crate::bar::config::{BarConfig, BarFloatingConfig, BarStyle};
use crate::bar::modules::{
    self as bar_widgets, ActiveWindowConfig, BatteryConfig, ClockConfig, KeyboardLayoutConfig,
    MprisConfig as BarMprisConfig, SysInfoConfig as BarSysInfoConfig,
};
use crate::bar::profile;
use crate::config::{Config, FrameConfig};
use crate::control_center::ControlCenterConfig;
use crate::dock::config::{
    DockAlign, DockConfig, DockHoverEffect, DockMonitors, DockStyle, DockVisibility,
};
use crate::launcher::action::{Action, Outcome};
use crate::launcher::config::ModuleKeys;
use crate::launcher::config::{
    CardsConfig, LauncherConfig, ModulesConfig as LauncherModulesConfig,
};
use crate::launcher::content::{Hero, Item};
use crate::launcher::modules::{
    self,
    files::{FilesConfig, FilesModule},
    shell::{ShellConfig, ShellModule},
    theme::ThemeModule,
    wallpaper::{WallpaperConfig, WallpaperModule},
    web::{WebConfig, WebSearchModule},
};
use crate::launcher::page::Module;
use crate::notification::{NotificationConfig, NotificationPopupPosition};
use crate::osd::{OsdConfig, OsdPosition};
use crate::windows::PanelsConfig;
use ui::patterns::BarEdge;
use ui::patterns::bar::BarSpec;

impl Editable for Config {
    fn title() -> &'static str {
        "Config"
    }

    /// `theme.toml` has its own module; link to it from here.
    fn shortcuts(_cx: &App) -> Vec<Item> {
        vec![
            Item::new("themes", "Themes")
                .subtitle("Browse and apply themes, saved to theme.toml")
                .icon(IconName::Palette)
                .keywords("theme colors palette high contrast")
                .action(
                    Action::new("Open themes", |_, _| Outcome::open::<ThemeModule>(""))
                        .icon(IconName::ChevronRight),
                ),
        ]
    }

    fn fields() -> Vec<Field<Self>> {
        flatten(Self::groups())
    }

    fn groups() -> Vec<Group<Self>> {
        vec![
            Group::new(
                "",
                vec![
                    profile_field(|c: &Self| &c.bar),
                    Field::nested("bar", "Bar", |c: &Self| &c.bar, |c: &mut Self| &mut c.bar)
                        .icon(IconName::Layout)
                        .describe("Size, position, style and widgets"),
                    Field::nested(
                        "launcher",
                        "Launcher",
                        |c: &Self| &c.launcher,
                        |c: &mut Self| &mut c.launcher,
                    )
                    .icon(IconName::MagnifyingGlass)
                    .describe("Window geometry and module prefixes"),
                    Field::nested(
                        "dock",
                        "Dock",
                        |c: &Self| &c.dock,
                        |c: &mut Self| &mut c.dock,
                    )
                    .icon(IconName::Layers)
                    .describe("Position, shape, visibility and hover effect"),
                    Field::nested(
                        "frame",
                        "Frame",
                        |c: &Self| &c.frame,
                        |c: &mut Self| &mut c.frame,
                    )
                    .icon(IconName::Square)
                    .describe("A band around the screen the bar and dock can be sides of"),
                    Field::nested(
                        "notification",
                        "Notifications",
                        |c: &Self| &c.notification,
                        |c: &mut Self| &mut c.notification,
                    )
                    .icon(IconName::Bell)
                    .describe("Popup placement and sizes"),
                    Field::nested(
                        "control_center",
                        "Control center",
                        |c: &Self| &c.control_center,
                        |c: &mut Self| &mut c.control_center,
                    )
                    .icon(IconName::Settings)
                    .describe("Night light and power action commands"),
                    Field::nested(
                        "osd",
                        "On-screen display",
                        |c: &Self| &c.osd,
                        |c: &mut Self| &mut c.osd,
                    )
                    .icon(IconName::Sliders),
                    Field::nested(
                        "panels",
                        "Panels",
                        |c: &Self| &c.panels,
                        |c: &mut Self| &mut c.panels,
                    )
                    .icon(IconName::Layout),
                ],
            ),
            Group::new(
                "Files",
                vec![
                    Field::bundle(
                        "watch",
                        "Hot reload",
                        vec![
                            Field::toggle("watch_config", "config.toml", lens!(watch_config)),
                            Field::toggle("watch_theme", "theme.toml", lens!(watch_theme)),
                        ],
                    )
                    .icon(IconName::Refresh)
                    .describe(
                        "Reload a file when it changes on disk. Takes effect after a restart",
                    ),
                ],
            ),
        ]
    }
}

/// The profile row, for any section `S` that can reach the bar config: one
/// button per profile, "Custom" when none matches, a miniature of each in
/// the detail pane.
pub(crate) fn profile_field<S: Editable>(get: fn(&S) -> &BarConfig) -> Field<S> {
    let labels: Vec<&'static str> = ui::profiles().iter().map(|p| p.name).collect();
    Field::presets(
        "profile",
        "Profile",
        &labels,
        move |s: &S| profile::current_index(get(s), &ui::tokens()),
        |_: &ConfigPath<S>, ix, cx| {
            if let Some(profile) = ui::profiles().get(ix) {
                apply_profile(profile, cx);
            }
        },
    )
    .icon(IconName::Sparkles)
    .describe(
        "A full set of sizes, corners and motion, plus the bar's style and \
         chrome. Widgets and their order are kept",
    )
    .notes(|ix| ui::profiles().get(ix).map_or("", |p| p.description))
    .hero(move |path: &ConfigPath<S>, option, cx: &App| {
        let profile = option.and_then(|ix| ui::profiles().get(ix));
        Hero::Bar(get(path.read(cx)).spec(), profile)
    })
}

impl Editable for BarConfig {
    fn title() -> &'static str {
        "Bar"
    }

    fn fields() -> Vec<Field<Self>> {
        flatten(Self::groups())
    }

    fn groups() -> Vec<Group<Self>> {
        vec![
            Group::new("Profile", vec![profile_field(|c: &Self| c)]),
            Group::new(
                "Widgets",
                vec![
                    Field::custom("start", "Layout", LayoutPage::open)
                        .describe("Which widgets sit in each slot, and their order"),
                    Field::nested(
                        "modules",
                        "Widget settings",
                        |c: &Self| &c.modules,
                        |c: &mut Self| &mut c.modules,
                    )
                    .describe("Options of each bar widget"),
                ],
            ),
            Group::new(
                "Placement",
                vec![
                    Field::bundle(
                        "placement",
                        "Position and style",
                        vec![
                            Field::choice("position", "Position", lens!(position), BarEdge::iter()),
                            Field::choice(
                                "style",
                                "Style",
                                lens!(style),
                                BarStyle::iter().filter(|s| *s != BarStyle::Frame),
                            )
                            .describe(
                                "Attached to the edge, floating, or bubbles. An attached bar \
                                 becomes a side of the frame when that is on",
                            ),
                        ],
                    )
                    .icon(IconName::Layout)
                    .describe("Click an edge of the preview to move the bar there")
                    .preview(bar_preview),
                    Field::token("Size", token!(whole size.bar_thickness))
                        .describe("Thickness along the bar's main axis"),
                    Field::token(
                        "End padding",
                        token!(size.bar_padding or |t: &ui::Tokens| t.size.bar_island_margin),
                    )
                    .describe(
                        "Space before the first and after the last widget. Unset, it \
                         matches the segment inset",
                    ),
                ],
            ),
            Group::new(
                "Appearance",
                vec![
                    opacity_field("Bar opacity", token!(surface.bar as Bar)),
                    Field::toggle("show_border", "Border", lens!(show_border))
                        .describe("Hairline on the inner edge, or around a floating bar"),
                    Field::toggle(
                        "widget_background",
                        "Widget background",
                        lens!(widget_background),
                    ),
                    Field::toggle("widget_border", "Widget border", lens!(widget_border)),
                    Field::toggle("widget_stretch", "Widget stretch", lens!(widget_stretch))
                        .describe(
                            "Chips and workspace cells fill the bar's thickness and sit flush, \
                             for a blocky bar",
                        ),
                ],
            ),
            Group::new(
                "Styles",
                vec![
                    Field::bundle(
                        "segments",
                        "Segments",
                        vec![
                            Field::token("Gap", token!(size.bar_island_gap))
                                .describe("Between two bubbles islands"),
                            Field::token("Inset", token!(size.bar_island_margin))
                                .describe("Between a bubbles island and the screen"),
                            Field::token(
                                "Padding",
                                token!(size.bar_segment_padding or |_: &ui::Tokens| 0.),
                            )
                            .describe("Inside a segment's two ends; unset, each widget's own"),
                        ],
                    )
                    .icon(IconName::Layers)
                    .describe("Gap, inset and padding of the boxes widgets sit in"),
                    Field::nested(
                        "floating",
                        "Floating",
                        |c: &Self| &c.floating,
                        |c: &mut Self| &mut c.floating,
                    )
                    .describe("Gap when the style is floating"),
                ],
            ),
        ]
    }
}

impl Editable for FrameConfig {
    fn title() -> &'static str {
        "Frame"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::bundle(
                "shape",
                "Shape",
                vec![
                    Field::toggle("enabled", "Enabled", lens!(enabled)).describe(
                        "A band around the work area. An attached bar and a taskbar dock \
                         become its sides; a floating bar or dock sits inside it",
                    ),
                    Field::token("Thickness", token!(size.bar_frame_thickness))
                        .describe("Width of the band on the edges nothing sits on"),
                    Field::token("Corner radius", token!(radius.bar_frame))
                        .describe("The band's inner corners, before the theme's radius scale"),
                ],
            )
            .icon(IconName::Square)
            .preview(frame_preview),
            opacity_field("Opacity", token!(surface.frame as Frame))
                .describe("Unset, the band matches the bar's background"),
        ]
    }
}

impl Editable for BarFloatingConfig {
    fn title() -> &'static str {
        "Floating bar"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::number(
                "gap",
                "Gap",
                lens!(gap or f64::from(BarSpec::default_floating_gap())),
            )
            // The clamp the bar itself applies.
            .range(
                0.0,
                f64::from(BarSpec::MAX_FLOATING_GAP * ui::tokens().grid.unit),
            )
            .unit("px")
            .describe("Distance from the screen edges; unset, the theme's medium spacing"),
            Field::token("Corner radius", token!(radius.bar_floating))
                .describe("Before the theme's radius scale"),
        ]
    }
}

/// A surface's `[tokens.surface]` opacity; unset, it follows the theme's.
fn opacity_field<S: Editable>(label: &'static str, token: super::schema::ThemeToken) -> Field<S> {
    Field::token(label, token).describe(
        "Unset, the surface follows the theme's opacity. Reset to default to follow it again",
    )
}

impl Editable for crate::bar::config::ModulesConfig {
    fn title() -> &'static str {
        "Bar widgets"
    }

    fn fields() -> Vec<Field<Self>> {
        bar_widgets::REGISTRY
            .iter()
            .filter_map(|widget| {
                let meta = &widget.meta;
                let field = (widget.settings?)(meta.label);
                Some(field.icon(meta.icon).describe(meta.description))
            })
            .collect()
    }
}

impl Editable for ClockConfig {
    fn title() -> &'static str {
        "Clock"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::text(
                "format_horizontal",
                "Horizontal format",
                lens!(format_horizontal),
            )
            .hint(TextHint::Strftime)
            .describe("strftime pattern when the bar is top or bottom"),
            Field::text("format_vertical", "Vertical format", lens!(format_vertical))
                .hint(TextHint::Strftime)
                .describe("strftime pattern when the bar is left or right"),
            Field::toggle(
                "week_starts_on_sunday",
                "Week starts on Sunday",
                lens!(week_starts_on_sunday),
            )
            .describe("In the calendar that a click on the clock opens"),
        ]
    }
}

impl Editable for BatteryConfig {
    fn title() -> &'static str {
        "Battery"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::toggle("show_icon", "Icon", lens!(show_icon)),
            Field::toggle("show_percentage", "Percentage", lens!(show_percentage)),
        ]
    }
}

impl Editable for BarSysInfoConfig {
    fn title() -> &'static str {
        "System info"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::toggle("show_cpu", "CPU", lens!(show_cpu)),
            Field::toggle("show_memory", "Memory", lens!(show_memory)),
            Field::toggle("show_temp", "Temperature", lens!(show_temp)),
        ]
    }
}

impl Editable for BarMprisConfig {
    fn title() -> &'static str {
        "Media"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::toggle("show_cover", "Album cover", lens!(show_cover)),
            Field::number("max_width", "Maximum width", lens!(max_width as f64))
                .range(80.0, 600.0)
                .unit("px"),
        ]
    }
}

impl Editable for ActiveWindowConfig {
    fn title() -> &'static str {
        "Active window"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::integer("max_length", "Title length", lens!(max_length as f64))
                .range(0.0, 256.0)
                .unit("chars")
                .describe("Longer titles are cut with an ellipsis; 0 cuts at the island width"),
            Field::toggle("show_app_icon", "App icon", lens!(show_app_icon)),
        ]
    }
}

impl Editable for KeyboardLayoutConfig {
    fn title() -> &'static str {
        "Keyboard layout"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![Field::toggle("show_flag", "Flag", lens!(show_flag))]
    }
}

impl Editable for CardsConfig {
    fn title() -> &'static str {
        "Cards"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::custom("show", "Row", LayoutPage::open)
                .describe("Which cards the home shows, and their order"),
            Field::text("weather_city", "Weather city", lens!(weather_city))
                .describe("City of the Weather card"),
            Field::text("commits_folder", "Commits folder", lens!(commits_folder))
                .hint(TextHint::Path)
                .describe("Folder of the git repositories of the Commits card"),
        ]
    }
}

impl Editable for LauncherConfig {
    fn title() -> &'static str {
        "Launcher"
    }

    fn fields() -> Vec<Field<Self>> {
        flatten(Self::groups())
    }

    fn groups() -> Vec<Group<Self>> {
        vec![
            Group::new(
                "",
                vec![
                    Field::nested(
                        "modules",
                        "Modules",
                        |l: &Self| &l.modules,
                        |l: &mut Self| &mut l.modules,
                    )
                    .describe("Prefix and options of each launcher module"),
                    Field::nested(
                        "cards",
                        "Cards",
                        |l: &Self| &l.cards,
                        |l: &mut Self| &mut l.cards,
                    )
                    .describe("What the cards of the home show"),
                ],
            ),
            Group::new(
                "Window",
                vec![
                    Field::bundle(
                        "window",
                        "Window",
                        vec![
                            Field::token("Width", token!(size.launcher_width)),
                            Field::token("Height", token!(size.launcher_height)),
                            Field::number("margin_top", "Margin top", lens!(margin_top as f64))
                                .range(0.0, 1000.0)
                                .unit("px"),
                            Field::number(
                                "margin_right",
                                "Margin right",
                                lens!(margin_right as f64),
                            )
                            .range(0.0, 1000.0)
                            .unit("px"),
                            Field::number(
                                "margin_bottom",
                                "Margin bottom",
                                lens!(margin_bottom as f64),
                            )
                            .range(0.0, 1000.0)
                            .unit("px"),
                            Field::number("margin_left", "Margin left", lens!(margin_left as f64))
                                .range(0.0, 1000.0)
                                .unit("px"),
                        ],
                    )
                    .icon(IconName::Layout)
                    .describe("Size of the launcher and its distance from the screen edges")
                    .preview(launcher_preview),
                    opacity_field("Opacity", token!(surface.launcher as Launcher)),
                ],
            ),
        ]
    }
}

impl Editable for LauncherModulesConfig {
    fn title() -> &'static str {
        "Launcher modules"
    }

    fn fields() -> Vec<Field<Self>> {
        modules::REGISTRY
            .iter()
            .map(|d| (d.settings)(d).icon(d.icon).describe(d.description))
            .collect()
    }
}

/// The prefix field every launcher module has.
fn prefix_field<S: Editable>(lens: super::schema::Lens<S, String>) -> Field<S> {
    Field::text("prefix", "Prefix", lens)
        .hint(TextHint::Prefix)
        .describe("What to type first to reach this module. Applies when the launcher reopens")
}

/// A module whose only setting is the prefix.
impl<M: Module> Editable for ModuleKeys<M> {
    fn title() -> &'static str {
        M::DESCRIPTOR.name
    }

    fn fields() -> Vec<Field<Self>> {
        vec![prefix_field(lens!(prefix))]
    }
}

impl Editable for WebConfig {
    fn title() -> &'static str {
        WebSearchModule::DESCRIPTOR.name
    }

    fn fields() -> Vec<Field<Self>> {
        vec![prefix_field(lens!(prefix))]
    }
}

impl Editable for ShellConfig {
    fn title() -> &'static str {
        ShellModule::DESCRIPTOR.name
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            prefix_field(lens!(prefix)),
            Field::text("terminal", "Terminal", lens!(terminal))
                .hint(TextHint::Command)
                .describe("Terminal to run commands in; empty picks one that is installed"),
        ]
    }
}

impl Editable for FilesConfig {
    fn title() -> &'static str {
        FilesModule::DESCRIPTOR.name
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            prefix_field(lens!(prefix)),
            Field::toggle("show_hidden", "Hidden files", lens!(show_hidden))
                .describe("Show hidden files when the shell starts; ctrl+h changes it"),
            Field::toggle("grid", "Grid", lens!(grid))
                .describe("Show files as a grid when the shell starts; ctrl+g changes it"),
        ]
    }
}

impl Editable for WallpaperConfig {
    fn title() -> &'static str {
        WallpaperModule::DESCRIPTOR.name
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            prefix_field(lens!(prefix)),
            Field::text("directory", "Directory", lens!(directory))
                .hint(TextHint::Path)
                .describe("Where wallpapers are listed from; ~ is expanded"),
            Field::toggle("matugen", "Matugen themes", lens!(matugen))
                .describe("Offer dark and light themes generated from the applied wallpaper"),
            Field::text("matugen_scheme", "Matugen scheme", lens!(matugen_scheme))
                .describe("matugen --type, e.g. scheme-tonal-spot or scheme-content"),
        ]
    }
}

impl Editable for OsdConfig {
    fn title() -> &'static str {
        "On-screen display"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::choice("position", "Position", lens!(position), OsdPosition::iter())
                .describe(
                    "Where volume and brightness indicators appear; click an edge of the preview",
                )
                .preview(osd_preview),
            opacity_field("Opacity", token!(surface.osd as Osd)),
        ]
    }
}

impl Editable for NotificationConfig {
    fn title() -> &'static str {
        "Notifications"
    }

    fn fields() -> Vec<Field<Self>> {
        flatten(Self::groups())
    }

    fn groups() -> Vec<Group<Self>> {
        vec![
            Group::new(
                "Popups",
                vec![
                    Field::bundle(
                        "popups",
                        "Popups",
                        vec![
                            Field::choice(
                                "popup_position",
                                "Corner",
                                lens!(popup_position),
                                NotificationPopupPosition::iter(),
                            ),
                            Field::token("Width", token!(size.toast_width)),
                            Field::token("Stack height", token!(size.notification_popup_height))
                                .describe("Most the stack of popups may take at rest"),
                            Field::integer(
                                "popup_stack_limit",
                                "Stack limit",
                                lens!(popup_stack_limit as f64),
                            )
                            .range(1.0, 64.0)
                            .describe("Popups kept on screen before the oldest is dropped"),
                            Field::number(
                                "popup_margin_top",
                                "Margin top",
                                lens!(popup_margin_top as f64),
                            )
                            .range(0.0, 400.0)
                            .unit("px"),
                            Field::number(
                                "popup_margin_right",
                                "Margin right",
                                lens!(popup_margin_right as f64),
                            )
                            .range(0.0, 400.0)
                            .unit("px"),
                            Field::number(
                                "popup_margin_bottom",
                                "Margin bottom",
                                lens!(popup_margin_bottom as f64),
                            )
                            .range(0.0, 400.0)
                            .unit("px"),
                            Field::number(
                                "popup_margin_left",
                                "Margin left",
                                lens!(popup_margin_left as f64),
                            )
                            .range(0.0, 400.0)
                            .unit("px"),
                        ],
                    )
                    .icon(IconName::Layout)
                    .describe("Click a corner of the preview to move the popups there")
                    .preview(notification_preview),
                ],
            ),
            Group::new(
                "Cards",
                vec![opacity_field(
                    "Popup opacity",
                    token!(surface.notification as Notification),
                )],
            ),
            Group::new(
                "Notification center",
                vec![
                    Field::token("Width", token!(size.notification_center_width)),
                    Field::token("Height", token!(size.notification_center_height)),
                ],
            ),
        ]
    }
}

impl Editable for ControlCenterConfig {
    fn title() -> &'static str {
        "Control center"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::integer(
                "night_light_temperature",
                "Night light temperature",
                lens!(night_light_temperature as f64),
            )
            .range(1000.0, 6500.0)
            .unit("K")
            .describe("Lower is warmer; used the next time the night light turns on"),
            Field::text(
                "power_actions.lock",
                "Lock command",
                lens!(power_actions.lock),
            )
            .hint(TextHint::Command),
            Field::text(
                "power_actions.sleep",
                "Sleep command",
                lens!(power_actions.sleep),
            )
            .hint(TextHint::Command),
            Field::text(
                "power_actions.logout",
                "Log out command",
                lens!(power_actions.logout),
            )
            .hint(TextHint::Command),
            Field::text(
                "power_actions.reboot",
                "Reboot command",
                lens!(power_actions.reboot),
            )
            .hint(TextHint::Command),
            Field::text(
                "power_actions.poweroff",
                "Power off command",
                lens!(power_actions.poweroff),
            )
            .hint(TextHint::Command),
        ]
    }
}

impl Editable for DockConfig {
    fn title() -> &'static str {
        "Dock"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::bundle(
                "placement",
                "Position and behaviour",
                vec![
                    Field::toggle("enabled", "Enabled", lens!(enabled)).describe("Show the dock"),
                    Field::choice("position", "Position", lens!(position), BarEdge::iter()),
                    Field::choice("style", "Style", lens!(style), DockStyle::iter())
                        .describe("Floating off the edge like a card, or attached flush to it"),
                    Field::toggle("stretch", "Stretch", lens!(stretch))
                        .describe("Span the whole edge"),
                    Field::choice("align", "Align", lens!(align), DockAlign::iter())
                        .describe("Where the icons sit along the edge"),
                    Field::toggle("launcher", "Launcher", lens!(launcher))
                        .describe("A button at the start of the dock that opens the launcher"),
                    Field::toggle("reserve_space", "Reserve", lens!(reserve_space)).describe(
                        "Reserve the dock's space so windows stay off it, as they do the bar. \
                         A reserved dock never hides",
                    ),
                    Field::choice(
                        "visibility",
                        "Visibility",
                        lens!(visibility),
                        DockVisibility::iter(),
                    )
                    .describe("Ignored while the dock reserves its space"),
                    Field::choice(
                        "hover_effect",
                        "Hover effect",
                        lens!(hover_effect),
                        DockHoverEffect::iter(),
                    ),
                ],
            )
            .icon(IconName::Layout)
            .describe("Click an edge of the preview to move the dock there")
            .preview(dock_preview),
            Field::choice(
                "monitors",
                "Monitors",
                lens!(monitors),
                DockMonitors::iter(),
            ),
            Field::token("Icon size", token!(size.dock_icon)),
            opacity_field("Opacity", token!(surface.dock as Dock)),
        ]
    }
}

impl Editable for PanelsConfig {
    fn title() -> &'static str {
        "Panels"
    }

    fn fields() -> Vec<Field<Self>> {
        vec![
            Field::toggle(
                "close_on_click_outside",
                "Close on click outside",
                lens!(close_on_click_outside),
            )
            .describe("That click is not passed on to what is underneath"),
            opacity_field("Opacity", token!(surface.panel as Panel)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key an `Editable` names must exist in the struct's TOML, or the
    /// store would write a key serde ignores.
    fn keys_resolve<S: Editable>() {
        use super::super::schema::Editor;

        fn has_key(section: &impl serde::Serialize, key: &str) -> bool {
            let table: toml::Table = toml::from_str(&toml::to_string(section).unwrap()).unwrap();
            let mut node = Some(&toml::Value::Table(table));
            for segment in key.split('.') {
                node = node.and_then(|v| v.get(segment));
            }
            node.is_some()
        }

        let fields: Vec<_> = S::fields()
            .iter()
            .flat_map(|field| match &field.editor {
                Editor::Bundle(fields) => fields.to_vec(),
                _ => vec![field.clone()],
            })
            .collect();
        for field in fields {
            // A custom page or a preset writes its own keys, a token row
            // writes theme.toml; `key` only names the row.
            if field.token.is_some()
                || matches!(
                    field.editor,
                    Editor::Custom { .. }
                        | Editor::Choice {
                            commit: Some(_),
                            ..
                        }
                )
            {
                continue;
            }
            let mut sample = S::default();
            // An unset `Option` has no key in the default's TOML; give it a
            // value and the key has to appear.
            if !has_key(&sample, field.key)
                && let Editor::Number { lens, .. } = &field.editor
            {
                let shown = (lens.get)(&sample);
                (lens.set)(&mut sample, shown);
            }
            assert!(
                has_key(&sample, field.key),
                "{}: key {:?} missing",
                S::title(),
                field.key
            );
        }
    }

    /// Building every section also panics on a token key with no range.
    #[test]
    fn every_field_key_exists_in_its_struct() {
        keys_resolve::<Config>();
        keys_resolve::<BarConfig>();
        keys_resolve::<BarFloatingConfig>();
        keys_resolve::<FrameConfig>();
        keys_resolve::<crate::bar::config::ModulesConfig>();
        keys_resolve::<ClockConfig>();
        keys_resolve::<BatteryConfig>();
        keys_resolve::<BarSysInfoConfig>();
        keys_resolve::<BarMprisConfig>();
        keys_resolve::<ActiveWindowConfig>();
        keys_resolve::<KeyboardLayoutConfig>();
        keys_resolve::<LauncherConfig>();
        keys_resolve::<LauncherModulesConfig>();
        keys_resolve::<CardsConfig>();
        keys_resolve::<ShellConfig>();
        keys_resolve::<FilesConfig>();
        keys_resolve::<WallpaperConfig>();
        keys_resolve::<ModuleKeys<crate::launcher::modules::apps::AppsModule>>();
        keys_resolve::<WebConfig>();
        keys_resolve::<OsdConfig>();
        keys_resolve::<NotificationConfig>();
        keys_resolve::<ControlCenterConfig>();
        keys_resolve::<DockConfig>();
        keys_resolve::<PanelsConfig>();
    }

    /// Choice values are written with the enum's serde spelling, whatever
    /// its `rename_all`.
    #[test]
    fn choices_use_serde_spellings() {
        let dock = DockConfig::default();
        // `visibility` sits in the placement bundle, `monitors` on its own.
        let field = |key: &str| {
            DockConfig::fields()
                .into_iter()
                .flat_map(|field| match &field.editor {
                    super::super::schema::Editor::Bundle(fields) => fields.to_vec(),
                    _ => vec![field],
                })
                .find(|f| f.key == key)
                .unwrap()
        };
        assert_eq!(
            field("visibility")
                .current_value(&dock)
                .unwrap()
                .to_string()
                .trim(),
            "\"intelligent-hide\""
        );
        assert_eq!(
            field("monitors")
                .current_value(&dock)
                .unwrap()
                .to_string()
                .trim(),
            "\"primaryonly\""
        );
    }

    /// Numbers keep the field's own TOML type.
    #[test]
    fn integers_are_written_as_integers() {
        let field = ActiveWindowConfig::fields()
            .into_iter()
            .find(|f| f.key == "max_length")
            .unwrap();
        let value = field.current_value(&ActiveWindowConfig::default()).unwrap();
        assert!(value.is_integer(), "{value}");
        assert!(field.is_modified(&ActiveWindowConfig {
            max_length: 7,
            ..Default::default()
        }));
    }

    /// The profile row shows the stock profile as its default and names
    /// both files it writes.
    #[test]
    fn the_profile_row_defaults_to_floating_and_writes_both_files() {
        let field = profile_field::<BarConfig>(|bar| bar);
        assert_eq!(field.display_default(), ui::profiles()[0].name);
        assert_eq!(field.display_default(), "Floating");
        assert_eq!(field.files(), ["theme.toml", "config.toml"]);
    }
}
