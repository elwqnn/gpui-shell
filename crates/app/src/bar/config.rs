use serde::{Deserialize, Serialize};
use ui::patterns::bar::BarSpec;
pub use ui::patterns::bar::BarStyle;

use super::modules::{
    ActiveWindowConfig, BatteryConfig, ClockConfig, KeyboardLayoutConfig, LauncherBtnConfig,
    MprisConfig, SettingsConfig, SysInfoConfig, TrayConfig, WorkspacesConfig,
};

/// Bar screen position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarPosition {
    /// Left edge of the screen.
    Left,
    /// Right edge of the screen.
    Right,
    /// Top edge of the screen.
    #[default]
    Top,
    /// Bottom edge of the screen.
    Bottom,
}

impl BarPosition {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
        }
    }

    #[inline(always)]
    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// The same edge, as the UI layer names it. Config keeps its own enum
    /// because it carries the serde spelling.
    pub fn edge(self) -> ui::patterns::BarEdge {
        use ui::patterns::BarEdge;
        match self {
            Self::Left => BarEdge::Left,
            Self::Right => BarEdge::Right,
            Self::Top => BarEdge::Top,
            Self::Bottom => BarEdge::Bottom,
        }
    }
}

/// The retired Rounded look was a bubbles bar, so `rounded` still loads as one.
fn style_or_rounded<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BarStyle, D::Error> {
    let name = String::deserialize(d)?;
    if name == "rounded" {
        tracing::warn!(
            "config.toml: `bar.style = \"rounded\"` is no longer used; using \"bubbles\""
        );
        return Ok(BarStyle::Bubbles);
    }
    BarStyle::deserialize(serde::de::value::StrDeserializer::<D::Error>::new(&name))
}

/// Geometry of a floating bar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BarFloatingConfig {
    /// Distance in px between the bar and the screen edges; unset, the
    /// theme's medium spacing.
    pub gap: Option<f32>,
    /// Deprecated: `[tokens.radius] bar_floating` in theme.toml.
    #[serde(skip_serializing)]
    pub radius: Option<f32>,
}

/// Geometry of the screen frame of `style = "frame"`, now in theme.toml.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BarFrameConfig {
    /// Deprecated: `[tokens.size] bar_frame_thickness` in theme.toml.
    #[serde(skip_serializing)]
    pub thickness: Option<f32>,
    /// Deprecated: `[tokens.radius] bar_frame` in theme.toml.
    #[serde(skip_serializing)]
    pub radius: Option<f32>,
}

/// The old `[bar.segments]` knobs, now `[tokens.size]` keys in theme.toml.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BarSegmentsConfig {
    /// Deprecated: `bar_island_gap`.
    #[serde(skip_serializing)]
    pub gap: Option<f32>,
    /// Deprecated: `bar_island_margin`.
    #[serde(skip_serializing)]
    pub inset: Option<f32>,
    /// Deprecated: `bar_segment_padding`.
    #[serde(skip_serializing)]
    pub padding: Option<f32>,
}

/// A section entry: one widget, or several sharing a bubble.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BarItem {
    Widget(String),
    Group(Vec<String>),
}

impl BarItem {
    pub fn names(&self) -> &[String] {
        match self {
            Self::Widget(name) => std::slice::from_ref(name),
            Self::Group(names) => names,
        }
    }
}

impl From<&str> for BarItem {
    fn from(name: &str) -> Self {
        Self::Widget(name.to_string())
    }
}

