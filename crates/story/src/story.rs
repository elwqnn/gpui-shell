//! Story gallery - a per-component showcase browser with sidebar navigation
//! and Base16 scheme switching.
//!
//! This is where the component set gets looked at. The shell itself is a
//! Wayland layer-shell client scattered across a bar, a dock and half a
//! dozen transient popups, which makes "does this widget actually look
//! right under this palette" nearly impossible to answer in situ. The
//! gallery is a plain window that renders every component against the live
//! theme, so palette work and component work can both be seen.
//!
//! Run with: `cargo run -p story`

#![allow(
    clippy::print_stderr,
    clippy::print_stdout,
    clippy::redundant_clone,
    unused_qualifications,
    unreachable_pub
)]

mod assets;
mod layout;
mod prelude;
mod registry;
mod schemes;
mod stories;

use assets::ComposedAssets;

use std::ops::DerefMut;

use gpui::{Bounds, Pixels, TaskExt as _, WindowBounds, WindowOptions, size};
use gpui_platform::application;
use prelude::*;
use registry::{STORIES, StoryCategory, StoryEntry};
use schemes::schemes;
use strum::IntoEnumIterator;

// ---------------------------------------------------------------------------
// Gallery
// ---------------------------------------------------------------------------

struct Gallery {
    selected_index: usize,
    current_view: Option<AnyView>,
    scroll: gpui::ScrollHandle,
    /// `STORY_SCROLL=600`: start the content pane scrolled down, for a
    /// screenshot of an example further down the page.
    scroll_to: Option<Pixels>,
}

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let selected_index = initial_story();
        Self {
            selected_index,
            current_view: Some((STORIES[selected_index].build)(window, cx.deref_mut())),
            scroll: gpui::ScrollHandle::new(),
            scroll_to: std::env::var("STORY_SCROLL")
                .ok()
                .and_then(|v| v.parse().ok())
                .map(px),
        }
    }

    fn select_story(&mut self, index: usize, cx: &mut Context<Self>) {
        if index != self.selected_index && index < STORIES.len() {
            self.selected_index = index;
            self.current_view = None;
            cx.notify();
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Lazily rebuild the story view when the selection changed.
        if self.current_view.is_none() {
            self.current_view = Some((STORIES[self.selected_index].build)(window, cx.deref_mut()));
        }
        let view = self.current_view.clone().unwrap();
        let colors = cx.theme().colors();
        if std::env::var_os("STORY_BARE").is_some() {
            return gpui::div()
                .size_full()
                .ui_font()
                .bg(colors.background)
                .child(view)
                .into_any_element();
        }
        let translucent = cx.theme().opacity() < 1.0;
        let weak = cx.entity().downgrade();
        if let Some(offset) = self.scroll_to {
            // Every frame, since the first layout clamps it to an empty page.
            self.scroll.set_offset(gpui::point(px(0.), -offset));
        }

        h_flex()
            .size_full()
            .ui_font()
            .bg(colors.background)
            // ---- Sidebar ----
            .child(
                v_flex()
                    .w(px(240.0))
                    .h_full()
                    .flex_shrink_0()
                    .border_r_1()
                    .border_color(colors.border)
                    .bg(colors.surface_background)
                    .child(
                        v_flex()
                            .p(Spacing::Medium.pixels())
                            .gap(Spacing::Medium.pixels())
                            .child(Headline::new("gpui-shell components").size(TextSize::Default))
                            .child(self.render_theme_switcher(cx))
                            .child(self.render_shape_controls(cx))
                            .child(Divider::horizontal()),
                    )
                    .child(
                        v_flex()
                            .id("sidebar-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .p(Spacing::Medium.pixels())
                            .pt_0()
                            .gap(Spacing::Medium.pixels())
                            .children(self.render_sidebar_groups(&weak)),
                    ),
            )
            // ---- Content pane ----
            .child(
                gpui::div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .children(translucent.then(|| layout::backdrop(cx)))
                    .child(
                        v_flex()
                            .id("content-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .p(Spacing::XXLarge.pixels())
                            .gap(Spacing::Large.pixels())
                            .child(
                                Headline::new(STORIES[self.selected_index].name)
                                    .size(TextSize::Medium),
                            )
                            .child(Divider::horizontal())
                            .child(view),
                    ),
            )
            .into_any_element()
    }
}

impl Gallery {
    fn render_sidebar_groups(&self, weak: &gpui::WeakEntity<Self>) -> Vec<impl IntoElement> {
        let mut groups = Vec::new();

        for category in StoryCategory::iter() {
            let entries: Vec<(usize, &StoryEntry)> = STORIES
                .iter()
                .enumerate()
                .filter(|(_, s)| s.category == category)
                .collect();

            if entries.is_empty() {
                continue;
            }

            let mut group = v_flex().gap(Spacing::XSmall.pixels()).child(
                Label::new(category.to_string())
                    .size(TextSize::XSmall)
                    .color(Color::Muted),
            );

            for (index, entry) in entries {
                let is_selected = index == self.selected_index;
                let weak = weak.clone();
                group = group.child(
                    ListItem::new(SharedString::from(format!("story-{}", entry.name)))
                        .child(Label::new(entry.name))
                        .toggle_state(is_selected)
                        .inset(true)
                        .spacing(ListItemSpacing::Dense)
                        .on_click(move |_event, _window, cx| {
                            weak.update(cx, |this, cx| {
                                this.select_story(index, cx);
                            })
                            .ok();
                        }),
                );
            }

            groups.push(group);
        }
        groups
    }

    /// Scheme picker. Swaps the Base16 palette in place, which is exactly
    /// what the shell does when the user picks a scheme - so what the
    /// gallery shows is what the bar will show.
    fn render_theme_switcher(&self, cx: &Context<Self>) -> impl IntoElement {
        let current = cx.theme().name.clone();
        let weak = cx.entity().downgrade();

        h_flex()
            .gap(Spacing::XSmall.pixels())
            .flex_wrap()
            .children(schemes().iter().map(move |scheme| {
                let is_current = scheme.name == current;
                let weak = weak.clone();
                let name = scheme.name.clone();
                let palette = scheme.palette;
                Button::new(
                    SharedString::from(format!("theme-{}", scheme.name)),
                    scheme.name.clone(),
                )
                .size(ButtonSize::Compact)
                .style(if is_current {
                    ButtonStyle::Filled
                } else {
                    ButtonStyle::Subtle
                })
                .toggle_state(is_current)
                .on_click(move |_event, _window, cx| {
                    let mut theme = cx.theme().clone();
                    theme.set_palette(name.clone(), palette);
                    Theme::set(theme, cx);
                    weak.update(cx, |_, cx| cx.notify()).ok();
                })
            }))
    }

    /// Radius scale and surface opacity, the two theme knobs that are not
    /// colours. Every pattern and component should survive each stop.
    fn render_shape_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        const SCALES: [f32; 5] = [0.0, 0.5, 1.0, 1.5, 2.0];
        const OPACITIES: [f32; 4] = [1.0, 0.85, 0.7, 0.5];
        let theme = cx.theme();
        let (scale, opacity) = (theme.radius_scale(), theme.opacity());
        let weak = cx.entity().downgrade();

        let row = |label: &'static str, buttons: Vec<Button>| {
            h_flex()
                .gap(Spacing::XSmall.pixels())
                .items_center()
                .child(
                    Label::new(label)
                        .size(TextSize::XSmall)
                        .color(Color::Muted)
                        .into_element(),
                )
                .children(buttons)
        };
        let button =
            |id: String, label: String, current: bool, apply: fn(&mut Theme, f32), value: f32| {
                let weak = weak.clone();
                Button::new(SharedString::from(id), label)
                    .size(ButtonSize::Compact)
                    .style(if current {
                        ButtonStyle::Filled
                    } else {
                        ButtonStyle::Subtle
                    })
                    .toggle_state(current)
                    .on_click(move |_event, _window, cx| {
                        let mut theme = cx.theme().clone();
                        apply(&mut theme, value);
                        Theme::set(theme, cx);
                        weak.update(cx, |_, cx| cx.notify()).ok();
                    })
            };

        v_flex()
            .gap(Spacing::XSmall.pixels())
            .child(row(
                "Radius",
                SCALES
                    .iter()
                    .map(|value| {
                        button(
                            format!("radius-{value}"),
                            format!("{value}"),
                            (scale - value).abs() < f32::EPSILON,
                            Theme::set_radius_scale,
                            *value,
                        )
                    })
                    .collect(),
            ))
            .child(row(
                "Opacity",
                OPACITIES
                    .iter()
                    .map(|value| {
                        button(
                            format!("opacity-{value}"),
                            ui::format::percent(value * 100.),
                            (opacity - value).abs() < f32::EPSILON,
                            Theme::set_opacity,
                            *value,
                        )
                    })
                    .collect(),
            ))
    }
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

/// Startup state from the environment, so a screenshot run needs no clicks:
/// `STORY=Bar STORY_RADIUS_SCALE=0 STORY_OPACITY=0.7 STORY_SCHEME="Gruvbox Dark"`.
fn apply_env(cx: &mut App) {
    let mut theme = cx.theme().clone();
    if let Some(scheme) = std::env::var("STORY_SCHEME").ok().and_then(|name| {
        schemes()
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&name))
    }) {
        theme.set_palette(scheme.name.clone(), scheme.palette);
    }
    if let Some(scale) = std::env::var("STORY_RADIUS_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        theme.set_radius_scale(scale);
    }
    if let Some(opacity) = std::env::var("STORY_OPACITY")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        theme.set_opacity(opacity);
    }
    Theme::set(theme, cx);
}

