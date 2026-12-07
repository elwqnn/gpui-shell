//! The side panel: every token, by family, edited live through `Theme::set`.

use gpui::{Entity, ScrollHandle, div};
use strum::IntoEnumIterator;

use crate::prelude::*;
use crate::schemes::schemes;

use super::export;
use crate::stories::bar_states;
use ui::patterns::BarSpec;

struct Row {
    key: String,
    range: Option<(f32, f32)>,
    value: Leaf,
    default: Leaf,
}

/// The live leaves beside their defaults.
fn rows(cx: &App) -> Vec<Row> {
    let mut defaults = Vec::new();
    Tokens::default().visit(|_, _, leaf| {
        defaults.push(leaf);
        None
    });
    let mut rows = Vec::new();
    cx.theme().tokens().clone().visit(|key, range, value| {
        rows.push(Row {
            key: key.to_string(),
            range,
            value,
            default: defaults[rows.len()],
        });
        None
    });
    rows
}

/// Installs `file` as the theme's `[tokens]`.
pub fn set_file(file: TokensPartial, cx: &mut App) {
    let mut theme = cx.theme().clone();
    for clamped in theme.set_token_file(file) {
        eprintln!("workbench: {clamped}");
    }
    Theme::set(theme, cx);
}

/// The bar half of a profile, as `;cfg` applies it to the stock config.
fn profile_bar(profile: &Profile) -> BarSpec {
    let mut spec = BarSpec::default();
    spec.apply(&profile.bar);
    spec
}

/// Both halves of a profile: its tokens and its bar keys.
pub fn set_profile(profile: &Profile, cx: &mut App) {
    set_file((profile.tokens)().fill(), cx);
    bar_states::set_spec(profile_bar(profile), cx);
}

pub fn set(key: &str, leaf: Leaf, cx: &mut App) {
    let mut tokens = cx.theme().tokens().clone();
    tokens.visit(|k, _, _| (k == key).then_some(leaf));
    set_file(tokens.to_partial(), cx);
}

/// `value` as the leaf at `key`, as `WORKBENCH_SET` writes it.
pub fn parse(key: &str, value: &str, cx: &App) -> Option<Leaf> {
    let current = rows(cx).into_iter().find(|row| row.key == key)?.value;
    match current {
        Leaf::Number(_) => value.parse().ok().map(Leaf::Number),
        Leaf::Optional(_) if value == "none" => Some(Leaf::Optional(None)),
        Leaf::Optional(_) => value.parse().ok().map(|v| Leaf::Optional(Some(v))),
        Leaf::Bool(_) => value.parse().ok().map(Leaf::Bool),
        Leaf::Slot(_) => value.parse().ok().map(Leaf::Slot),
        Leaf::Weight(_) => value.parse().ok().map(Leaf::Weight),
    }
}

/// The value `key` resolves to; an unset override reads what it falls back to.
fn resolved(key: &str, rows: &[Row]) -> f32 {
    match rows.iter().find(|row| row.key == key).map(|row| row.value) {
        Some(Leaf::Number(v) | Leaf::Optional(Some(v))) => v,
        _ => match key {
            "surface.frame" => resolved("surface.bar", rows),
            "size.bar_padding" => resolved("size.bar_island_margin", rows),
            _ if key.starts_with("surface.") => resolved("surface.opacity", rows),
            _ => 0.,
        },
    }
}

/// A compact toggle button, filled while `on`.
pub fn chip(id: impl Into<SharedString>, label: impl Into<SharedString>, on: bool) -> Button {
    Button::new(id.into(), label)
        .size(ButtonSize::Compact)
        .style(if on {
            ButtonStyle::Filled
        } else {
            ButtonStyle::Subtle
        })
        .toggle_state(on)
}

/// Half a grid unit for dimensions, a hundredth for ratios and alphas.
fn step(key: &str) -> f32 {
    let (family, field) = key.split_once('.').unwrap_or((key, ""));
    match family {
        "radius" if field == "scale" => 0.05,
        "grid" | "spacing" | "radius" | "icon" | "size" | "border" => 0.5,
        "text" if field == "base_size" => 0.5,
        "roles" if field.ends_with("line_height") => 0.05,
        "weight" => 50.,
        "state" if field.starts_with("min_") => 0.1,
        "shadow" if !field.ends_with("alpha") => 0.5,
        "motion" if field.ends_with("_ms") => 5.,
        "motion" if field == "stagger_steps" => 1.,
        _ => 0.01,
    }
}

