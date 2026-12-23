//! [`ButtonLike`] - the shared chrome behind every button.

use std::rc::Rc;

use crate::components::focus;
use crate::components::icon::{Icon, IconName, IconSize};
use crate::theme::{
    ActiveTheme, Color, Fade, Level, Opacity, Radius, Spacing, TextRole, border_width, dimension,
    motion,
};
use gpui::{
    AnyElement, AnyView, App, ClickEvent, CursorStyle, DefiniteLength, Div, ElementId, Hsla,
    IntoElement, MouseButton, ParentElement, Pixels, RenderOnce, Role, SharedString,
    StyleRefinement, Toggled, Window, div, prelude::*, relative, transparent_black,
};
use smallvec::SmallVec;

use crate::traits::{
    ClickHandler, Clickable, Disableable, StyledExt, ToggleState, Toggleable, TooltipBuilder,
};

/// Buttons that can swap their [`ButtonStyle`] when in the selected state.
pub trait SelectableButton: Toggleable {
    fn selected_style(self, style: ButtonStyle) -> Self;
}

/// The "every button speaks the same dialect" trait - id, style, size,
/// tooltip, name.
pub trait ButtonCommon: Clickable + Disableable {
    /// The button's element id.
    fn id(&self) -> &ElementId;

    /// Set the visual style. Defaults to [`ButtonStyle::Filled`].
    fn style(self, style: ButtonStyle) -> Self;

    /// Set the size preset. Defaults to [`ButtonSize::Default`].
    fn size(self, size: ButtonSize) -> Self;

    /// Attach a tooltip builder.
    fn tooltip(self, tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self;

    /// The name a screen reader says, for a button with no text.
    fn aria_label(self, label: impl Into<SharedString>) -> Self;
}

/// The visual variant of a button.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    /// Solid filled background.
    #[default]
    Filled,
    /// A level-coloured tint - soft background plus a coloured border.
    Tinted(Level),
    /// Bordered, transparent-until-hover background.
    Outlined,
    /// Like [`ButtonStyle::Outlined`] but with a more recessive (variant) border tone.
    OutlinedGhost,
    /// Transparent until hover. Toolbar / inline-action style.
    Subtle,
    /// Transparent with no border, tinting only on hover/active.
    Ghost,
    /// Fully transparent in every state.
    Transparent,
}

/// Resolved background + border colors for one (style x state) pair.
#[derive(Debug, Clone, Copy)]
pub(super) struct ButtonLikeStyles {
    pub background: Hsla,
    pub border: Hsla,
}

/// Lets a child restyle on the button hover.
pub(super) const BUTTON_GROUP: &str = "ui_button";

/// The soft fill and border of a [`ButtonStyle::Tinted`] button, faded from its level.
fn tint_styles(level: Level, background: Opacity, border: Opacity, cx: &App) -> ButtonLikeStyles {
    let fg = cx.theme().colors().level(level).fg;
    ButtonLikeStyles {
        background: fg.fade(background),
        border: fg.fade(border),
    }
}

impl ButtonStyle {
    pub(super) fn enabled(self, cx: &App) -> ButtonLikeStyles {
        let colors = cx.theme().colors();
        match self {
            ButtonStyle::Filled => ButtonLikeStyles {
                background: colors.accent,
                border: transparent_black(),
            },
            ButtonStyle::Tinted(level) => tint_styles(level, Opacity::Faint, Opacity::Muted, cx),
            ButtonStyle::Outlined => ButtonLikeStyles {
                background: transparent_black(),
                border: colors.border,
            },
            ButtonStyle::OutlinedGhost => ButtonLikeStyles {
                background: transparent_black(),
                border: colors.border_variant,
            },
            // Filled surface with a border - mirrors the draft's `.btn.subtle`.
            ButtonStyle::Subtle => ButtonLikeStyles {
                background: colors.element_background,
                border: colors.border,
            },
            ButtonStyle::Ghost | ButtonStyle::Transparent => ButtonLikeStyles {
                background: transparent_black(),
                border: transparent_black(),
            },
        }
    }

