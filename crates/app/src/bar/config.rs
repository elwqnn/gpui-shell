use gpui::px;
use serde::{Deserialize, Serialize};
use ui::patterns::{BarCtx, BarRhythm, BarSurface};
use ui::{Spacing, border_width, dimension_opt};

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

/// How the bar meets the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarStyle {
    /// Flush against the screen edge.
    Attached,
    /// Inset from the screen edges with rounded corners (see `bar.floating`).
    Floating,
    /// The old spelling of an attached bar with `[frame]` enabled, its
    /// geometry under `bar.frame`. Still read; not offered.
    Frame,
    /// No bar: each entry of `start`, `center` and `end` is its own island,
    /// `size` thick. A nested list (`["Clock", "Notifications"]`) shares one.
    /// The stock look.
    #[default]
    Bubbles,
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

impl BarStyle {
    pub const ALL: [Self; 3] = [Self::Attached, Self::Floating, Self::Bubbles];

    pub fn label(self) -> &'static str {
        match self {
            Self::Attached => "Attached",
            Self::Floating => "Floating",
            Self::Frame => "Frame",
            Self::Bubbles => "Bubbles",
        }
    }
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

/// The space between and around the segments widgets sit in, in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentSpacing {
    pub gap: f32,
    pub inset: f32,
    pub padding: f32,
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
    #[inline(always)]
    pub fn is_vertical(&self) -> bool {
        self.position.is_vertical()
    }

    /// The bar, or each island with `bubbles`, across in px.
    pub fn size(&self) -> f32 {
        f32::from(BarCtx::island())
    }

    /// Padding in px at the bar's two ends; `None` leaves it to the style.
    pub fn padding(&self) -> Option<f32> {
        dimension_opt(|s| s.bar_padding).map(f32::from)
    }

    /// A floating bar's distance from the screen edges, read at use time so
    /// it follows the theme's spacing.
    pub fn floating_gap(&self) -> f32 {
        // The island margin's range: an infinite gap would reach every layout sum.
        let gap = self.floating.gap.unwrap_or_else(|| Spacing::Medium.value());
        gap.max(0.)
            .min(Self::MAX_FLOATING_GAP * ui::tokens().grid.unit)
    }

    /// `floating.gap`'s upper bound, in grid units.
    pub const MAX_FLOATING_GAP: f32 = 50.;

    /// Distance from the screen edge to the bar's far side: what the bar
    /// takes away from the rest of the output.
    pub fn depth(&self) -> f32 {
        match self.style {
            BarStyle::Floating => self.floating_gap() + self.size(),
            BarStyle::Bubbles => self.size() + self.segment_spacing().inset * 2.,
            BarStyle::Attached | BarStyle::Frame => self.size(),
        }
    }

    /// The floating gap and the window thickness on a display whose
    /// exclusive zones may take `half` px across (see
    /// [`crate::state::max_zone`]): together never more than `half`.
    pub fn fit(&self, half: f32) -> (f32, f32) {
        let gap = match self.style {
            BarStyle::Floating => self.floating_gap().min(half / 2.),
            BarStyle::Attached | BarStyle::Frame | BarStyle::Bubbles => 0.,
        };
        // Islands carry their margin inside a transparent window.
        let thickness = match self.style {
            BarStyle::Bubbles => self.depth(),
            BarStyle::Attached | BarStyle::Frame | BarStyle::Floating => self.size(),
        };
        (gap, thickness.clamp(1., (half - gap).max(1.)))
    }

    /// The bar background at its opacity, or the theme's.
    pub fn background_color(&self, theme: &ui::Theme) -> gpui::Hsla {
        theme.surface(theme.tokens().surface.bar)
    }

    /// The segment spacing for this style: `bubbles` islands keep their
    /// gap and margin tokens, every other style sits flush. A stretched bar
    /// has no chip chrome to tell entries apart, so its segments keep a
    /// breath of padding at their ends unless the theme sets one.
    pub fn segment_spacing(&self) -> SegmentSpacing {
        let padding = dimension_opt(|s| s.bar_segment_padding);
        let (gap, inset) = match self.style {
            BarStyle::Bubbles => (BarCtx::island_gap(), BarCtx::island_margin()),
            BarStyle::Attached | BarStyle::Floating | BarStyle::Frame => (px(0.), px(0.)),
        };
        let padding = match padding {
            Some(padding) => padding,
            None if self.widget_stretch => self.rhythm().breath,
            None => px(0.),
        };
        SegmentSpacing {
            gap: f32::from(gap),
            inset: f32::from(inset),
            padding: f32::from(padding),
        }
    }

    /// Px the bar's own hairline takes off its thickness: one edge when
    /// attached, both when floating; the frame draws its own and bubbles
    /// move the border onto the segments.
    fn border_thickness(&self) -> f32 {
        let edges = match self.style {
            _ if !self.show_border => 0.,
            BarStyle::Attached => 1.,
            BarStyle::Floating => 2.,
            BarStyle::Frame | BarStyle::Bubbles => 0.,
        };
        edges * f32::from(border_width())
    }

    /// What a segment gets across the bar: the size minus the bar's border,
    /// its edge padding and the segment inset on both sides. Explicit, so a
    /// stretched chip or a square workspace cell is exact rather than
    /// "fill whatever is left".
    pub fn segment_thickness(&self) -> f32 {
        if self.style == BarStyle::Bubbles {
            return self.size();
        }
        let edge = if self.is_vertical() {
            f32::from(BarSurface::vertical_edge_padding()) * 2.
        } else {
            0.
        };
        let inset = self.segment_spacing().inset * 2.;
        (self.size() - self.border_thickness() - edge - inset).max(0.)
    }

    /// The spacing grid everything in and around the bar is laid out on,
    /// from the size itself: hairlines draw over it, so chips stay on the
    /// grid whatever the border.
    pub fn rhythm(&self) -> BarRhythm {
        BarRhythm::derive(px(self.size()))
    }

    /// How far a panel opened from the bar sits from it and from the screen
    /// edges: a floating bar's gap, an island's margin, otherwise one
    /// breath of the bar's rhythm.
    pub fn panel_gap(&self) -> f32 {
        match self.style {
            BarStyle::Floating => self.floating_gap(),
            BarStyle::Bubbles => f32::from(BarCtx::island_margin()),
            BarStyle::Attached | BarStyle::Frame => f32::from(self.rhythm().breath),
        }
    }

    /// The part of [`Self::panel_gap`] past the bar layer, which already
    /// holds the inset under the islands.
    pub fn panel_drop(&self) -> f32 {
        match self.style {
            BarStyle::Bubbles => (self.panel_gap() - self.segment_spacing().inset).max(0.),
            BarStyle::Attached | BarStyle::Floating | BarStyle::Frame => self.panel_gap(),
        }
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

    #[test]
    fn a_floating_bar_takes_its_gap_from_the_output() {
        let bar = BarConfig {
            style: BarStyle::Floating,
            ..BarConfig::default()
        };
        assert_eq!(bar.depth(), bar.size() + bar.floating_gap());
    }

    /// The gap stays in the island margin's range, and gap and window
    /// together never take more than the display allows.
    #[test]
    fn a_floating_bar_fits_its_display() {
        let mut bar = BarConfig {
            style: BarStyle::Floating,
            ..BarConfig::default()
        };
        let unit = ui::tokens().grid.unit;
        bar.floating.gap = Some(f32::INFINITY);
        assert_eq!(bar.floating_gap(), BarConfig::MAX_FLOATING_GAP * unit);
        bar.floating.gap = Some(f32::NAN);
        assert_eq!(bar.floating_gap(), 0.);
        bar.floating.gap = Some(20.);
        assert_eq!(bar.fit(1000.), (20., bar.size()));
        assert_eq!(bar.fit(30.), (15., 15.));
    }

    #[test]
    fn a_panel_opens_12_px_under_an_island() {
        let islands = BarConfig::default();
        assert_eq!(islands.panel_gap(), 12.);
        assert_eq!(islands.panel_drop(), 0.);
        let attached = BarConfig {
            style: BarStyle::Attached,
            ..BarConfig::default()
        };
        assert_eq!(attached.panel_drop(), attached.panel_gap());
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

    /// Islands keep their gap and margin tokens; flush styles drop them.
    #[test]
    fn segment_spacing_follows_the_style() {
        let bar = BarConfig::default();
        let spacing = bar.segment_spacing();
        assert_eq!(spacing.gap, f32::from(BarCtx::island_gap()));
        assert_eq!(spacing.inset, f32::from(BarCtx::island_margin()));
        assert_eq!(spacing.padding, 0.0);

        let bar = BarConfig {
            style: BarStyle::Floating,
            ..Default::default()
        };
        let spacing = bar.segment_spacing();
        assert_eq!(
            (spacing.gap, spacing.inset, spacing.padding),
            (0.0, 0.0, 0.0)
        );

        // An old `[segments]` key is folded into the theme, never read here.
        let bar: BarConfig = toml::from_str("style = \"bubbles\"\n[segments]\ngap = 12\n")
            .expect("bar config parses");
        assert_eq!(bar.segments.gap, Some(12.0));
        assert_eq!(bar.segment_spacing().gap, f32::from(BarCtx::island_gap()));
    }

    /// The thickness handed to a segment is what the bar has left after its
    /// own hairline and the inset, so a stretched chip never overflows.
    #[test]
    fn segment_thickness_subtracts_border_and_inset() {
        let attached = BarConfig {
            style: BarStyle::Attached,
            position: BarPosition::Top,
            ..Default::default()
        };
        assert_eq!(attached.size(), 36.0);
        assert_eq!(attached.segment_thickness(), 35.0);

        let borderless = BarConfig {
            show_border: false,
            ..attached.clone()
        };
        assert_eq!(borderless.segment_thickness(), 36.0);

        let floating = BarConfig {
            style: BarStyle::Floating,
            ..attached.clone()
        };
        assert_eq!(floating.segment_thickness(), 34.0);

        // Islands are `size` thick; the margin sits outside them.
        let bubbles = BarConfig {
            style: BarStyle::Bubbles,
            ..attached.clone()
        };
        assert_eq!(bubbles.segment_thickness(), 36.0);
        assert_eq!(bubbles.depth(), 36.0 + 2.0 * 12.0);

        let vertical = BarConfig {
            position: BarPosition::Left,
            ..attached
        };
        assert_eq!(vertical.segment_thickness(), 36.0 - 1.0 - 2.0);
    }

    /// The stock bar is the islands of the bar states: 36 px islands in a
    /// 60 px layer, with the default layout of the proposal.
    #[test]
    fn the_stock_bar_is_the_islands() {
        let bar = BarConfig::default();
        assert_eq!(bar.style, BarStyle::Bubbles);
        assert_eq!(bar.segment_thickness(), 36.0);
        assert_eq!(bar.depth(), 60.0);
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
        assert_eq!(blocky.segment_thickness(), blocky.size());
        // Flush segments still pad their ends by a breath, so entries read
        // as blocks without colour fills.
        assert_eq!(
            blocky.segment_spacing().padding,
            f32::from(blocky.rhythm().breath)
        );
        assert_eq!(blocky.segment_spacing().gap, 0.0);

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
            rounded.segment_spacing(),
            BarConfig::default().segment_spacing()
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