fn decimals(step: f32) -> i32 {
    if step >= 1. {
        0
    } else if step >= 0.1 {
        1
    } else {
        2
    }
}

/// `value` on the step's decimals, so the export reads `0.15`, not `0.15000001`.
fn snap(value: f32, step: f32) -> f32 {
    let scale = 10f32.powi(decimals(step));
    (value * scale).round() / scale
}

pub struct TokenPanel {
    open: Option<String>,
    filter: Entity<TextField>,
    status: Option<SharedString>,
    scroll: ScrollHandle,
}

impl TokenPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        let filter = cx.new(|cx| {
            TextField::new(cx)
                .placeholder("Filter tokens")
                .icon(IconName::MagnifyingGlass)
                .on_change(move |_, _, cx| {
                    weak.update(cx, |_, cx| cx.notify()).ok();
                })
        });
        // `WORKBENCH_FAMILY=size` opens a family.
        let open = std::env::var("WORKBENCH_FAMILY").unwrap_or_else(|_| "grid".into());
        let mut panel = Self {
            open: Some(open),
            filter,
            status: None,
            scroll: ScrollHandle::new(),
        };
        if std::env::var_os("WORKBENCH_EXPORT").is_some() {
            panel.export(cx);
        }
        panel
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        self.status = Some(match export::export(cx) {
            Ok(path) => {
                println!("workbench: exported {}", path.display());
                format!("Exported to {} and the clipboard", path.display()).into()
            }
            Err(err) => format!("Export failed: {err}").into(),
        });
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let current = theme.name.clone();
        let bar = bar_states::spec(cx);
        let changed = *theme.tokens() != Tokens::default() || bar != BarSpec::default();
        let weak = cx.entity().downgrade();

        v_flex()
            .gap(Spacing::Medium.pixels())
            .p(Spacing::Large.pixels())
            .border_b_1()
            .border_color(cx.theme().colors().border_variant)
            .child(caption("Scheme"))
            .child(h_flex().flex_wrap().gap(Spacing::XSmall.pixels()).children(
                schemes().iter().map(|scheme| {
                    let (name, palette) = (scheme.name.clone(), scheme.palette);
                    chip(
                        format!("scheme-{name}"),
                        name.clone(),
                        scheme.name == current,
                    )
                    .on_click(move |_, _, cx| {
                        let mut theme = cx.theme().clone();
                        theme.set_palette(name.clone(), palette);
                        Theme::set(theme, cx);
                    })
                }),
            ))
            .child(caption("Profile"))
            .child(h_flex().flex_wrap().gap(Spacing::XSmall.pixels()).children(
                profiles().iter().map(|profile| {
                    chip(
                        format!("profile-{}", profile.name),
                        profile.name,
                        *theme.tokens() == (profile.tokens)() && bar == profile_bar(profile),
                    )
                    .on_click(move |_, _, cx| set_profile(profile, cx))
                }),
            ))
            .child(
                h_flex()
                    .gap(Spacing::XSmall.pixels())
                    .child(
                        Button::new("reset-all", "Reset all")
                            .size(ButtonSize::Compact)
                            .disabled(!changed)
                            .on_click(|_, _, cx| {
                                set_file(TokensPartial::default(), cx);
                                bar_states::set_spec(BarSpec::default(), cx);
                            }),
                    )
                    .child(
                        Button::new("export", "Export")
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Filled)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |this, cx| this.export(cx)).ok();
                            }),
                    ),
            )
            .child(caption(self.status.clone().unwrap_or_else(|| {
                export::path()
                    .map(|path| format!("Export writes {}", path.display()))
                    .unwrap_or_else(|| "Export needs an absolute HOME".into())
                    .into()
            })))
            .child(self.filter.clone())
    }
}

fn caption(text: impl Into<SharedString>) -> Label {
    Label::new(text).size(TextSize::XSmall).color(Color::Muted)
}