    pub(super) fn hovered(self, cx: &App) -> ButtonLikeStyles {
        let colors = cx.theme().colors();
        match self {
            ButtonStyle::Filled => ButtonLikeStyles {
                background: colors.accent.fade(Opacity::Hover),
                border: transparent_black(),
            },
            // Tinted backgrounds are alpha-blended from the status foreground
            // color; hover bumps the alpha to give feedback without an extra
            // darken pass.
            ButtonStyle::Tinted(level) => tint_styles(level, Opacity::Subtle, Opacity::Soft, cx),
            ButtonStyle::Outlined => ButtonLikeStyles {
                background: colors.element_hover,
                border: colors.border,
            },
            ButtonStyle::OutlinedGhost => ButtonLikeStyles {
                background: colors.ghost_element_hover,
                border: colors.border_variant,
            },
            ButtonStyle::Subtle => ButtonLikeStyles {
                background: colors.element_hover,
                border: colors.border,
            },
            ButtonStyle::Ghost => ButtonLikeStyles {
                background: colors.element_hover,
                border: transparent_black(),
            },
            ButtonStyle::Transparent => ButtonLikeStyles {
                background: transparent_black(),
                border: transparent_black(),
            },
        }
    }

    pub(super) fn active(self, cx: &App) -> ButtonLikeStyles {
        let colors = cx.theme().colors();
        match self {
            ButtonStyle::Filled => ButtonLikeStyles {
                background: colors.accent.fade(Opacity::Soft),
                border: transparent_black(),
            },
            ButtonStyle::Tinted(level) => tint_styles(level, Opacity::Muted, Opacity::Soft, cx),
            ButtonStyle::Outlined => ButtonLikeStyles {
                background: colors.element_active,
                border: colors.border,
            },
            ButtonStyle::OutlinedGhost => ButtonLikeStyles {
                background: transparent_black(),
                border: colors.border_variant,
            },
            ButtonStyle::Subtle => ButtonLikeStyles {
                background: colors.element_active,
                border: colors.border,
            },
            ButtonStyle::Ghost => ButtonLikeStyles {
                background: colors.element_hover,
                border: transparent_black(),
            },
            ButtonStyle::Transparent => ButtonLikeStyles {
                background: transparent_black(),
                border: transparent_black(),
            },
        }
    }

    pub(super) fn disabled_styles(self, cx: &App) -> ButtonLikeStyles {
        let colors = cx.theme().colors();
        match self {
            ButtonStyle::Filled => ButtonLikeStyles {
                background: colors.element_disabled,
                border: transparent_black(),
            },
            ButtonStyle::Subtle | ButtonStyle::Tinted(_) => ButtonLikeStyles {
                background: colors.element_disabled,
                border: colors.border_disabled,
            },
            ButtonStyle::Outlined => ButtonLikeStyles {
                background: transparent_black(),
                border: colors.border,
            },
            ButtonStyle::OutlinedGhost => ButtonLikeStyles {
                background: transparent_black(),
                border: colors.border_disabled,
            },
            ButtonStyle::Ghost | ButtonStyle::Transparent => ButtonLikeStyles {
                background: transparent_black(),
                border: transparent_black(),
            },
        }
    }

    /// Whether this style ever paints a visible border.
    pub(super) fn is_outlined(self) -> bool {
        matches!(
            self,
            ButtonStyle::Outlined
                | ButtonStyle::OutlinedGhost
                | ButtonStyle::Subtle
                | ButtonStyle::Tinted(_)
        )
    }

    /// Override for the label / icon color when the button's chrome demands a
    /// non-default foreground: on the `Filled` accent the label is base00.
    pub(super) fn label_color_override(self, cx: &App) -> Option<crate::theme::Color> {
        match self {
            ButtonStyle::Filled => {
                Some(crate::theme::Color::Custom(cx.theme().colors().background))
            }
            _ => None,
        }
    }
}

/// Container of a joined group (segmented toggle, split button); its inner buttons go transparent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupStyle {
    Transparent,
    Filled,
    Outlined,
}

/// The bare close X of a banner or a tab: no box at rest, a ghost tint on hover.
pub fn close_button(id: impl Into<ElementId>) -> ButtonLike {
    ButtonLike::new(id)
        .style(ButtonStyle::Ghost)
        .aria_label("Close")
        .child(
            Icon::new(IconName::Close)
                .size(IconSize::XSmall)
                .color(Color::Muted),
        )
}

/// Button height presets.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    Compact,
    #[default]
    Default,
    Large,
}

/// The one size table for text and icon buttons.
impl ButtonSize {
    pub fn height(self) -> Pixels {
        match self {
            Self::Compact => dimension(|s| s.control_small),
            Self::Default => dimension(|s| s.control_medium),
            Self::Large => dimension(|s| s.control_xlarge),
        }
    }

