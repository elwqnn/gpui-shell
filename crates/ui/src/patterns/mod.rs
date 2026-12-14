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
pub mod preview;
pub mod surface;
pub mod tray;

pub use bar::{
    BarChip, BarChipStyle, BarCtx, BarEdge, BarInk, BarMetrics, BarRhythm, BarSegment, BarShape,
    BarSpec, BarStyle, BarSurface, CellMetrics, ChipGeometry, Chrome, IslandEnds, IslandMember,
    SegmentStyle, Shell, island_radius,
};
pub use frame::ScreenFrame;
pub use launcher::{
    ActionBar, ActionHint, BarCorners, ElementBuilder, Facets, Fact, Handler, Hero, IndexRow,
    Inspector, LauncherFrame, Lead, MediaControls, MenuEntry, MenuView, Meta, Related, RelatedRow,
    RowHandler, ScopeChip, ThumbCell, cell_gap, cell_height, index_width, mini_bar,
    render_inspector, render_lead, render_picture, row_height, scope_count, theme_thumbnail,
};
pub use osd::OsdIndicator;
pub use surface::{
    PanelEdge, PanelFrame, PanelSurface, SurfaceChrome, artwork, card_radius, panel_scrollbar,
    surface_gap, surface_padding, surface_radius, well,
};