/// `STORY_SIZE=1100x1150` for a taller window when a story does not fit.
fn window_size() -> gpui::Size<Pixels> {
    std::env::var("STORY_SIZE")
        .ok()
        .and_then(|value| {
            let (w, h) = value.split_once('x')?;
            Some(size(px(w.parse().ok()?), px(h.parse().ok()?)))
        })
        .unwrap_or_else(|| size(px(1100.0), px(760.0)))
}

/// The story `STORY` names, or the first one.
fn initial_story() -> usize {
    std::env::var("STORY")
        .ok()
        .and_then(|name| {
            STORIES
                .iter()
                .position(|story| story.name.eq_ignore_ascii_case(&name))
        })
        .unwrap_or(0)
}

fn main() {
    application()
        .with_assets(ComposedAssets)
        .run(|cx: &mut App| {
            ::assets::Assets
                .load_fonts(cx)
                .expect("the embedded fonts load");
            Theme::init(cx);
            ui::init(cx);
            apply_env(cx);

            let bounds = Bounds::centered(None, window_size(), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    app_id: Some("story".into()),
                    ..Default::default()
                },
                |window, cx| {
                    window.set_rem_size(cx.theme().font_size());
                    cx.new(|cx| Gallery::new(window, cx))
                },
            )
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}

#[cfg(test)]
mod snapshots {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;

    struct Page(AnyView);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .size_full()
                .ui_font()
                .bg(cx.theme().colors().background)
                .child(self.0.clone())
        }
    }

    /// Writes one PNG per story to `$STORY_OUT`; `STORY_SHARD=1/4` takes every
    /// fourth story, from the second one.
    #[test]
    #[ignore = "needs a Vulkan driver, scripts/story-diff.sh brings one"]
    fn render_stories() {
        let out = PathBuf::from(std::env::var("STORY_OUT").expect("STORY_OUT is a directory"));
        let shard = std::env::var("STORY_SHARD").unwrap_or_else(|_| "0/1".into());
        let (first, step) = shard.split_once('/').expect("STORY_SHARD is first/step");
        let (first, step) = (first.parse().unwrap(), step.parse().unwrap());

        let mut cx = gpui::HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(ComposedAssets),
            gpui_platform::current_headless_renderer,
        );
        cx.update(|cx| {
            ::assets::Assets.load_fonts(cx).unwrap();
            Theme::init(cx);
            ui::init(cx);
            let mut theme = cx.theme().clone();
            theme.animations = false;
            Theme::set(theme, cx);
        });
        for story in STORIES.iter().skip(first).step_by(step) {
            let window = cx
                .open_window(size(px(900.), px(2400.)), |window, cx| {
                    window.set_rem_size(cx.theme().font_size());
                    let view = (story.build)(window, cx);
                    cx.new(|_| Page(view))
                })
                .unwrap();
            cx.run_until_parked();
            let name = format!("{:?}-{}.png", story.category, story.name);
            let shot = cx.capture_screenshot(window.into()).unwrap();
            let (width, height) = (shot.size().width.0 as u32, shot.size().height.0 as u32);
            let rgba = shot.pixels().iter().flat_map(|&[b, g, r, a]| [r, g, b, a]);
            image::RgbaImage::from_raw(width, height, rgba.collect())
                .unwrap()
                .save(out.join(name.replace(['/', ' '], "_")))
                .unwrap();
            cx.update_window(window.into(), |_, window, _| window.remove_window())
                .unwrap();
        }
    }
}