    pub fn radius(self) -> Pixels {
        match self {
            Self::Compact => Radius::Small.pixels(),
            Self::Default => Radius::Large.pixels(),
            Self::Large => Radius::XLarge.pixels(),
        }
    }

    pub fn padding_x(self) -> Pixels {
        match self {
            Self::Compact => Spacing::Medium.pixels(),
            Self::Default => Spacing::Large.pixels(),
            Self::Large => Spacing::XLarge.pixels(),
        }
    }

    pub fn text_role(self) -> TextRole {
        match self {
            Self::Compact => TextRole::Tag,
            Self::Default | Self::Large => TextRole::Action,
        }
    }

    /// Glyph beside a label; an icon-only button fills its square with a bigger one at `Large`.
    pub fn icon_size(self, icon_only: bool) -> IconSize {
        match self {
            Self::Compact => IconSize::XSmall,
            Self::Large if icon_only => IconSize::Large,
            Self::Default | Self::Large => IconSize::Medium,
        }
    }
}

/// Per-corner rounding control for buttons in segmented groups.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct ButtonLikeRounding {
    pub top_left: bool,
    pub top_right: bool,
    pub bottom_right: bool,
    pub bottom_left: bool,
}

impl ButtonLikeRounding {
    pub(crate) const ALL: Self = Self {
        top_left: true,
        top_right: true,
        bottom_right: true,
        bottom_left: true,
    };
}

/// Shared chrome behind every button. See the module docs.
#[derive(IntoElement)]
#[must_use = "ButtonLike does nothing unless rendered"]
pub struct ButtonLike {
    pub(super) base: Div,
    pub(super) id: ElementId,
    pub(super) style: ButtonStyle,
    pub(super) size: ButtonSize,
    pub(super) disabled: bool,
    pub(super) selected: bool,
    pub(super) selected_style: Option<ButtonStyle>,
    pub(super) label: Option<SharedString>,
    pub(super) no_focus: bool,
    pub(super) cursor_style: CursorStyle,
    pub(super) tooltip: Option<TooltipBuilder>,
    pub(super) on_click: Option<ClickHandler>,
    pub(super) on_aux_click: Option<ClickHandler>,
    pub(super) children: SmallVec<[AnyElement; 2]>,
    pub(super) horizontal_padding: Option<Pixels>,
    pub(super) vertical_padding: Option<Pixels>,
    pub(super) rounding: Option<ButtonLikeRounding>,
    pub(super) radius: Option<Pixels>,
    pub(super) height: Option<Pixels>,
    pub(super) width: Option<DefiniteLength>,
}

impl ButtonLike {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            base: div(),
            id: id.into(),
            style: ButtonStyle::default(),
            size: ButtonSize::default(),
            disabled: false,
            selected: false,
            selected_style: None,
            label: None,
            no_focus: false,
            cursor_style: CursorStyle::PointingHand,
            tooltip: None,
            on_click: None,
            on_aux_click: None,
            children: SmallVec::new(),
            horizontal_padding: None,
            vertical_padding: None,
            rounding: Some(ButtonLikeRounding::ALL),
            radius: None,
            height: None,
            width: None,
        }
    }

    /// Set per-corner rounding. `None` means no rounding at all.
    pub(crate) fn rounding(mut self, rounding: impl Into<Option<ButtonLikeRounding>>) -> Self {
        self.rounding = rounding.into();
        self
    }

    /// For a window with no keyboard. gpui shows no press on what is around a
    /// button that can take the focus.
    pub fn no_focus(mut self) -> Self {
        self.no_focus = true;
        self
    }

    /// Handle the non-primary mouse buttons - right and middle - in one callback.
    pub fn on_aux_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_aux_click = Some(Rc::new(handler));
        self
    }

    /// Set a fixed width for this button.
    pub fn width(mut self, width: impl Into<DefiniteLength>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Set the button to fill its parent width.
    pub fn full_width(mut self) -> Self {
        self.width = Some(relative(1.));
        self
    }

    /// Grow past `width` for longer content (a page number).
    pub fn min_width(mut self, width: Pixels) -> Self {
        self.base = self.base.min_w(width).justify_center();
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = Some(radius);
        self
    }

    pub fn height(mut self, height: Pixels) -> Self {
        self.height = Some(height);
        self
    }

    /// Set the inner padding (horizontal, vertical) of this button.
    pub fn padding(mut self, horizontal: Pixels, vertical: Pixels) -> Self {
        self.horizontal_padding = Some(horizontal);
        self.vertical_padding = Some(vertical);
        self
    }
}

