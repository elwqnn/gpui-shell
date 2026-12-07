//! The workbench pages. Each is one view, drawn cached by the root so a
//! frame elsewhere never lays it out again.

use gpui::{Bounds, Hsla, Pixels, Rgba, ScrollHandle, canvas, div, fill, point, size};
use strum::{Display, EnumIter, IntoEnumIterator};

use crate::prelude::*;
use crate::registry::{STORIES, StoryCategory};

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, Display)]
pub enum Page {
    Foundations,
    Controls,
    #[strum(serialize = "Lists and menus")]
    Lists,
    #[strum(serialize = "Feedback and overlays")]
    Feedback,
    #[strum(serialize = "Shell surfaces")]
    Shell,
}

impl Page {
    /// `WORKBENCH_PAGE`: the variant name or its title, any case.
    pub fn named(name: &str) -> Option<Self> {
        Self::iter().find(|page| {
            format!("{page:?}").eq_ignore_ascii_case(name)
                || page.to_string().eq_ignore_ascii_case(name)
        })
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyView {
        let stories: &[&str] = match self {
            Self::Foundations => return cx.new(|_| Foundations::default()).into(),
            Self::Shell => return cx.new(|cx| ShellPage::new(window, cx)).into(),
            Self::Controls => &[
                "Label",
                "Headline",
                "HighlightedLabel",
                "Icon",
                "DecoratedIcon",
                "Avatar",
                "Button",
                "IconButton",
                "ButtonLink",
                "SplitButton",
                "CopyButton",
                "ToggleButtonGroup",
                "Checkbox",
                "Radio",
                "Slider",
                "Stepper",
                "Switch",
                "TextField",
                "Disclosure",
                "Chip",
                "Indicator",
            ],
            Self::Lists => &[
                "List",
                "VirtualList",
                "VariableList",
                "TreeView",
                "DescriptionList",
                "KeyBinding",
                "KeybindingHint",
                "Menu",
                "DropdownMenu",
                "Tab",
                "Breadcrumb",
                "Pagination",
                "Accordion",
            ],
            Self::Feedback => &[
                "Banner",
                "Toast",
                "Callout",
                "Progress",
                "Spinner",
                "Skeleton",
                "Tooltip",
                "HoverCard",
                "Popover",
                "Modal",
                "Sheet",
                "Divider",
                "GradientFade",
                "Squircle",
            ],
        };
        let stories = stories
            .iter()
            .map(|name| {
                let entry = STORIES
                    .iter()
                    .find(|story| story.name == *name)
                    .unwrap_or_else(|| panic!("no story named {name}"));
                (entry.name, (entry.build)(window, cx))
            })
            .collect();
        cx.new(|_| StoryPage {
            stories,
            scroll: scrolled(),
        })
        .into()
    }
}

/// `WORKBENCH_SCROLL=600` starts a page scrolled down, for a capture of
/// what sits below the fold (contrast, roles, icons).
fn scrolled() -> ScrollHandle {
    let scroll = ScrollHandle::new();
    if let Some(offset) = std::env::var("WORKBENCH_SCROLL")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite())
    {
        scroll.set_offset(point(px(0.), px(-offset)));
    }
    scroll
}

fn section(title: impl Into<SharedString>) -> impl IntoElement {
    v_flex()
        .gap(Spacing::XSmall.pixels())
        .child(Headline::new(title).size(HeadlineSize::Small))
        .child(Divider::horizontal())
}

fn page_scroll(id: &'static str, scroll: &ScrollHandle) -> gpui::Stateful<gpui::Div> {
    v_flex()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .p(Spacing::XXLarge.pixels())
        .gap(Spacing::XXLarge.pixels())
}

struct StoryPage {
    stories: Vec<(&'static str, AnyView)>,
    scroll: ScrollHandle,
}

impl Render for StoryPage {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        page_scroll("story-page", &self.scroll).children(self.stories.iter().map(|(name, view)| {
            v_flex()
                .gap(Spacing::Large.pixels())
                .child(section(*name))
                .child(view.clone())
        }))
    }
}

/// The shell states, one at a time: each is a whole surface.
struct ShellPage {
    entries: Vec<usize>,
    selected: usize,
    view: AnyView,
    scroll: ScrollHandle,
}

const SHELL: [StoryCategory; 11] = [
    StoryCategory::Patterns,
    StoryCategory::Bar,
    StoryCategory::Launcher,
    StoryCategory::ControlCenter,
    StoryCategory::Notifications,
    StoryCategory::Dock,
    StoryCategory::Osd,
    StoryCategory::MediaPanel,
    StoryCategory::TrayMenu,
    StoryCategory::ScreenFrame,
    StoryCategory::ShellParts,
];

