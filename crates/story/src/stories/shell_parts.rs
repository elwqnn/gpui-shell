//! Shell parts, one story each, drawn on a panel. Hover is live: point at a part.

use gpui::{AnyElement, Entity, FocusHandle, Focusable, div};
use ui::patterns::bar::sample_chip;
use ui::patterns::{PanelSurface, surface_gap, surface_padding};

use crate::prelude::*;

const DEMO_ICON: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/demo/avatar.jpg");

type Draw = fn(&mut Window, &mut App) -> AnyElement;

pub struct PartStory(Draw);

impl Render for PartStory {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

fn story(cx: &mut App, draw: Draw) -> AnyView {
    cx.new(|_| PartStory(draw)).into()
}

fn stage(width: f32, cx: &App, content: impl IntoElement) -> AnyElement {
    v_flex()
        .w(px(width))
        .p(surface_padding())
        .gap(surface_gap())
        .panel_surface(cx)
        .child(content)
        .into_any_element()
}

fn group(title: &str, examples: Vec<crate::layout::StoryExample>) -> AnyElement {
    example_group(SharedString::from(title.to_string()), examples).into_any_element()
}

fn page(groups: Vec<AnyElement>) -> AnyElement {
    v_flex()
        .gap(Spacing::XLarge.pixels())
        .children(groups)
        .into_any_element()
}

fn value(text: &'static str, color: Color) -> Label {
    Label::new(text).size(TextRole::DataSm).color(color)
}

pub fn list_row(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let row = |id: &'static str| {
            ListItem::new(id)
                .icon(IconName::Headphones)
                .label("WH-1000XM4")
                .sublabel("Connected")
        };
        page(vec![group(
            "shell/list-row",
            vec![
                example(
                    "default",
                    stage(340., cx, row("a").end_slot(value("80%", Color::Muted))),
                )
                .description("Hover for the base02 fill."),
                example(
                    "selected",
                    stage(
                        340.,
                        cx,
                        row("b")
                            .toggle_state(true)
                            .end_slot(value("80%", Color::Default)),
                    ),
                ),
                example(
                    "pressed",
                    stage(
                        340.,
                        cx,
                        row("held")
                            .pressed(true)
                            .end_slot(value("80%", Color::Muted)),
                    ),
                ),
                example(
                    "disabled",
                    stage(
                        340.,
                        cx,
                        row("c")
                            .disabled(true)
                            .end_slot(value("80%", Color::Disabled)),
                    ),
                ),
                example(
                    "one line",
                    stage(
                        340.,
                        cx,
                        ListItem::new("d")
                            .icon(IconName::Mouse)
                            .label("MX Master 3"),
                    ),
                ),
            ],
        )])
    })
}

pub fn menu_row(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let checks = [
            ("none", MenuCheck::None),
            ("check", MenuCheck::Check(ToggleState::Selected)),
            ("radio", MenuCheck::Radio(ToggleState::Selected)),
            ("radio-off", MenuCheck::Radio(ToggleState::Unselected)),
            ("off", MenuCheck::Check(ToggleState::Unselected)),
        ];
        let column = |state: &'static str, selected: bool, disabled: bool| {
            stage(
                260.,
                cx,
                v_flex().children(checks.iter().map(|(name, check)| {
                    MenuRow::new(SharedString::from(format!("{state}-{name}")), "New window")
                        .check(*check)
                        .selected(selected)
                        .disabled(disabled)
                })),
            )
        };
        page(vec![
            group(
                "shell/menu-row (check × state)",
                vec![
                    example(
                        "default · hover · disabled",
                        h_flex()
                            .gap(Spacing::Large.pixels())
                            .child(column("default", false, false))
                            .child(column("hover", true, false))
                            .child(column("disabled", false, true))
                            .into_any_element(),
                    )
                    .description("Check and radio in the accent, radio-off base04, off base03."),
                ],
            ),
            group(
                "Slots",
                vec![example(
                    "icon · submenu · shortcut",
                    stage(
                        260.,
                        cx,
                        v_flex()
                            .child(MenuRow::new("icon", "New window").icon(IconName::Plus))
                            .child(
                                MenuRow::new("submenu", "New window")
                                    .submenu(false)
                                    .selected(true),
                            )
                            .child(
                                MenuRow::new("shortcut", "New window")
                                    .check(MenuCheck::Check(ToggleState::Selected))
                                    .shortcut(KeyBinding::new(["ctrl", "N"])),
                            ),
                    ),
                )],
            ),
        ])
    })
}

