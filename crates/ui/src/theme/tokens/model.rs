//! The runtime token set and its `[tokens]` file form.
//!
//! Every family is a full struct (the resolved values) plus a partial twin
//! in which every key is optional: the partial is what `theme.toml` holds,
//! the full struct is the defaults refined by it. Resolving clamps each
//! value to its range and reports what it clamped.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::theme::Theme;

/// A value resolving moved into its range, or a NaN it replaced.
#[derive(Debug, Clone, PartialEq)]
pub struct Clamped {
    /// Dotted path from the file root, e.g. `tokens.grid.unit`.
    pub key: String,
    /// What the file held.
    pub value: f32,
    /// What the shell uses instead; NaN when an optional token is left unset.
    pub used: f32,
}

impl fmt::Display for Clamped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.value.is_nan() && self.used.is_nan() {
            write!(f, "{} is not a number, left unset", self.key)
        } else if self.value.is_nan() {
            write!(f, "{} is not a number, using {}", self.key, self.used)
        } else {
            write!(
                f,
                "{} = {} is out of range, using {}",
                self.key, self.value, self.used
            )
        }
    }
}

/// A token value or a family of them: knows its partial form and how to
/// refine itself by one.
pub trait Token: Clone + PartialEq + fmt::Debug {
    type Partial: Clone + Default + PartialEq + fmt::Debug + Serialize + DeserializeOwned;

    /// `self` (the default) refined by `partial`, clamped into `range`.
    fn refine(
        &self,
        partial: &Self::Partial,
        range: Option<(f32, f32)>,
        key: &str,
        clamped: &mut Vec<Clamped>,
    ) -> Self;

    /// The keys where `self` differs from `base`, so writing the result and
    /// refining `base` by it gives `self` back.
    fn diff(&self, base: &Self) -> Self::Partial;

    /// Every key set to `self`: the full value set as a file would hold it.
    fn fill(&self) -> Self::Partial;

    /// Hands every leaf to `f`; a value `f` returns replaces it.
    fn walk(&mut self, key: &str, range: Option<(f32, f32)>, f: &mut Walker<'_>);
}

/// What [`Token::walk`] calls on each leaf.
pub type Walker<'a> = dyn FnMut(&str, Option<(f32, f32)>, Leaf) -> Option<Leaf> + 'a;

/// One token value, as the workbench edits it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leaf {
    Number(f32),
    /// An override that may be unset.
    Optional(Option<f32>),
    Bool(bool),
    Slot(Slot),
    Weight(Weight),
}

fn join(key: &str, field: &str) -> String {
    if key.is_empty() {
        field.to_string()
    } else {
        format!("{key}.{field}")
    }
}

fn clamp(
    value: f32,
    fallback: f32,
    range: Option<(f32, f32)>,
    key: &str,
    out: &mut Vec<Clamped>,
) -> f32 {
    let used = if value.is_nan() {
        fallback
    } else if let Some((min, max)) = range {
        value.clamp(min, max)
    } else {
        value
    };
    if used != value {
        out.push(Clamped {
            key: key.to_string(),
            value,
            used,
        });
    }
    used
}

impl Token for f32 {
    type Partial = Option<f32>;

    fn refine(
        &self,
        partial: &Option<f32>,
        range: Option<(f32, f32)>,
        key: &str,
        out: &mut Vec<Clamped>,
    ) -> Self {
        partial.map_or(*self, |value| clamp(value, *self, range, key, out))
    }

    fn diff(&self, base: &Self) -> Option<f32> {
        (self != base).then_some(*self)
    }

    fn fill(&self) -> Option<f32> {
        Some(*self)
    }

    fn walk(&mut self, key: &str, range: Option<(f32, f32)>, f: &mut Walker<'_>) {
        if let Some(Leaf::Number(value)) = f(key, range, Leaf::Number(*self)) {
            *self = value;
        }
    }
}

/// An optional override: unset falls back to something else at the call site.
impl Token for Option<f32> {
    type Partial = Option<f32>;

    fn refine(
        &self,
        partial: &Option<f32>,
        range: Option<(f32, f32)>,
        key: &str,
        out: &mut Vec<Clamped>,
    ) -> Self {
        match partial {
            // NaN means unset: the range minimum could be an invisible surface.
            Some(value) if value.is_nan() => {
                out.push(Clamped {
                    key: key.to_string(),
                    value: *value,
                    used: self.unwrap_or(f32::NAN),
                });
                *self
            }
            Some(value) => Some(clamp(*value, *value, range, key, out)),
            None => *self,
        }
    }

