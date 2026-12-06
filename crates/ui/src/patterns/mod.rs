//! Composite shell surfaces - whole UIs rather than widgets.
//!
//! Where [`components`](crate::components) are primitives that assume nothing
//! about their surroundings, a pattern is shaped for one shell surface.
//!
//! Kept out of the crate-root glob: `use ui::*` pulls in `components`, never
//! `patterns`, so a pattern is always spelled `ui::patterns::LauncherFrame`.
//! Patterns own presentation only - state and keybindings stay in the app.

pub mod bar;
pub mod control_center;
pub mod dock;
pub mod frame;
pub mod launcher;
pub mod media;
pub mod notification;
pub mod osd;
pub mod surface;
pub mod tray;

pub use bar::{
    BarChip, BarChipStyle, BarCtx, BarEdge, BarInk, BarMetrics, BarRhythm, BarSegment, BarShape,
    BarSurface, BatteryTone, CellMetrics, ChipGeometry, IslandEnds, IslandMember, SegmentStyle,
};
pub use frame::ScreenFrame;
pub use launcher::{
    ActionBar, ActionHint, BarCorners, CELL_GAP, CELL_HEIGHT, ElementBuilder, Facets, Fact,
    Handler, Hero, INDEX_WIDTH, IndexRow, Inspector, LAUNCHER_HEIGHT, LAUNCHER_WIDTH,
    LauncherFrame, Lead, MediaControls, MenuEntry, MenuView, Meta, ROW_HEIGHT, Related, RelatedRow,
    RowHandler, ScopeChip, ThumbCell, mini_bar, render_inspector, render_lead, render_picture,
    scope_count, theme_thumbnail,
};
pub use osd::OsdIndicator;
pub use surface::{
    PanelEdge, PanelFrame, PanelSurface, card_radius, panel_fill, panel_scrollbar, surface_gap,
    surface_padding, surface_radius,
};