pub fn panel_header(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "shell/panel-header",
            vec![
                example(
                    "title and trailing",
                    stage(
                        340.,
                        cx,
                        PanelHeader::new("Bluetooth")
                            .child(IconButton::new("refresh", IconName::Refresh)),
                    ),
                ),
                example(
                    "glyph",
                    stage(
                        340.,
                        cx,
                        PanelHeader::new("Notifications")
                            .glyph(IconName::GlyphRing)
                            .child(IconButton::new("dnd", IconName::BellOff))
                            .child(Button::new("clear", "Clear").style(ButtonStyle::Outlined)),
                    ),
                ),
            ],
        )])
    })
}

pub fn section_label(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "shell/section-label",
            vec![
                example(
                    "with count",
                    stage(340., cx, SectionLabel::new("Networks").count("3")),
                ),
                example("name only", stage(340., cx, SectionLabel::new("Paired"))),
            ],
        )])
    })
}

pub fn icon_button(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let row = |size: ButtonSize, name: &str| {
            let id = |suffix: &str| SharedString::from(format!("{name}-{suffix}"));
            h_flex()
                .gap(Spacing::XLarge.pixels())
                .child(IconButton::new(id("sq"), IconName::Close).size(size))
                .child(
                    IconButton::new(id("sq-on"), IconName::Close)
                        .size(size)
                        .toggle_state(true),
                )
                .child(
                    IconButton::new(id("rd"), IconName::Close)
                        .size(size)
                        .round(),
                )
                .child(
                    IconButton::new(id("rd-on"), IconName::Close)
                        .size(size)
                        .round()
                        .toggle_state(true),
                )
        };
        page(vec![group(
            "shell/icon-button (square, active, round, active)",
            vec![
                example(
                    "sm 22 · glyph 14",
                    stage(340., cx, row(ButtonSize::Compact, "sm")),
                )
                .description("Hover for the base02 chip and a base05 icon."),
                example(
                    "md 28 · glyph 16",
                    stage(340., cx, row(ButtonSize::Default, "md")),
                ),
                example(
                    "lg 36 · glyph 18",
                    stage(340., cx, row(ButtonSize::Large, "lg")),
                ),
            ],
        )])
    })
}

pub fn button(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let outlined = |id: &'static str| Button::new(id, "Clear").style(ButtonStyle::Outlined);
        let chips = group(
            "bar/chip",
            vec![example(
                "default · pressed",
                stage(
                    340.,
                    cx,
                    h_flex()
                        .child(sample_chip(false, cx))
                        .child(sample_chip(true, cx)),
                ),
            )],
        );
        page(vec![
            group(
                "shell/button",
                vec![
                    example("default", stage(340., cx, h_flex().child(outlined("a"))))
                        .description("Hover for the base02 fill."),
                    example(
                        "disabled",
                        stage(340., cx, h_flex().child(outlined("b").disabled(true))),
                    ),
                    example(
                        "with icon",
                        stage(340., cx, h_flex().child(outlined("c").icon(IconName::Plus))),
                    ),
                ],
            ),
            chips,
        ])
    })
}

pub fn primary_button(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "inspector/primary-button",
            vec![example(
                "Filled, with the enter mark",
                stage(
                    340.,
                    cx,
                    h_flex().child(
                        Button::new("open", "Open")
                            .style(ButtonStyle::Filled)
                            .end_icon(IconName::CornerDownLeft),
                    ),
                ),
            )],
        )])
    })
}