    fn diff(&self, base: &Self) -> Option<f32> {
        if self != base { *self } else { None }
    }

    fn fill(&self) -> Option<f32> {
        *self
    }

    fn walk(&mut self, key: &str, range: Option<(f32, f32)>, f: &mut Walker<'_>) {
        if let Some(Leaf::Optional(value)) = f(key, range, Leaf::Optional(*self)) {
            *self = value;
        }
    }
}

macro_rules! plain_token {
    ($($ty:ty => $leaf:ident),*) => {$(
        impl Token for $ty {
            type Partial = Option<$ty>;

            fn refine(&self, partial: &Option<$ty>, _: Option<(f32, f32)>, _: &str, _: &mut Vec<Clamped>) -> Self {
                partial.unwrap_or(*self)
            }

            fn diff(&self, base: &Self) -> Option<$ty> {
                (self != base).then_some(*self)
            }

            fn fill(&self) -> Option<$ty> {
                Some(*self)
            }

            fn walk(&mut self, key: &str, range: Option<(f32, f32)>, f: &mut Walker<'_>) {
                if let Some(Leaf::$leaf(value)) = f(key, range, Leaf::$leaf(*self)) {
                    *self = value;
                }
            }
        }
    )*};
}

plain_token!(bool => Bool, Slot => Slot, Weight => Weight);

/// Declares token families: `name: Type = default, [min, max];` per key.
/// `[retired a, b]` after the partial's name keeps old keys loadable: read,
/// ignored, never written.
macro_rules! families {
    (@range) => { None };
    (@range $min:expr, $max:expr) => { Some(($min, $max)) };
    ($(
        $(#[$meta:meta])*
        $name:ident / $partial:ident $([retired $($old:ident),*])? {
            $( $(#[$fmeta:meta])* $field:ident : $ty:ty = $default:expr $(, [$min:expr, $max:expr])? ; )*
        }
    )*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name {
            $( $(#[$fmeta])* pub $field: $ty, )*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $( $field: $default, )* }
            }
        }

        #[doc = concat!("[`", stringify!($name), "`] as `theme.toml` holds it: every key optional.")]
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct $partial {
            $(
                #[serde(skip_serializing_if = "crate::theme::refineable::is_default")]
                pub $field: <$ty as Token>::Partial,
            )*
            $($(
                #[doc(hidden)]
                #[serde(skip_serializing)]
                pub $old: Option<f32>,
            )*)?
        }

        impl Token for $name {
            type Partial = $partial;

            fn refine(&self, partial: &$partial, _: Option<(f32, f32)>, key: &str, out: &mut Vec<Clamped>) -> Self {
                Self { $(
                    $field: self.$field.refine(
                        &partial.$field,
                        families!(@range $($min, $max)?),
                        &format!(concat!("{}.", stringify!($field)), key),
                        out,
                    ),
                )* }
            }

            fn diff(&self, base: &Self) -> $partial {
                $partial { $( $field: self.$field.diff(&base.$field), )* $($( $old: None, )*)? }
            }

            fn fill(&self) -> $partial {
                $partial { $( $field: self.$field.fill(), )* $($( $old: None, )*)? }
            }

            fn walk(&mut self, key: &str, _: Option<(f32, f32)>, f: &mut Walker<'_>) {
                $( self.$field.walk(&join(key, stringify!($field)), families!(@range $($min, $max)?), f); )*
            }
        }
    )*};
}

/// A base16 slot, by name: `"base00"` to `"base0f"`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::EnumIter,
    strum::EnumString,
)]
#[serde(rename_all = "lowercase")]
#[strum(ascii_case_insensitive)]
pub enum Slot {
    Base00,
    Base01,
    Base02,
    Base03,
    Base04,
    Base05,
    Base06,
    Base07,
    Base08,
    Base09,
    Base0a,
    Base0b,
    Base0c,
    Base0d,
    Base0e,
    Base0f,
}

/// A named font weight; [`WeightTokens`] gives each its number.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::EnumIter,
    strum::EnumString,
)]
#[serde(rename_all = "lowercase")]
#[strum(ascii_case_insensitive)]
pub enum Weight {
    Normal,
    Medium,
    Semibold,
    Bold,
}

/// The base font size in px: `text.base_size`'s default and the roles' reference.
const BASE: f32 = 13.0;