/// Status bar configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfig {
    /// Deprecated: `[tokens.size] bar_thickness` in theme.toml.
    #[serde(skip_serializing)]
    pub size: Option<f32>,
    /// Deprecated: `[tokens.size] bar_padding` in theme.toml.
    #[serde(skip_serializing)]
    pub padding: Option<f32>,
    /// Screen edge where the bar is placed.
    pub position: BarPosition,
    /// `bubbles`, `attached`, `floating` or `frame`.
    #[serde(deserialize_with = "style_or_rounded")]
    pub style: BarStyle,
    /// Deprecated: `[tokens.surface] bar` in theme.toml. `background` is
    /// an older spelling.
    #[serde(alias = "background", skip_serializing)]
    pub opacity: Option<f32>,
    /// Used when `style = "floating"`.
    pub floating: BarFloatingConfig,
    /// Deprecated, read for `style = "frame"`.
    #[serde(skip_serializing)]
    pub frame: BarFrameConfig,
    /// Deprecated: the `bar_island_*` and `bar_segment_padding` tokens.
    #[serde(skip_serializing)]
    pub segments: BarSegmentsConfig,
    /// Whether the bar draws a border: the screen-facing edge when attached,
    /// all around when floating, the inner outline when framed, around each
    /// pill with bubbles.
    pub show_border: bool,
    /// Whether widgets render a resting background fill. Islands draw no chips.
    pub widget_background: bool,
    /// Whether widgets render a subtle border. Islands draw no chips.
    pub widget_border: bool,
    /// Whether widget chips and workspace cells fill their segment's full
    /// thickness with no margin, so they sit flush and square against each
    /// other (the look of a blocky bar). Corners still follow the theme's
    /// `radius_scale`.
    pub widget_stretch: bool,
    /// Start section widgets (left for horizontal, top for vertical).
    pub start: Vec<BarItem>,
    /// Center section widgets.
    pub center: Vec<BarItem>,
    /// End section widgets (right for horizontal, bottom for vertical).
    pub end: Vec<BarItem>,
    /// Bar modules
    pub modules: ModulesConfig,
}

/// Bar module configurations.
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModulesConfig {
    pub clock: ClockConfig,
    pub battery: BatteryConfig,
    pub workspaces: WorkspacesConfig,
    pub tray: TrayConfig,
    pub sysinfo: SysInfoConfig,
    pub mpris: MprisConfig,
    pub active_window: ActiveWindowConfig,
    pub keyboard_layout: KeyboardLayoutConfig,
    pub launcher_btn: LauncherBtnConfig,
    pub settings: SettingsConfig,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            size: None,
            padding: None,
            position: BarPosition::default(),
            style: BarStyle::default(),
            opacity: None,
            floating: BarFloatingConfig::default(),
            frame: BarFrameConfig::default(),
            segments: BarSegmentsConfig::default(),
            show_border: true,
            widget_background: true,
            widget_border: true,
            widget_stretch: false,
            start: vec!["LauncherBtn".into(), "Workspaces".into(), "SysInfo".into()],
            center: vec!["ActiveWindow".into()],
            end: vec![
                "Mpris".into(),
                BarItem::Group(vec!["Systray".into(), "KeyboardLayout".into()]),
                "Settings".into(),
                BarItem::Group(vec!["Clock".into(), "Notifications".into()]),
            ],
            modules: ModulesConfig::default(),
        }
    }
}

impl BarConfig {
    /// `floating.gap`'s upper bound, in grid units.
    pub const MAX_FLOATING_GAP: f32 = BarSpec::MAX_FLOATING_GAP;

    #[inline(always)]
    pub fn is_vertical(&self) -> bool {
        self.position.is_vertical()
    }

    /// The bar's look, as the shell and the stories render it.
    pub fn spec(&self) -> BarSpec {
        BarSpec {
            edge: self.position.edge(),
            style: self.style,
            // The old spelling always drew a frame.
            framed: self.style == BarStyle::Frame,
            floating_gap: self.floating.gap,
            show_border: self.show_border,
            widget_background: self.widget_background,
            widget_border: self.widget_border,
            widget_stretch: self.widget_stretch,
        }
    }

    /// See [`BarSpec::fit`].
    pub fn fit(&self, half: f32) -> (f32, f32) {
        self.spec().fit(half)
    }

    /// See [`BarSpec::panel_gap`].
    pub fn panel_gap(&self) -> f32 {
        self.spec().panel_gap()
    }