pub fn toggle_tile(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let tile = |id: &'static str, on: bool, expanded: bool| {
            ToggleTile::new(id, IconName::Wifi, "WiFi")
                .status("Studio 5G")
                .toggle_state(on)
                .expanded(expanded)
        };
        page(vec![group(
            "shell/toggle-tile",
            vec![
                example(
                    "off · off expanded",
                    stage(
                        340.,
                        cx,
                        h_flex()
                            .gap(Spacing::Medium.pixels())
                            .child(tile("a", false, false))
                            .child(tile("b", false, true)),
                    ),
                ),
                example(
                    "on · on expanded",
                    stage(
                        340.,
                        cx,
                        h_flex()
                            .gap(Spacing::Medium.pixels())
                            .child(tile("c", true, false))
                            .child(tile("d", true, true)),
                    ),
                ),
                example(
                    "pressed: off · on",
                    stage(
                        340.,
                        cx,
                        h_flex()
                            .gap(Spacing::Medium.pixels())
                            .child(tile("e", false, false).pressed(true))
                            .child(tile("f", true, false).pressed(true)),
                    ),
                ),
                example(
                    "no chevron zone",
                    stage(
                        340.,
                        cx,
                        h_flex()
                            .gap(Spacing::Medium.pixels())
                            .child(
                                ToggleTile::new("mic", IconName::Mic, "Mic")
                                    .status("On")
                                    .toggle_state(true),
                            )
                            .child(
                                ToggleTile::new("mic-off", IconName::MicOff, "Mic").status("Muted"),
                            ),
                    ),
                ),
            ],
        )])
    })
}

pub fn slider(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let slider = |id: &'static str, icon: IconName, muted: bool| {
            h_flex()
                .gap(Spacing::Medium.pixels())
                .child(
                    IconButton::new(SharedString::from(format!("{id}-mute")), icon)
                        .when(muted, |this| this.icon_color(Color::Muted)),
                )
                .child(
                    Slider::new(id, 60.)
                        .step(1.)
                        .show_value(true)
                        .unit("%")
                        .muted(muted),
                )
        };
        page(vec![group(
            "shell/slider",
            vec![
                example(
                    "default",
                    stage(316., cx, slider("a", IconName::Volume, false)),
                )
                .description("Hover for the thumb and a base05 value."),
                example(
                    "muted",
                    stage(316., cx, slider("b", IconName::VolumeOff, true)),
                ),
                example(
                    "brightness",
                    stage(316., cx, slider("c", IconName::Sun, false)),
                ),
            ],
        )])
    })
}

const TONES: [(&str, Level); 4] = [
    ("accent", Level::Accent),
    ("warning", Level::Warning),
    ("error", Level::Error),
    ("muted", Level::Muted),
];

pub fn track(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "shell/track",
            vec![
                example(
                    "horizontal · 200 × 4",
                    stage(
                        340.,
                        cx,
                        v_flex()
                            .gap(Spacing::Large.pixels())
                            .children(TONES.map(|(_, tone)| {
                                ProgressBar::new(65., 100.).level(tone).length(px(200.))
                            })),
                    ),
                ),
                example(
                    "vertical · 4 × 120",
                    stage(
                        340.,
                        cx,
                        h_flex()
                            .gap(Spacing::XLarge.pixels())
                            .children(TONES.map(|(_, tone)| {
                                ProgressBar::new(65., 100.)
                                    .level(tone)
                                    .vertical()
                                    .length(px(120.))
                            })),
                    ),
                ),
                example(
                    "over 100%",
                    stage(340., cx, ProgressBar::new(120., 100.).length(px(200.))),
                ),
            ],
        )])
    })
}