impl ShellPage {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        let entries: Vec<usize> = SHELL
            .iter()
            .flat_map(|category| {
                STORIES
                    .iter()
                    .enumerate()
                    .filter(move |(_, story)| story.category == *category)
                    .map(|(i, _)| i)
            })
            .collect();
        // `WORKBENCH_STATE`: a story name, e.g. "Bar · Top · default".
        let selected = std::env::var("WORKBENCH_STATE")
            .ok()
            .and_then(|name| {
                entries
                    .iter()
                    .position(|&i| STORIES[i].name.eq_ignore_ascii_case(&name))
            })
            .unwrap_or(0);
        Self {
            view: (STORIES[entries[selected]].build)(window, cx),
            entries,
            selected,
            scroll: ScrollHandle::new(),
        }
    }
}

impl Render for ShellPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();
        let surface = &cx.theme().tokens().surface;
        let translucent = surface.opacity < 1.
            || [
                surface.bar,
                surface.launcher,
                surface.panel,
                surface.osd,
                surface.notification,
                surface.dock,
                surface.frame,
            ]
            .iter()
            .any(|o| o.is_some_and(|o| o < 1.));
        let weak = cx.entity().downgrade();
        h_flex()
            .size_full()
            .child(
                v_flex()
                    .id("shell-states")
                    .w(px(220.))
                    .h_full()
                    .flex_none()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(Spacing::Medium.pixels())
                    .border_r_1()
                    .border_color(colors.border_variant)
                    .children(self.entries.iter().enumerate().map(|(pos, &i)| {
                        let weak = weak.clone();
                        ListItem::new(SharedString::from(format!("state-{pos}")))
                            .child(Label::new(STORIES[i].name).size(TextSize::Small))
                            .toggle_state(pos == self.selected)
                            .inset(true)
                            .spacing(ListItemSpacing::Dense)
                            .on_click(move |_, window, cx| {
                                weak.update(cx, |this, cx| {
                                    this.selected = pos;
                                    this.view = (STORIES[i].build)(window, cx);
                                    cx.notify();
                                })
                                .ok();
                            })
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .children(translucent.then(|| crate::layout::backdrop(cx)))
                    .child(
                        v_flex()
                            .id("shell-state")
                            .size_full()
                            // A launcher wider than the pane scrolls rather than clips.
                            .overflow_scroll()
                            .p(Spacing::XXLarge.pixels())
                            .gap(Spacing::Large.pixels())
                            .child(section(STORIES[self.entries[self.selected]].name))
                            .child(self.view.clone()),
                    ),
            )
    }
}

/// The scales, type, icons, palette and contrast, read straight from the
/// live tokens.
struct Foundations {
    scroll: ScrollHandle,
}

impl Default for Foundations {
    fn default() -> Self {
        Self { scroll: scrolled() }
    }
}

fn caption(text: impl Into<SharedString>) -> Label {
    Label::new(text).size(TextSize::XSmall).color(Color::Muted)
}

fn hex(color: Hsla) -> String {
    let c = Rgba::from(color);
    let byte = |v: f32| (v * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b))
}

impl Render for Foundations {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let colors = *theme.colors();
        let tokens = theme.tokens().clone();
        let unit = tokens.grid.unit;
        let base = f32::from(theme.font_size());
        let palette = theme.palette;