/// A text role at `size` px with a `line` px line height (`None` auto),
/// as ratios over the 13 px base.
fn role(size: f32, line: Option<f32>, weight: Weight) -> RoleSpec {
    RoleSpec {
        size: size / BASE,
        line_height: line.map_or(0.0, |line| line / BASE),
        weight,
    }
}

pub(super) fn spring(settle_ms: f32, bounce: f32) -> SpringTokens {
    SpringTokens { settle_ms, bounce }
}

families! {
    /// The whole token set. `theme.toml` `[tokens]`.
    Tokens / TokensPartial {
        grid: GridTokens = GridTokens::default();
        spacing: SpacingTokens = SpacingTokens::default();
        radius: RadiusTokens = RadiusTokens::default();
        border: BorderTokens = BorderTokens::default();
        text: TextTokens = TextTokens::default();
        roles: RoleTokens = RoleTokens::default();
        weight: WeightTokens = WeightTokens::default();
        icon: IconTokens = IconTokens::default();
        size: SizeTokens = SizeTokens::default();
        state: StateTokens = StateTokens::default();
        opacity: OpacityTokens = OpacityTokens::default();
        surface: SurfaceTokens = SurfaceTokens::default();
        shadow: ShadowTokens = ShadowTokens::default();
        motion: MotionTokens = MotionTokens::default();
    }

    /// `[tokens.grid]`: the unit every spacing, radius, icon and size counts in.
    GridTokens / GridTokensPartial {
        /// px per unit, 1..=16.
        unit: f32 = 4.0, [1.0, 16.0];
    }

    /// `[tokens.spacing]`: [`Spacing`](super::Spacing) steps in grid units, 0..=32.
    SpacingTokens / SpacingTokensPartial {
        xxsmall: f32 = 0.5, [0.0, 32.0];
        xsmall: f32 = 1.0, [0.0, 32.0];
        medium: f32 = 2.0, [0.0, 32.0];
        large: f32 = 3.0, [0.0, 32.0];
        xlarge: f32 = 4.0, [0.0, 32.0];
        xxlarge: f32 = 5.0, [0.0, 32.0];
        xxxlarge: f32 = 6.0, [0.0, 32.0];
    }

    /// `[tokens.radius]`: [`Radius`](super::Radius) steps in grid units, 0..=32.
    RadiusTokens / RadiusTokensPartial {
        xsmall: f32 = 0.5, [0.0, 32.0];
        small: f32 = 1.0, [0.0, 32.0];
        large: f32 = 2.0, [0.0, 32.0];
        xlarge: f32 = 3.0, [0.0, 32.0];
        xxlarge: f32 = 4.0, [0.0, 32.0];
        /// Multiplier on every radius, 0 (square) ..= 4. Also read from the
        /// old top-level `radius_scale`.
        scale: f32 = Theme::DEFAULT_RADIUS_SCALE, [0.0, super::Radius::MAX_SCALE];
        /// Units a nested corner never goes below while its surface is rounded.
        nested_floor: f32 = 2.0, [0.0, 32.0];
        /// A shell surface: bar island, panel, launcher.
        surface: f32 = 5.0, [0.0, 32.0];
        /// A floating bar's corners. Was `bar.floating.radius`.
        bar_floating: f32 = 3.0, [0.0, 32.0];
        /// The screen frame's inner corners. Was `frame.radius` and
        /// `bar.frame.radius`.
        bar_frame: f32 = 4.0, [0.0, 32.0];
    }

    /// `[tokens.border]`.
    BorderTokens / BorderTokensPartial {
        /// px, off the grid, 0..=8.
        width: f32 = 1.0, [0.0, 8.0];
    }

    /// `[tokens.text]`: [`TextSize`](super::TextSize) ratios over the base size.
    TextTokens / TextTokensPartial {
        /// px, the window rem, 6..=32. Also read from the old top-level `font_size`.
        base_size: f32 = BASE, [6.0, 32.0];
        xsmall: f32 = 0.77, [0.25, 4.0];
        small: f32 = 0.85, [0.25, 4.0];
        medium: f32 = 1.08, [0.25, 4.0];
        large: f32 = 1.23, [0.25, 4.0];
        xlarge: f32 = 1.38, [0.25, 4.0];
        /// Line height over size for roles with an auto line height, 0.8..=3.
        auto_line_height: f32 = 1.302, [0.8, 3.0];
    }

    /// One [`TextRole`](crate::TextRole): `[tokens.roles.<role>]`.
    RoleSpec / RoleSpecPartial {
        /// Size over the base, 0.25..=6.
        size: f32 = 1.0, [0.25, 6.0];
        /// Line height over the base, 0..=8; `0` is auto.
        line_height: f32 = 0.0, [0.0, 8.0];
        weight: Weight = Weight::Medium;
    }

    /// `[tokens.roles]`: one table per [`TextRole`](crate::TextRole), snake case.
    RoleTokens / RoleTokensPartial {
        query: RoleSpec = role(20., Some(26.), Weight::Medium);
        prefix: RoleSpec = role(20., Some(26.), Weight::Medium);
        heading: RoleSpec = role(18., Some(24.), Weight::Semibold);
        title: RoleSpec = role(15., Some(20.), Weight::Semibold);
        body: RoleSpec = role(13., Some(18.), Weight::Medium);
        action: RoleSpec = role(13., Some(18.), Weight::Semibold);
        label: RoleSpec = role(12., Some(16.), Weight::Semibold);
        tag: RoleSpec = role(12., Some(16.), Weight::Medium);
        subtitle: RoleSpec = role(13., Some(16.), Weight::Medium);
        lead: RoleSpec = role(15., Some(20.), Weight::Medium);
        preview: RoleSpec = role(15., Some(22.), Weight::Medium);
        data_sm: RoleSpec = role(12., Some(16.), Weight::Medium);
        data_md: RoleSpec = role(13., Some(18.), Weight::Medium);
        data_lg: RoleSpec = role(15., Some(20.), Weight::Medium);
        output: RoleSpec = role(15., Some(24.), Weight::Medium);
        log: RoleSpec = role(13., Some(20.), Weight::Medium);
        display: RoleSpec = role(44., Some(52.), Weight::Medium);
        module: RoleSpec = role(13., None, Weight::Medium);
        module_strong: RoleSpec = role(13., None, Weight::Semibold);
        value_xs: RoleSpec = role(11., None, Weight::Medium);
        value_sm: RoleSpec = role(12., None, Weight::Medium);
        value_md: RoleSpec = role(13., None, Weight::Medium);
        clock: RoleSpec = role(14., None, Weight::Medium);
        clock_stacked: RoleSpec = role(13., Some(17.), Weight::Medium);
        mini_sm: RoleSpec = role(8., None, Weight::Medium);
        mini_md: RoleSpec = role(9., None, Weight::Medium);
    }

    /// `[tokens.weight]`: the number behind each [`Weight`], 100..=900.
    WeightTokens / WeightTokensPartial {
        normal: f32 = 400.0, [100.0, 900.0];
        medium: f32 = 500.0, [100.0, 900.0];
        semibold: f32 = 600.0, [100.0, 900.0];
        bold: f32 = 700.0, [100.0, 900.0];
    }

    /// `[tokens.icon]`: [`IconSize`](super::IconSize) presets in grid units,
    /// 0..=64. Icons are grid dimensions: they do not follow `text.base_size`.
    IconTokens / IconTokensPartial {
        xsmall: f32 = 3.0, [0.0, 64.0];
        medium: f32 = 4.0, [0.0, 64.0];
        large: f32 = 5.0, [0.0, 64.0];
        xlarge: f32 = 6.0, [0.0, 64.0];
        xxlarge: f32 = 12.0, [0.0, 64.0];
        /// A tray icon in the bar. Was `size.tray_icon`, and before that
        /// `bar.modules.tray.icon_size`.
        tray: f32 = 4.0, [1.0, 50.0];
    }

    /// `[tokens.size]`: named component dimensions in grid units, 0..=500; a
    /// size that sets a window or an exclusive zone has a tighter range.
    SizeTokens / SizeTokensPartial [retired inspector_room, toast_min_width, tray_icon] {
        /// The bar, or each island of a bubbles bar, across. Was `bar.size`.
        bar_thickness: f32 = 9.0, [1.0, 50.0];
        /// Padding at the bar's two ends; unset, the bar's rhythm decides.
        /// Was `bar.padding`.
        bar_padding: Option<f32> = None, [0.0, 50.0];
        /// Between a bubbles island and the screen. Was `bar.segments.inset`.
        bar_island_margin: f32 = 3.0, [0.0, 50.0];
        /// Between two bubbles islands. Was `bar.segments.gap`.
        bar_island_gap: f32 = 2.0, [0.0, 50.0];
        /// Inside a segment's two ends; unset, each widget's own. Was
        /// `bar.segments.padding`.
        bar_segment_padding: Option<f32> = None, [0.0, 50.0];
        bar_title_width: f32 = 140.0, [0.0, 500.0];
        /// Was `launcher.width` and `launcher.height`.
        launcher_width: f32 = 275.0, [1.0, 500.0];
        launcher_height: f32 = 180.0, [1.0, 500.0];
        launcher_query_height: f32 = 14.0, [0.0, 500.0];
        launcher_act_height: f32 = 11.0, [0.0, 500.0];
        /// The row of widget cards, its padding and hairline included.
        launcher_widgets_height: f32 = 34.0, [0.0, 500.0];
        launcher_index_width: f32 = 80.0, [0.0, 500.0];
        launcher_cell_width: f32 = 37.0, [0.0, 500.0];
        launcher_cell_height: f32 = 26.0, [0.0, 500.0];
        launcher_cell_gap: f32 = 2.0, [0.0, 500.0];
        launcher_thumb_height: f32 = 21.0, [0.0, 500.0];
        launcher_hero_width: f32 = 128.0, [0.0, 500.0];
        launcher_hero_height: f32 = 36.0, [0.0, 500.0];
        inspector_gap: f32 = 4.0, [0.0, 500.0];
        inspector_fact_width: f32 = 62.0, [0.0, 500.0];
        inspector_fact_label: f32 = 23.0, [0.0, 500.0];
        media_width: f32 = 95.0, [0.0, 500.0];
        media_max_height: f32 = 150.0, [0.0, 500.0];
        /// An album cover or notification image.
        artwork: f32 = 14.0, [0.0, 500.0];
        control_center_width: f32 = 85.0, [0.0, 500.0];
        control_center_max_height: f32 = 225.0, [0.0, 500.0];
        tray_width: f32 = 65.0, [0.0, 500.0];
        tray_max_height: f32 = 130.0, [0.0, 500.0];
        tray_submenu_indent: f32 = 3.0, [0.0, 500.0];
        /// Was `notification.center_width` and `notification.center_height`.
        notification_center_width: f32 = 105.0, [1.0, 500.0];
        notification_center_height: f32 = 135.0, [1.0, 500.0];
        notification_popup_rest_height: f32 = 26.0, [0.0, 500.0];
        /// The window a popup stack may grow to. Was `notification.popup_height`.
        notification_popup_height: f32 = 80.0, [1.0, 500.0];
        notification_peek_height: f32 = 2.0, [0.0, 500.0];
        notification_peek_inset: f32 = 3.0, [0.0, 500.0];
        osd_value_width: f32 = 9.0, [0.0, 500.0];
        /// The OSD window along and across its slider.
        osd_length: f32 = 70.0, [1.0, 500.0];
        osd_breadth: f32 = 14.0, [1.0, 500.0];
        /// The screen frame's band on the edges nothing sits on. Was
        /// `frame.thickness` and `bar.frame.thickness`.
        bar_frame_thickness: f32 = 1.5, [0.0, 50.0];
        /// A dock icon. Was `dock.icon_size`.
        dock_icon: f32 = 10.0, [1.0, 100.0];
        /// The dock's window indicator and its hidden handle, across.
        dock_line: f32 = 1.0, [0.0, 500.0];
        dock_indicator_pill: f32 = 2.0, [0.0, 500.0];
        dock_indicator_bar: f32 = 5.0, [0.0, 500.0];
        dock_lift: f32 = 2.0, [0.0, 500.0];
        dock_hidden_strip: f32 = 2.0, [0.0, 500.0];
        dock_menu_width: f32 = 55.0, [0.0, 500.0];
        dock_menu_header_height: f32 = 10.0, [0.0, 500.0];
        dock_menu_header_inset: f32 = 3.0, [0.0, 500.0];
        dock_handle_length: f32 = 12.0, [0.0, 500.0];
        menu_row_inset: f32 = 3.0, [0.0, 500.0];
        tooltip_anchor_gap: f32 = 2.0, [0.0, 500.0];
        tooltip_window_edge: f32 = 1.0, [0.0, 500.0];
        popover_offset: f32 = 1.0, [0.0, 500.0];
        // Every enter's rise (`motion::lift`), not only the panels'.
        panel_enter: f32 = 1.0, [0.0, 500.0];
        scrollbar_thickness: f32 = 2.0, [0.0, 500.0];
        control_xsmall: f32 = 5.0, [0.0, 500.0];
        control_small: f32 = 6.0, [0.0, 500.0];
        control_medium: f32 = 7.0, [0.0, 500.0];
        control_large: f32 = 8.0, [0.0, 500.0];
        control_xlarge: f32 = 9.0, [0.0, 500.0];
        dot: f32 = 2.0, [0.0, 500.0];
        accent_bar: f32 = 4.0, [0.0, 500.0];
        /// A tab underline, a selected row's accent and the text caret.
        accent_line: f32 = 0.5, [0.0, 500.0];
        fade_width: f32 = 12.0, [0.0, 500.0];
        caret_height: f32 = 4.0, [0.0, 500.0];
        query_caret_height: f32 = 6.0, [0.0, 500.0];
        menu_min_width: f32 = 45.0, [0.0, 500.0];
        modal_width: f32 = 105.0, [0.0, 500.0];
        sheet_width: f32 = 90.0, [0.0, 500.0];
        sheet_height: f32 = 75.0, [0.0, 500.0];
        track_thickness: f32 = 1.0, [0.0, 500.0];
        meter_length: f32 = 10.0, [0.0, 500.0];
        slider_thumb: f32 = 3.0, [0.0, 500.0];
        slider_height: f32 = 4.0, [0.0, 500.0];
        switch_width: f32 = 9.0, [0.0, 500.0];
        switch_height: f32 = 5.0, [0.0, 500.0];
        switch_small_width: f32 = 7.0, [0.0, 500.0];
        switch_small_height: f32 = 4.0, [0.0, 500.0];
        skeleton_width: f32 = 30.0, [0.0, 500.0];
        skeleton_height: f32 = 4.0, [0.0, 500.0];
        skeleton_line_height: f32 = 3.0, [0.0, 500.0];
        text_field_width: f32 = 55.0, [0.0, 500.0];
        /// A toast and a notification popup. Was `notification.popup_width`.
        toast_width: f32 = 90.0, [1.0, 500.0];
    }

    /// `[tokens.state]`: which base16 slot each semantic colour takes, the
    /// overlay alphas (0..=1), and the contrast floor.
    StateTokens / StateTokensPartial {
        background: Slot = Slot::Base00;
        surface: Slot = Slot::Base01;
        elevated: Slot = Slot::Base02;
        border: Slot = Slot::Base02;
        border_variant: Slot = Slot::Base01;
        border_disabled: Slot = Slot::Base01;
        text: Slot = Slot::Base05;
        text_muted: Slot = Slot::Base04;
        text_placeholder: Slot = Slot::Base03;
        text_disabled: Slot = Slot::Base03;
        icon: Slot = Slot::Base05;
        icon_muted: Slot = Slot::Base04;
        icon_disabled: Slot = Slot::Base03;
        accent: Slot = Slot::Base0a;
        element_background: Slot = Slot::Base01;
        element_hover: Slot = Slot::Base01;
        element_active: Slot = Slot::Base03;
        element_disabled: Slot = Slot::Base01;
        info: Slot = Slot::Base0c;
        success: Slot = Slot::Base0b;
        warning: Slot = Slot::Base09;
        error: Slot = Slot::Base08;
        hint: Slot = Slot::Base0d;
        hidden: Slot = Slot::Base03;
        ignored: Slot = Slot::Base03;
        /// The bar's launcher glyph.
        bar_launcher: Slot = Slot::Base09;
        /// A media cover with no artwork, and its glyph.
        bar_cover: Slot = Slot::Base0e;
        bar_cover_glyph: Slot = Slot::Base0c;
        /// Workspace glyphs, by number; the seventh takes the first again.
        bar_workspace_1: Slot = Slot::Base09;
        bar_workspace_2: Slot = Slot::Base0c;
        bar_workspace_3: Slot = Slot::Base0a;
        bar_workspace_4: Slot = Slot::Base0b;
        bar_workspace_5: Slot = Slot::Base05;
        bar_workspace_6: Slot = Slot::Base04;
        /// Text alpha laid over `element_hover` on a hovered filled element.
        element_hover_alpha: f32 = 0.06, [0.0, 1.0];
        /// Accent alpha of a selected filled element.
        element_selected_alpha: f32 = 0.15, [0.0, 1.0];
        /// Text alpha of a hovered ghost element.
        ghost_hover_alpha: f32 = 0.06, [0.0, 1.0];
        ghost_active_alpha: f32 = 0.10, [0.0, 1.0];
        /// Accent alpha of a selected ghost element.
        ghost_selected_alpha: f32 = 0.15, [0.0, 1.0];
        status_background_alpha: f32 = 0.12, [0.0, 1.0];
        status_border_alpha: f32 = 0.30, [0.0, 1.0];
        /// Mix muted text and icons toward the full colour until they meet
        /// the minimums below on every rest, hover and selected fill.
        lift_muted: bool = true;
        /// WCAG ratio text must reach, 1..=21.
        min_text_contrast: f32 = 4.5, [1.0, 21.0];
        /// WCAG ratio icons must reach, 1..=21.
        min_icon_contrast: f32 = 3.0, [1.0, 21.0];
    }

    /// `[tokens.opacity]`: [`Opacity`](super::Opacity) steps, 0..=1; the
    /// `_light` keys are the light-scheme variants.
    OpacityTokens / OpacityTokensPartial {
        hidden: f32 = 0.0, [0.0, 1.0];
        shadow: f32 = 0.08, [0.0, 1.0];
        faint: f32 = 0.15, [0.0, 1.0];
        subtle: f32 = 0.3, [0.0, 1.0];
        muted: f32 = 0.5, [0.0, 1.0];
        soft: f32 = 0.7, [0.0, 1.0];
        scrim: f32 = 0.45, [0.0, 1.0];
        hover: f32 = 0.9, [0.0, 1.0];
        shadow_light: f32 = 0.04, [0.0, 1.0];
        subtle_light: f32 = 0.45, [0.0, 1.0];
        muted_light: f32 = 0.65, [0.0, 1.0];
    }

    /// `[tokens.surface]`: shell surface opacity, 0..=1, and per-surface
    /// overrides (unset follows `opacity`). Each was `<surface>.opacity` in
    /// `config.toml`; `panel` was `panels.opacity`.
    SurfaceTokens / SurfaceTokensPartial {
        /// Also read from the old top-level `opacity`.
        opacity: f32 = Theme::DEFAULT_OPACITY, [0.0, 1.0];
        bar: Option<f32> = None, [0.0, 1.0];
        launcher: Option<f32> = None, [0.0, 1.0];
        panel: Option<f32> = None, [0.0, 1.0];
        osd: Option<f32> = None, [0.0, 1.0];
        notification: Option<f32> = None, [0.0, 1.0];
        dock: Option<f32> = None, [0.0, 1.0];
        /// The screen frame's band; unset, it matches the bar.
        frame: Option<f32> = None, [0.0, 1.0];
    }

    /// `[tokens.shadow]`, in px (0..=64) and alpha (0..=1).
    ShadowTokens / ShadowTokensPartial {
        /// Tooltips and popovers.
        popover_y: f32 = 2.0, [0.0, 64.0];
        popover_blur: f32 = 8.0, [0.0, 64.0];
        /// The hard 1 px edge under keys and split buttons.
        edge_y: f32 = 1.0, [0.0, 64.0];
        edge_alpha: f32 = 0.16, [0.0, 1.0];
        /// The accent glow around a focused dock preview.
        glow_blur: f32 = 4.0, [0.0, 64.0];
        glow_spread: f32 = 1.5, [0.0, 64.0];
    }

    /// One spring: `[tokens.motion.<spring>]`.
    SpringTokens / SpringTokensPartial {
        /// ms until it stays within 0.5% of its target, 1..=2000.
        settle_ms: f32 = 200.0, [1.0, 2000.0];
        /// Overshoot as a share of the travel, 0 (none) ..= 0.9.
        bounce: f32 = 0.0, [0.0, 0.9];
    }

    /// `[tokens.motion.transitions]`: one switch per transition kind.
    /// `animations = false` snaps every one whatever these say.
    TransitionTokens / TransitionTokensPartial {
        hover: bool = true;
        toggle: bool = true;
        value: bool = true;
        enter: bool = true;
        cascade: bool = true;
        fade: bool = true;
        bounce: bool = true;
    }

    /// `[tokens.motion]`: durations in ms, springs, switches and the budget
    /// the motion test holds them to. gpui divides by an animation's
    /// duration, so those floor at 1 ms.
    MotionTokens / MotionTokensPartial {
        /// Hover in, fades.
        fast_ms: f32 = 120.0, [1.0, 2000.0];
        /// Hover out and state changes.
        normal_ms: f32 = 180.0, [1.0, 2000.0];
        /// Enters.
        slow_ms: f32 = 260.0, [1.0, 2000.0];
        /// Between two parts of a cascade.
        stagger_ms: f32 = 15.0, [0.0, 2000.0];
        /// Parts after this many land together, 0..=32.
        stagger_steps: f32 = 6.0, [0.0, 32.0];
        /// One turn of a spinner; loops, outside the budget.
        spin_ms: f32 = 1000.0, [1.0, 5000.0];
        /// One skeleton pulse; loops, outside the budget.
        pulse_ms: f32 = 1500.0, [1.0, 5000.0];
        /// How long a transient confirmation ("Copied") stays.
        hold_ms: f32 = 2000.0, [0.0, 5000.0];
        /// Colours and positions in, no overshoot.
        snappy: SpringTokens = spring(190.0, 0.0);
        /// Hover out and state changes, no overshoot.
        smooth: SpringTokens = spring(280.0, 0.0);
        /// Lifts and pops.
        bouncy: SpringTokens = spring(300.0, 0.12);
        transitions: TransitionTokens = TransitionTokens::default();
        /// The longest any transition may run, ms.
        max_duration_ms: f32 = 300.0, [0.0, 5000.0];
        /// The largest overshoot any spring may have.
        max_bounce: f32 = 0.15, [0.0, 0.9];
    }
}