pub fn meter(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "inspector/meter (ok, warn, high)",
            vec![example(
                "40 × 4",
                stage(
                    340.,
                    cx,
                    h_flex()
                        .gap(Spacing::XXXLarge.pixels())
                        .child(ProgressBar::meter(30., 100., &Thresholds::METER))
                        .child(ProgressBar::meter(60., 100., &Thresholds::METER))
                        .child(ProgressBar::meter(90., 100., &Thresholds::METER)),
                ),
            )],
        )])
    })
}

/// Real bare fields; the plain focus one opens focused, the masked one on a click.
struct TextFieldStory {
    fields: [Entity<TextField>; 6],
    pending_focus: Option<FocusHandle>,
}

impl Render for TextFieldStory {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(handle) = self.pending_focus.take() {
            window.focus(&handle, cx);
        }
        let [plain, typed, typed_error, masked, dots, dots_error] = self.fields.clone();
        let field = |content: Entity<TextField>| {
            InputField::new(content.into_any_element()).icon(IconName::Lock)
        };
        page(vec![
            group(
                "shell/text-field",
                vec![
                    example("default", stage(316., cx, field(plain))),
                    example("focus", stage(316., cx, field(typed).focused(true))),
                    example(
                        "error",
                        stage(
                            316.,
                            cx,
                            v_flex()
                                .gap(Spacing::Medium.pixels())
                                .child(field(typed_error).error(true))
                                .child(Banner::new(Level::Error, "Wrong password").line()),
                        ),
                    ),
                ],
            ),
            group(
                "masked",
                vec![
                    example("default", stage(316., cx, field(masked))),
                    example("focus", stage(316., cx, field(dots).focused(true))),
                    example("error", stage(316., cx, field(dots_error).error(true))),
                ],
            ),
        ])
    }
}

pub fn text_field(_: &mut Window, cx: &mut App) -> AnyView {
    let mut field = |value: &str, masked: bool| {
        cx.new(|cx| {
            let field = TextField::with_value(cx, value)
                .bare()
                .placeholder("Password");
            if masked { field.masked('•') } else { field }
        })
    };
    let fields = [
        field("", false),
        field("Studio 5G", false),
        field("Studio 5G", false),
        field("", true),
        field("hunter22", true),
        field("hunter22", true),
    ];
    let pending_focus = Some(fields[1].focus_handle(cx));
    cx.new(|_| TextFieldStory {
        fields,
        pending_focus,
    })
    .into()
}

pub fn banner(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "shell/banner",
            vec![
                example(
                    "line",
                    stage(
                        316.,
                        cx,
                        Banner::new(Level::Error, "Connection failed").line(),
                    ),
                ),
                example(
                    "banner",
                    stage(316., cx, Banner::new(Level::Error, "Connection failed")),
                ),
            ],
        )])
    })
}

pub fn empty_state(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "shell/empty-state",
            vec![example(
                "with glyph",
                stage(316., cx, EmptyState::new("No notifications")),
            )],
        )])
    })
}

pub fn tooltip(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let chip: AnyView = cx.new(|_| Tooltip::new("Disconnect")).into();
        page(vec![group(
            "shell/tooltip",
            vec![
                example("chip", stage(340., cx, h_flex().child(chip))),
                example(
                    "on hover",
                    stage(
                        340.,
                        cx,
                        h_flex().child(
                            IconButton::new("tip", IconName::Close)
                                .tooltip(Tooltip::text("Disconnect")),
                        ),
                    ),
                ),
            ],
        )])
    })
}

pub fn divider(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "shell/divider",
            vec![
                example("horizontal", stage(316., cx, Divider::horizontal())),
                example(
                    "vertical · 16",
                    stage(
                        316.,
                        cx,
                        h_flex()
                            .gap(Spacing::Medium.pixels())
                            .child(value("EN", Color::Default))
                            .child(Divider::vertical().length(px(16.)))
                            .child(Icon::new(IconName::Wifi).size(IconSize::Medium)),
                    ),
                ),
            ],
        )])
    })
}

