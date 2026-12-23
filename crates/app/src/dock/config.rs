//! Dock configuration.

use gpui::{Bounds, Pixels, Size, point, px};
use serde::{Deserialize, Serialize};

use ui::patterns::BarEdge;

/// Which monitors show a dock.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    Default,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
pub enum DockMonitors {
    /// Only the primary display gets a dock (default).
    #[default]
    #[strum(to_string = "Primary only")]
    PrimaryOnly,
    /// Every display gets its own dock, scoped to that monitor's windows.
    #[strum(to_string = "All monitors")]
    All,
}

/// When the dock hides itself.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    Default,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "kebab-case")]
pub enum DockVisibility {
    /// Never hides.
    #[strum(to_string = "Always visible")]
    AlwaysVisible,
    /// Hides after a short delay once no window on the dock's monitor is
    /// focused; reveals on pointer-enter at the dock's edge, or as soon as
    /// focus returns to this monitor.
    #[default]
    #[strum(to_string = "Intelligent hide")]
    IntelligentHide,
    /// Hides only while a window on the dock's monitor's current workspace
    /// covers the dock; comes back when the pointer reaches the dock's edge
    /// or nothing is in the way anymore. On compositors that report no
    /// window geometry (Niri), any window on that workspace counts as
    /// covering it.
    #[strum(to_string = "Dodge windows")]
    DodgeWindows,
}

pub use ui::patterns::dock::{DockAlign, DockHoverEffect, DockStyle};

/// Where the dock sits on its edge: what placement, the dodge rule and the
/// menus all work from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockGeometry {
    pub position: BarEdge,
    /// Inset from the edge, and from the ends when aligned to one.
    pub gap: f32,
    pub align: DockAlign,
}

impl DockGeometry {
    /// The dock's offset along an edge `edge_length` long, the dock being
    /// `dock_length` of it.
    pub fn along(&self, edge_length: f32, dock_length: f32) -> f32 {
        match self.align {
            DockAlign::Start => self.gap,
            DockAlign::Center => (edge_length - dock_length).max(0.0) / 2.0,
            DockAlign::End => (edge_length - dock_length - self.gap).max(0.0),
        }
    }

    /// Where a `dock` sized dock sits in `area`.
    pub fn place(&self, area: Bounds<Pixels>, dock: Size<Pixels>) -> Bounds<Pixels> {
        let (width, height) = (f32::from(area.size.width), f32::from(area.size.height));
        let (dock_width, dock_height) = (f32::from(dock.width), f32::from(dock.height));
        let (x, y) = match self.position {
            BarEdge::Top => (self.along(width, dock_width), self.gap),
            BarEdge::Bottom => (
                self.along(width, dock_width),
                height - dock_height - self.gap,
            ),
            BarEdge::Left => (self.gap, self.along(height, dock_height)),
            BarEdge::Right => (
                width - dock_width - self.gap,
                self.along(height, dock_height),
            ),
        };
        Bounds::new(area.origin + point(px(x), px(y)), dock)
    }
}

/// Dock configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockConfig {
    /// Show the dock.
    pub enabled: bool,
    /// Screen edge the dock is anchored to. Independent of `bar.position`.
    pub position: BarEdge,
    /// Floating off the edge, or attached to it.
    pub style: DockStyle,
    /// Span the whole edge instead of fitting the icons.
    pub stretch: bool,
    /// Where the icons sit along the edge: the dock itself when fitted, the
    /// icons inside it when stretched.
    pub align: DockAlign,
    /// A button at the start of the dock that opens the launcher, with the
    /// bar's `LauncherBtn` icon.
    pub launcher: bool,
    /// Reserve the dock's space, as the bar does, so windows never cover it.
    /// Such a dock never hides; `visibility` is ignored.
    pub reserve_space: bool,
    /// Which monitors get a dock.
    pub monitors: DockMonitors,
    /// When the dock hides itself.
    pub visibility: DockVisibility,
    /// Hover effect applied to dock items.
    pub hover_effect: DockHoverEffect,
    /// Pinned app identifiers (desktop file names, e.g. `"firefox.desktop"`).
    /// Pinning from the UI writes `state.toml`, which then overrides this.
    pub pinned: Vec<String>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            position: BarEdge::Bottom,
            style: DockStyle::default(),
            stretch: false,
            align: DockAlign::default(),
            launcher: false,
            reserve_space: false,
            monitors: DockMonitors::default(),
            visibility: DockVisibility::default(),
            hover_effect: DockHoverEffect::default(),
            pinned: Vec::new(),
        }
    }
}