impl Tokens {
    /// The defaults refined by `file`, plus every value that had to move.
    pub fn resolve(file: &TokensPartial) -> (Self, Vec<Clamped>) {
        let mut clamped = Vec::new();
        let tokens = Self::default().refine(file, None, "tokens", &mut clamped);
        (tokens, clamped)
    }

    /// The `[tokens]` table that gives these values: only the keys that
    /// differ from the defaults.
    pub fn to_partial(&self) -> TokensPartial {
        self.diff(&Self::default())
    }

    /// Every leaf by dotted key, in file order; a value `f` returns replaces it.
    pub fn visit(&mut self, mut f: impl FnMut(&str, Option<(f32, f32)>, Leaf) -> Option<Leaf>) {
        self.walk("", None, &mut f);
    }

    /// `key`'s `[min, max]` in the families table, as [`visit`](Self::visit)
    /// reports it.
    pub fn range(key: &str) -> Option<(f32, f32)> {
        let mut found = None;
        Self::default().visit(|k, range, _| {
            if k == key {
                found = range;
            }
            None
        });
        found
    }

    /// What one step of an editor moves `key` by: half a grid unit for
    /// dimensions, a hundredth for ratios and alphas. Every family is named,
    /// so a new one panics here until it gets a step.
    pub fn step(key: &str) -> f32 {
        let (family, field) = key.split_once('.').unwrap_or((key, ""));
        let pick = |cond: bool, yes: f32, no: f32| if cond { yes } else { no };
        match family {
            "grid" | "spacing" | "border" | "icon" | "size" => 0.5,
            "radius" => pick(field == "scale", 0.05, 0.5),
            "text" => pick(field == "base_size", 0.5, 0.01),
            "roles" => pick(field.ends_with("line_height"), 0.05, 0.01),
            "weight" => 50.,
            "state" => pick(field.starts_with("min_"), 0.1, 0.01),
            "opacity" | "surface" => 0.01,
            "shadow" => pick(field.ends_with("alpha"), 0.01, 0.5),
            "motion" if field.ends_with("_ms") => 5.,
            "motion" => pick(field == "stagger_steps", 1., 0.01),
            _ => panic!("no editor step for token family `{family}`"),
        }
    }

    /// Every key as a `[tokens]` file, numbers as written, not widened from f32.
    pub fn to_toml(&self) -> String {
        fn round(table: &mut toml::Table) {
            for (_, value) in table.iter_mut() {
                match value {
                    toml::Value::Float(f) => *f = (*f as f32).to_string().parse().unwrap_or(*f),
                    toml::Value::Table(t) => round(t),
                    _ => {}
                }
            }
        }
        let mut tokens = toml::Table::try_from(self.fill()).expect("tokens serialize");
        round(&mut tokens);
        let file = toml::Table::from_iter([("tokens".to_string(), tokens.into())]);
        toml::to_string(&file).expect("a table serializes")
    }
}