pub fn avatar(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let sizes = [
            AvatarSize::XSmall,
            AvatarSize::Small,
            AvatarSize::Medium,
            AvatarSize::Large,
        ];
        let image = std::path::PathBuf::from(DEMO_ICON);
        page(vec![group(
            "shell/avatar (18, 24, 30, 40)",
            vec![
                example(
                    "initials",
                    stage(
                        340.,
                        cx,
                        h_flex()
                            .gap(Spacing::XLarge.pixels())
                            .children(sizes.map(|size| Avatar::new("Spotify").size(size))),
                    ),
                ),
                example(
                    "icon",
                    stage(
                        340.,
                        cx,
                        h_flex()
                            .gap(Spacing::XLarge.pixels())
                            .children(sizes.map(|size| {
                                Avatar::new("Spotify").size(size).image(image.clone())
                            })),
                    ),
                ),
            ],
        )])
    })
}

pub fn keycap(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "inspector/keycap",
            vec![example(
                "words, not symbols",
                stage(
                    340.,
                    cx,
                    h_flex()
                        .gap(Spacing::Large.pixels())
                        .child(KeyBinding::new(["enter"]))
                        .child(KeyBinding::new(["shift enter"]))
                        .child(KeyBinding::new(["tab"]))
                        .child(KeyBinding::new(["esc"])),
                ),
            )],
        )])
    })
}

pub fn tag(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "inspector/tag (neutral, accent, success)",
            vec![example(
                "tones",
                stage(
                    340.,
                    cx,
                    h_flex()
                        .gap(Spacing::XXXLarge.pixels())
                        .child(Chip::new("Active"))
                        .child(Chip::new("Active").level(Level::Accent))
                        .child(Chip::new("Active").level(Level::Success)),
                ),
            )],
        )])
    })
}

pub fn dot(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        page(vec![group(
            "inspector/dot (ok, warn, error, off)",
            vec![example(
                "8 px",
                stage(
                    340.,
                    cx,
                    h_flex().gap(Spacing::XXXLarge.pixels()).children(
                        [
                            Color::Level(Level::Success),
                            Color::Accent,
                            Color::Level(Level::Error),
                            Color::Disabled,
                        ]
                        .map(|color| Indicator::dot().color(color)),
                    ),
                ),
            )],
        )])
    })
}

pub fn glyphs(_: &mut Window, cx: &mut App) -> AnyView {
    story(cx, |_, cx| {
        let row = |size: f32| {
            h_flex().gap(Spacing::Large.pixels()).children(
                [
                    IconName::GlyphCircle,
                    IconName::GlyphSquircle,
                    IconName::GlyphPie,
                    IconName::GlyphSoftCross,
                    IconName::GlyphRing,
                    IconName::GlyphEye,
                    IconName::GlyphArch,
                    IconName::GlyphTarget,
                    IconName::GlyphEllipse,
                    IconName::GlyphRings,
                    IconName::GlyphQuatrefoil,
                ]
                .map(|glyph| {
                    div()
                        .size(px(size))
                        .child(Icon::new(glyph).size(IconSize::Fill))
                }),
            )
        };
        page(vec![
            group(
                "glyph-curved: workspaces 1 to 10, then the quatrefoil logo",
                vec![
                    example("14", stage(400., cx, row(14.))),
                    example("20", stage(400., cx, row(20.))),
                    example("40", stage(640., cx, row(40.))),
                ],
            ),
            group(
                "New lucide icons",
                vec![example(
                    "ban, log_out, leaf, corner_down_left",
                    stage(
                        340.,
                        cx,
                        h_flex().gap(Spacing::Large.pixels()).children(
                            [
                                IconName::Ban,
                                IconName::LogOut,
                                IconName::Leaf,
                                IconName::CornerDownLeft,
                            ]
                            .map(|icon| div().child(Icon::new(icon))),
                        ),
                    ),
                )],
            ),
        ])
    })
}