impl Render for TokenPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let palette = cx.theme().palette;
        let query = self.filter.read(cx).value().trim().to_lowercase();
        let rows = rows(cx);
        let weak = cx.entity().downgrade();

        let mut names: Vec<&str> = Vec::new();
        for row in &rows {
            let family = row.key.split('.').next().unwrap_or_default();
            if names.last() != Some(&family) {
                names.push(family);
            }
        }
        let families = names.into_iter().filter_map(|family| {
            let prefix = format!("{family}.");
            let in_family: Vec<&Row> = rows
                .iter()
                .filter(|row| row.key.starts_with(&prefix))
                .collect();
            let changed = in_family.iter().filter(|r| r.value != r.default).count();
            let open = self.open.as_deref() == Some(family);
            let shown: Vec<&Row> = if query.is_empty() {
                if open { in_family } else { Vec::new() }
            } else {
                in_family
                    .into_iter()
                    .filter(|row| row.key.contains(&query))
                    .collect()
            };
            if !query.is_empty() && shown.is_empty() {
                return None;
            }
            let weak = weak.clone();
            let family_key = family.to_string();
            let title = if changed > 0 {
                format!("{family} · {changed} changed")
            } else {
                family.to_string()
            };
            Some(
                v_flex()
                    .child(
                        ListItem::new(SharedString::from(format!("family-{family}")))
                            .start_slot(
                                Icon::new(if open || !query.is_empty() {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(IconSize::XSmall),
                            )
                            .child(Label::new(title).color(if changed > 0 {
                                Color::Accent
                            } else {
                                Color::Default
                            }))
                            .spacing(ListItemSpacing::Dense)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |this, cx| {
                                    this.open = (this.open.as_ref() != Some(&family_key))
                                        .then(|| family_key.clone());
                                    cx.notify();
                                })
                                .ok();
                            }),
                    )
                    .child(
                        v_flex()
                            .gap(Spacing::Large.pixels())
                            .px(Spacing::Large.pixels())
                            .when(!shown.is_empty(), |this| this.py(Spacing::Medium.pixels()))
                            .children(
                                shown
                                    .into_iter()
                                    .map(|row| row_view(row, &rows, &colors, &palette)),
                            ),
                    ),
            )
        });

        v_flex()
            .size_full()
            .bg(colors.surface_background)
            .border_l_1()
            .border_color(colors.border_variant)
            .child(self.header(cx))
            .child(
                v_flex()
                    .id("token-families")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(Spacing::Medium.pixels())
                    .children(families),
            )
    }
}