        page_scroll("foundations", &self.scroll)
            .child(
                v_flex()
                    .gap(Spacing::Large.pixels())
                    .child(section(format!("Grid · {unit} px unit")))
                    .child(grid_card(unit, colors)),
            )
            .child(
                v_flex()
                    .gap(Spacing::Large.pixels())
                    .child(section("Spacing"))
                    .children(Spacing::iter().map(|step| {
                        h_flex()
                            .gap(Spacing::Large.pixels())
                            .child(div().w(px(200.)).child(caption(format!(
                                "{step:?} · {}u · {} px",
                                step.units(&tokens),
                                step.value()
                            ))))
                            .child(div().w(step.pixels()).h(px(12.)).bg(colors.accent))
                    })),
            )
            .child(
                v_flex()
                    .gap(Spacing::Large.pixels())
                    .child(section(format!("Radius · scale {}", tokens.radius.scale)))
                    .child(h_flex().flex_wrap().gap(Spacing::XLarge.pixels()).children(
                        Radius::iter().map(|radius| {
                            v_flex()
                                .gap(Spacing::XSmall.pixels())
                                .items_center()
                                .child(
                                    div()
                                        .size(px(56.))
                                        .rounded(radius.pixels())
                                        .border_2()
                                        .border_color(colors.accent)
                                        .bg(colors.element_background),
                                )
                                .child(caption(format!("{radius:?}")))
                                .child(caption(format!("{} px", radius.value().min(999.))))
                        }),
                    )),
            )
            .child(
                v_flex()
                    .gap(Spacing::Large.pixels())
                    .child(section("Sizes · controls"))
                    .child(
                        h_flex().gap(Spacing::XLarge.pixels()).items_end().children(
                            [
                                ("control_xsmall", tokens.size.control_xsmall),
                                ("control_small", tokens.size.control_small),
                                ("control_medium", tokens.size.control_medium),
                                ("control_large", tokens.size.control_large),
                                ("control_xlarge", tokens.size.control_xlarge),
                                ("dot", tokens.size.dot),
                                ("slider_thumb", tokens.size.slider_thumb),
                            ]
                            .map(|(name, units)| {
                                v_flex()
                                    .gap(Spacing::XSmall.pixels())
                                    .items_center()
                                    .child(
                                        div()
                                            .size(px(units * unit))
                                            .rounded(Radius::XSmall.pixels())
                                            .bg(colors.accent),
                                    )
                                    .child(caption(name))
                                    .child(caption(format!("{units}u · {} px", units * unit)))
                            }),
                        ),
                    ),
            )
            .child(
                v_flex()
                    .gap(Spacing::Large.pixels())
                    .child(section(format!("Text sizes · base {base} px")))
                    .children(TextSize::iter().map(|step| {
                        h_flex()
                            .gap(Spacing::Large.pixels())
                            .items_baseline()
                            .child(div().w(px(200.)).child(caption(format!(
                                "{step:?} · ×{} · {:.1} px",
                                step.ratio_in(&tokens),
                                base * step.ratio_in(&tokens)
                            ))))
                            .child(Label::new("The quick brown fox").size(step))
                    })),
            )
            .child(
                v_flex()
                    .gap(Spacing::Medium.pixels())
                    .child(section("Text roles"))
                    .children(TextRole::iter().map(|role| {
                        let spec = role.spec(&tokens);
                        let line = if spec.line_height > 0. {
                            format!("{:.1}", spec.line_height * base)
                        } else {
                            "auto".into()
                        };
                        h_flex()
                            .gap(Spacing::Large.pixels())
                            .items_center()
                            .child(div().w(px(200.)).child(caption(format!(
                                "{role:?} · {:.1}/{line} px · {:?}",
                                spec.size * base,
                                spec.weight
                            ))))
                            .child(
                                div()
                                    .text_role(role)
                                    .bg(colors.ghost_element_hover)
                                    .child("Wi-Fi 12:45 0123"),
                            )
                    })),
            )
            .child(
                v_flex()
                    .gap(Spacing::Large.pixels())
                    .child(section("Icons"))
                    .children(
                        IconSize::iter()
                            .filter(|s| *s != IconSize::Fill)
                            .map(|step| {
                                h_flex()
                                    .gap(Spacing::Large.pixels())
                                    .items_center()
                                    .child(
                                        div().w(px(200.)).child(caption(format!(
                                            "{step:?} · {} px",
                                            step.value()
                                        ))),
                                    )
                                    .children(
                                        [
                                            IconName::Home,
                                            IconName::Wifi,
                                            IconName::Bell,
                                            IconName::Settings,
                                            IconName::MagnifyingGlass,
                                        ]
                                        .map(|icon| Icon::new(icon).size(step)),
                                    )
                            }),
                    ),
            )
            .child(
                v_flex()
                    .gap(Spacing::Large.pixels())
                    .child(section(format!("Base16 · {}", theme.name)))
                    .child(h_flex().flex_wrap().gap(Spacing::Medium.pixels()).children(
                        Slot::iter().map(|slot| {
                            let color = palette.slot(slot);
                            v_flex()
                                .gap(Spacing::XXSmall.pixels())
                                .child(
                                    div()
                                        .w(px(72.))
                                        .h(px(40.))
                                        .rounded(Radius::Small.pixels())
                                        .border_1()
                                        .border_color(colors.border)
                                        .bg(color),
                                )
                                .child(caption(format!("{slot:?}").to_lowercase()))
                                .child(caption(hex(color)))
                        }),
                    )),
            )
            .child(contrast_table(&colors, &tokens))
    }
}