    /// See [`BarSpec::panel_drop`].
    pub fn panel_drop(&self) -> f32 {
        self.spec().panel_drop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A section mixes plain names with nested lists, the bubbles that hold several widgets.
    #[test]
    fn sections_take_widgets_and_groups() {
        let raw = concat!(
            "style = \"bubbles\"\n",
            "start = [\"LauncherBtn\", [\"Clock\", \"Notifications\"]]\n",
        );

        let bar: BarConfig = toml::from_str(raw).expect("bar config parses");

        assert_eq!(bar.style, BarStyle::Bubbles);
        assert_eq!(bar.start[0], BarItem::from("LauncherBtn"));
        assert_eq!(
            bar.start[1].names(),
            ["Clock".to_string(), "Notifications".to_string()]
        );
    }

    /// `background` was the opacity's name before the theme got one; a
    /// config that still uses it keeps its bar.
    #[test]
    fn background_is_an_alias_for_opacity() {
        let bar: BarConfig = toml::from_str("background = 0.8\n").expect("bar config parses");
        assert_eq!(bar.opacity, Some(0.8));
        let bar: BarConfig = toml::from_str("opacity = 0.5\n").expect("bar config parses");
        assert_eq!(bar.opacity, Some(0.5));
        assert_eq!(BarConfig::default().opacity, None);
    }

    /// An old `[segments]` key is folded into the theme, never read here.
    #[test]
    fn old_segment_keys_are_never_read() {
        let bar: BarConfig = toml::from_str("style = \"bubbles\"\n[segments]\ngap = 12\n")
            .expect("bar config parses");
        assert_eq!(bar.segments.gap, Some(12.0));
        assert_eq!(
            bar.spec().segment_spacing(),
            BarSpec::default().segment_spacing()
        );
    }

    /// The stock bar is the islands of the bar states: 36 px islands in a
    /// 60 px layer, with the default layout of the proposal.
    #[test]
    fn the_stock_bar_is_the_islands() {
        let bar = BarConfig::default();
        assert_eq!(bar.spec(), BarSpec::default());
        assert_eq!(bar.spec().segment_thickness(), 36.0);
        assert_eq!(bar.spec().depth(), 60.0);
        let names = |items: &[BarItem]| -> Vec<Vec<String>> {
            items.iter().map(|item| item.names().to_vec()).collect()
        };
        assert_eq!(
            names(&bar.end),
            [
                vec!["Mpris".to_string()],
                vec!["Systray".to_string(), "KeyboardLayout".to_string()],
                vec!["Settings".to_string()],
                vec!["Clock".to_string(), "Notifications".to_string()],
            ]
        );
    }

    /// The two reference bars from the spec parse as written.
    #[test]
    fn reference_configs_parse() {
        let blocky: BarConfig = toml::from_str(concat!(
            "position = \"top\"\n",
            "style = \"attached\"\n",
            "show_border = false\n",
            "widget_background = false\n",
            "widget_border = false\n",
            "widget_stretch = true\n",
            "padding = 0\n",
            "start = [\"LauncherBtn\", \"Workspaces\", \"SysInfo\"]\n",
            "center = [\"ActiveWindow\"]\n",
            "end = [\"Mpris\", \"Notifications\", [\"Systray\", \"KeyboardLayout\"], \"Settings\", \"Clock\"]\n",
        ))
        .expect("blocky config parses");
        assert!(blocky.widget_stretch);
        assert_eq!(blocky.padding, Some(0.0));
        assert_eq!(blocky.end.len(), 5);
        let spec = blocky.spec();
        assert_eq!(spec.segment_thickness(), spec.size());
        // Flush segments still pad their ends by a breath, so entries read
        // as blocks without colour fills.
        assert_eq!(
            spec.segment_spacing().padding,
            f32::from(spec.rhythm().breath)
        );
        assert_eq!(spec.segment_spacing().gap, 0.0);

        let rounded: BarConfig = toml::from_str(concat!(
            "position = \"top\"\n",
            "style = \"bubbles\"\n",
            "widget_background = false\n",
            "widget_border = false\n",
            "start = [\"LauncherBtn\", \"Workspaces\", \"SysInfo\"]\n",
            "center = [\"ActiveWindow\"]\n",
            "end = [[\"Systray\", \"KeyboardLayout\"], \"Settings\", [\"Clock\", \"Notifications\"]]\n",
        ))
        .expect("rounded config parses");
        assert_eq!(
            rounded.spec().segment_spacing(),
            BarSpec::default().segment_spacing()
        );
        assert_eq!(rounded.end[2].names().len(), 2);
    }

    /// `Frame` is read for old files but no longer offered: the frame is
    /// its own section.
    #[test]
    fn position_and_style_catalogues_are_complete() {
        assert_eq!(BarPosition::ALL.len(), 4);
        assert_eq!(BarStyle::ALL.len(), 3);
        assert!(!BarStyle::ALL.contains(&BarStyle::Frame));
        assert!(BarPosition::ALL.iter().all(|p| !p.label().is_empty()));
        assert!(BarStyle::ALL.iter().all(|s| !s.label().is_empty()));
        let legacy: BarConfig = toml::from_str("style = \"frame\"").expect("still parses");
        assert_eq!(legacy.style, BarStyle::Frame);
    }
}