impl DockConfig {
    /// Distance from the screen edge to the dock: the floating inset, or
    /// nothing when attached. Also the gap a stretched dock keeps at its ends.
    pub fn edge_gap(&self) -> f32 {
        ui::patterns::dock::edge_gap(self.style)
    }

    /// The chrome the dock and its `;cfg` preview draw.
    pub fn chrome_style(&self) -> ui::patterns::dock::ChromeStyle {
        ui::patterns::dock::ChromeStyle {
            edge: self.position,
            style: self.style,
            stretch: self.stretch,
            align: self.align,
        }
    }

    pub fn geometry(&self) -> DockGeometry {
        DockGeometry {
            position: self.position,
            gap: self.edge_gap(),
            align: self.align,
        }
    }

    /// The visibility rule that runs: a dock the compositor keeps windows
    /// off has nothing to hide from.
    pub fn effective_visibility(&self) -> DockVisibility {
        if self.reserve_space {
            DockVisibility::AlwaysVisible
        } else {
            self.visibility
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DockAlign, DockConfig, DockGeometry, DockHoverEffect, DockStyle, DockVisibility};
    use ui::patterns::BarEdge;

    #[test]
    fn layout_keys_default_to_the_floating_fitted_dock() {
        let config: DockConfig = toml::from_str("").unwrap();
        assert!(config.enabled);
        assert_eq!(config.style, DockStyle::Floating);
        assert!(!config.stretch && !config.reserve_space && !config.launcher);
        assert_eq!(config.align, DockAlign::Center);
        assert_eq!(config.edge_gap(), 12.0);

        let taskbar: DockConfig = toml::from_str("align = \"start\"\nlauncher = true\n").unwrap();
        assert_eq!(taskbar.align, DockAlign::Start);
        assert!(taskbar.launcher);

        let attached: DockConfig =
            toml::from_str("style = \"attached\"\nstretch = true\nreserve_space = true\n").unwrap();
        assert_eq!(attached.style, DockStyle::Attached);
        assert!(attached.stretch && attached.reserve_space);
        assert_eq!(attached.edge_gap(), 0.0);
    }

    /// Start and end keep the gap from their end; centre ignores it.
    #[test]
    fn alignment_places_the_dock_along_its_edge() {
        let geometry = |align| DockGeometry {
            position: BarEdge::Bottom,
            gap: 8.0,
            align,
        };
        assert_eq!(geometry(DockAlign::Start).along(1920.0, 200.0), 8.0);
        assert_eq!(geometry(DockAlign::Center).along(1920.0, 200.0), 860.0);
        assert_eq!(geometry(DockAlign::End).along(1920.0, 200.0), 1712.0);
        // Stretched, the dock already spans the edge less its gaps.
        assert_eq!(geometry(DockAlign::Center).along(1920.0, 1904.0), 8.0);
    }

    #[test]
    fn a_dock_that_reserves_space_never_hides() {
        let config: DockConfig =
            toml::from_str("reserve_space = true\nvisibility = \"dodge-windows\"\n").unwrap();
        assert_eq!(config.visibility, DockVisibility::DodgeWindows);
        assert_eq!(config.effective_visibility(), DockVisibility::AlwaysVisible);
        assert_eq!(
            DockConfig::default().effective_visibility(),
            DockVisibility::IntelligentHide
        );
    }

    #[test]
    fn hover_effect_deserializes_magnify_lift_from_kebab_case() {
        let config: DockConfig = toml::from_str("hover_effect = \"magnify-lift\"").unwrap();

        assert_eq!(config.hover_effect, DockHoverEffect::MagnifyLift);
    }

    #[test]
    fn visibility_defaults_to_intelligent_hide() {
        let config: DockConfig = toml::from_str("").unwrap();

        assert_eq!(config.visibility, DockVisibility::IntelligentHide);
        let explicit: DockConfig = toml::from_str("visibility = \"always-visible\"").unwrap();
        assert_eq!(explicit.visibility, DockVisibility::AlwaysVisible);
    }
}