fn row_view(
    row: &Row,
    rows: &[Row],
    colors: &ThemeColors,
    palette: &Base16Palette,
) -> impl IntoElement {
    let key: SharedString = row.key.clone().into();
    let name = row.key.split_once('.').map_or(row.key.as_str(), |(_, f)| f);
    let changed = row.value != row.default;
    let default = row.default;
    let reset_key = key.clone();

    let head = h_flex()
        .h(px(20.))
        .justify_between()
        .child(
            h_flex()
                .gap(Spacing::XSmall.pixels())
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .when(changed, |this| this.bg(colors.accent)),
                )
                .child(
                    Label::new(name.to_string())
                        .size(TextSize::Small)
                        .color(if changed {
                            Color::Default
                        } else {
                            Color::Muted
                        }),
                ),
        )
        .when(changed, |this| {
            this.child(
                IconButton::new(
                    SharedString::from(format!("reset-{key}")),
                    IconName::RotateCcw,
                )
                .icon_size(IconSize::XSmall)
                .on_click(move |_, _, cx| set(&reset_key, default, cx)),
            )
        });

    let step = step(&row.key);
    let range = row.range.unwrap_or((0., 1000.));
    // `roles.<role>.line_height` reads 0 as auto: size × `text.auto_line_height`.
    let auto = row.key.strip_suffix(".line_height").map(|role| {
        snap(
            resolved(&format!("{role}.size"), rows) * resolved("text.auto_line_height", rows),
            step,
        )
    });
    let control = match row.value {
        Leaf::Number(v) => number(key, v, range, step, auto, Leaf::Number).into_any_element(),
        Leaf::Optional(v) => {
            let toggle_key = key.clone();
            let fallback = snap(resolved(&row.key, rows), step);
            h_flex()
                .gap(Spacing::Medium.pixels())
                .child(
                    Switch::new(SharedString::from(format!("set-{key}")), v.is_some())
                        .size(SwitchSize::Small)
                        .on_click(move |state, _, cx| {
                            let on = *state == ToggleState::Selected;
                            set(&toggle_key, Leaf::Optional(on.then_some(fallback)), cx);
                        }),
                )
                .child(match v {
                    Some(v) => div()
                        .flex_1()
                        .child(number(key, v, range, step, None, |v| {
                            Leaf::Optional(Some(v))
                        }))
                        .into_any_element(),
                    None => caption("unset, follows its fallback").into_any_element(),
                })
                .into_any_element()
        }
        Leaf::Bool(on) => Switch::new(SharedString::from(format!("bool-{key}")), on)
            .size(SwitchSize::Small)
            .on_click(move |state, _, cx| {
                set(&key, Leaf::Bool(*state == ToggleState::Selected), cx);
            })
            .into_any_element(),
        Leaf::Slot(current) => h_flex()
            .gap(px(3.))
            .children(Slot::iter().map(|slot| {
                let key = key.clone();
                div()
                    .id(SharedString::from(format!("{key}-{slot:?}")))
                    .size(px(16.))
                    .rounded(px(3.))
                    .bg(palette.slot(slot))
                    .map(|this| match slot == current {
                        true => this.border_2().border_color(colors.text),
                        false => this.border_1().border_color(colors.border),
                    })
                    .cursor_pointer()
                    .on_click(move |_, _, cx| set(&key, Leaf::Slot(slot), cx))
            }))
            .child(caption(format!("{current:?}").to_lowercase()))
            .into_any_element(),
        Leaf::Weight(current) => h_flex()
            .gap(Spacing::XXSmall.pixels())
            .children(Weight::iter().map(|weight| {
                let key = key.clone();
                chip(
                    format!("{key}-{weight:?}"),
                    format!("{weight:?}").to_lowercase(),
                    weight == current,
                )
                .on_click(move |_, _, cx| set(&key, Leaf::Weight(weight), cx))
            }))
            .into_any_element(),
    };

    v_flex()
        .gap(Spacing::XXSmall.pixels())
        .child(head)
        .child(control)
}

/// A slider over the token's range with a stepper either side of its value.
/// With `auto`, 0 reads "auto" and stepping up from it lands on `auto`.
fn number(
    key: SharedString,
    value: f32,
    (min, max): (f32, f32),
    step: f32,
    auto: Option<f32>,
    leaf: fn(f32) -> Leaf,
) -> impl IntoElement {
    let precision = decimals(step) as usize;
    let at_auto = auto.filter(|_| value == 0.);
    let nudge = |id: &str, icon: IconName, delta: f32| {
        let key = key.clone();
        let target = match at_auto {
            Some(auto) if delta > 0. => auto,
            _ => value + delta,
        };
        IconButton::new(SharedString::from(format!("{id}-{key}")), icon)
            .icon_size(IconSize::XSmall)
            .on_click(move |_, _, cx| {
                set(&key, leaf(snap(target.clamp(min, max), step)), cx);
            })
    };
    let shown = match at_auto {
        Some(_) => "auto".to_string(),
        None => format!("{value:.precision$}"),
    };
    let slide_key = key.clone();
    h_flex()
        .gap(Spacing::XSmall.pixels())
        .child(
            div().flex_1().child(
                Slider::new(SharedString::from(format!("slider-{key}")), value)
                    .min(min)
                    .max(max)
                    .step(step)
                    .on_change(move |v, _, cx| set(&slide_key, leaf(snap(v, step)), cx)),
            ),
        )
        .child(nudge("dec", IconName::Dash, -step))
        .child(
            div()
                .w(px(52.))
                .text_right()
                .child(Label::new(shown).size(TextSize::Small)),
        )
        .child(nudge("inc", IconName::Plus, step))
}