impl ParentElement for ButtonLike {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Disableable for ButtonLike {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Toggleable for ButtonLike {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.selected = state.into().selected();
        self
    }
}

impl SelectableButton for ButtonLike {
    fn selected_style(mut self, style: ButtonStyle) -> Self {
        self.selected_style = Some(style);
        self
    }
}

impl Clickable for ButtonLike {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    fn cursor_style(mut self, cursor_style: CursorStyle) -> Self {
        self.cursor_style = cursor_style;
        self
    }
}

impl ButtonCommon for ButtonLike {
    fn id(&self) -> &ElementId {
        &self.id
    }

    fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    fn tooltip(mut self, tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.tooltip = Some(Rc::new(tooltip));
        self
    }

    fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for ButtonLike {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // When `selected` is true but no explicit `selected_style` was set,
        // fall back to a tinted-accent palette so selection is visible even
        // on low-contrast base styles (Subtle, Transparent).
        let style = if self.selected {
            self.selected_style
                .unwrap_or(ButtonStyle::Tinted(Level::Accent))
        } else {
            self.style
        };

        let (rest, hovered) = if self.disabled {
            let disabled = style.disabled_styles(cx);
            (disabled, disabled)
        } else {
            (style.enabled(cx), style.hovered(cx))
        };
        let active = style.active(cx);
        let is_outlined = style.is_outlined();
        let is_disabled = self.disabled;
        let cursor = self.cursor_style;

        let is_control = self.on_click.is_some() || is_disabled;
        let on_click = self.on_click.filter(|_| !is_disabled);
        let no_focus = self.no_focus;
        let selected = self.selected;
        let label = self.label;
        let on_aux_click = self.on_aux_click;
        let tooltip = self.tooltip;
        let children = self.children;
        let horizontal_padding = self.horizontal_padding;
        let vertical_padding = self.vertical_padding;

        let button = self
            .base
            .id(self.id)
            .group(BUTTON_GROUP)
            .h_flex()
            .when_some(self.width, |this, w| this.w(w).justify_center())
            .when_some(self.height, |this, h| this.h(h))
            .map(|this| {
                let r = self.radius.unwrap_or_else(|| Radius::Small.pixels());
                match self.rounding {
                    Some(rounding) => this
                        .when(rounding.top_left, |e| e.rounded_tl(r))
                        .when(rounding.top_right, |e| e.rounded_tr(r))
                        .when(rounding.bottom_right, |e| e.rounded_br(r))
                        .when(rounding.bottom_left, |e| e.rounded_bl(r)),
                    None => this,
                }
            })
            .when_some(horizontal_padding, |this, p| this.px(p))
            .when_some(vertical_padding, |this, p| this.py(p))
            .when(is_outlined, |this| this.border(border_width()))
            .when(!is_disabled, |this| {
                this.cursor(cursor).active(move |s: StyleRefinement| {
                    let s = s.bg(active.background);
                    if is_outlined {
                        s.border_color(active.border)
                    } else {
                        s
                    }
                })
            })
            .when_some(tooltip, |this, builder| {
                this.tooltip(move |window, cx| builder(window, cx))
            })
            .when_some(on_aux_click.filter(|_| !is_disabled), |this, handler| {
                this.on_mouse_down(MouseButton::Right, |_, window, _| window.prevent_default())
                    .on_aux_click(move |event, window, cx| {
                        cx.stop_propagation();
                        handler(event, window, cx)
                    })
            })
            .children(children);
        let button = if !is_control {
            button
        } else if no_focus {
            focus::named(button, Role::Button, label)
        } else {
            focus::control_on(rest.background, button, Role::Button, label, window, cx)
        };
        let button = button
            .when(is_control && selected, |this| {
                this.aria_toggled(Toggled::True)
            })
            .when(is_disabled, |this| this.aria_disabled(true))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            });
        motion::hover(button, window, cx, move |this, t| {
            this.bg(motion::mix(rest.background, hovered.background, t))
                .when(is_outlined, |this| {
                    this.border_color(motion::mix(rest.border, hovered.border, t))
                })
        })
    }
}