/// A card of controls under a line every grid unit.
fn grid_card(unit: f32, colors: ThemeColors) -> impl IntoElement {
    let line = colors.accent.opacity(0.25);
    div()
        .relative()
        .w(px(480.))
        .h(px(unit * 24.))
        .border_1()
        .border_color(colors.border_variant)
        .child(
            h_flex()
                .p(grid(4.))
                .gap(grid(2.))
                .items_center()
                .child(Button::new("grid-button", "Button").style(ButtonStyle::Filled))
                .child(IconButton::new("grid-icon", IconName::Settings))
                .child(Switch::new("grid-switch", ToggleState::Selected))
                .child(Checkbox::new("grid-check", ToggleState::Selected))
                .child(Label::new("Label")),
        )
        .child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, _, window, _| {
                    let step = px(unit.max(1.));
                    let mut x = bounds.left();
                    while x <= bounds.right() {
                        let line_bounds =
                            Bounds::new(point(x, bounds.top()), size(px(1.), bounds.size.height));
                        window.paint_quad(fill(line_bounds, line));
                        x += step;
                    }
                    let mut y = bounds.top();
                    while y <= bounds.bottom() {
                        let line_bounds =
                            Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(1.)));
                        window.paint_quad(fill(line_bounds, line));
                        y += step;
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
}

/// One ratio cell: `fg` on `bg`, edged in error under `min`.
fn ratio_cell(fg: Hsla, bg: Hsla, min: f32, colors: &ThemeColors) -> impl IntoElement {
    let ratio = contrast_ratio(fg, bg);
    let low = ratio < min;
    h_flex()
        .w(px(96.))
        .h(px(32.))
        .px(Spacing::Medium.pixels())
        .gap(Spacing::XSmall.pixels())
        .bg(bg)
        .border_1()
        .border_color(if low {
            colors.status.error
        } else {
            colors.border_variant
        })
        .child(div().text_color(fg).child("Aa"))
        .child(
            div()
                .text_xs()
                .text_color(if low { colors.status.error } else { fg })
                .child(format!("{ratio:.1}{}", if low { " !" } else { "" })),
        )
}

fn header_row(labels: impl IntoIterator<Item = impl Into<SharedString>>) -> impl IntoElement {
    h_flex().child(div().w(px(110.))).children(
        labels
            .into_iter()
            .map(|label| div().w(px(96.)).child(caption(label))),
    )
}

/// Every text and icon colour on every state fill, then each status colour on
/// the background, the surface and its own fill, with its border beside; the
/// pairs under `state.min_*_contrast` are marked.
fn contrast_table(colors: &ThemeColors, tokens: &Tokens) -> impl IntoElement {
    let backgrounds = state_backgrounds(colors);
    // Each translucent fill comes twice, over the background then the surface.
    let mut seen = Vec::new();
    let labels: Vec<String> = backgrounds
        .iter()
        .map(|(name, _)| {
            let again = seen.contains(name);
            seen.push(*name);
            match (*name, again) {
                ("background" | "surface", _) => name.to_string(),
                (_, false) => format!("{name} / bg"),
                (_, true) => format!("{name} / surface"),
            }
        })
        .collect();
    let (text_min, icon_min) = (
        tokens.state.min_text_contrast,
        tokens.state.min_icon_contrast,
    );
    let pairs = [
        ("text", colors.text, text_min),
        ("text_muted", colors.text_muted, text_min),
        ("text_accent", colors.text_accent, text_min),
        ("icon", colors.icon, icon_min),
        ("icon_muted", colors.icon_muted, icon_min),
        ("icon_accent", colors.icon_accent, icon_min),
    ];
    let status = &colors.status;
    let statuses = [
        (
            "error",
            status.error,
            status.error_background,
            status.error_border,
        ),
        (
            "warning",
            status.warning,
            status.warning_background,
            status.warning_border,
        ),
        (
            "success",
            status.success,
            status.success_background,
            status.success_border,
        ),
        (
            "info",
            status.info,
            status.info_background,
            status.info_border,
        ),
    ];
    let (bg, surface) = (colors.background, colors.surface_background);
    v_flex()
        .gap(Spacing::Medium.pixels())
        .child(section(format!(
            "Contrast · text ≥ {text_min}, icons and borders ≥ {icon_min}"
        )))
        .child(header_row(labels))
        .children(pairs.map(|(name, fg, min)| {
            h_flex()
                .child(div().w(px(110.)).child(caption(name)))
                .children(
                    backgrounds
                        .iter()
                        .map(|(_, on)| ratio_cell(fg, *on, min, colors)),
                )
        }))
        .child(header_row([
            "background",
            "surface",
            "own fill / bg",
            "border / bg",
        ]))
        .children(statuses.map(|(name, fg, fill, border)| {
            h_flex()
                .child(div().w(px(110.)).child(caption(name)))
                .child(ratio_cell(fg, bg, text_min, colors))
                .child(ratio_cell(fg, surface, text_min, colors))
                .child(ratio_cell(fg, composite(fill, bg), text_min, colors))
                .child(ratio_cell(border, bg, icon_min, colors))
        }))
}
