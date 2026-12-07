//! Token workbench: every component and shell surface on the live tokens,
//! with a side panel that edits each token and exports the `[tokens]` set.
//!
//! Run with: `cargo run -p story --bin workbench`

#![allow(
    clippy::print_stderr,
    clippy::print_stdout,
    clippy::redundant_clone,
    unused_qualifications,
    unreachable_pub,
    dead_code
)]

mod assets;
mod layout;
mod prelude;
mod registry;
mod schemes;
mod stories;
mod workbench {
    pub mod export;
    pub mod meter;
    pub mod pages;
    pub mod panel;
}

use std::time::Duration;

use assets::ComposedAssets;
use gpui::{Bounds, Pixels, StyleRefinement, WindowBounds, WindowOptions, div, size};
use gpui_platform::application;
use prelude::*;
use schemes::schemes;
use strum::IntoEnumIterator;
use workbench::meter::Meter;
use workbench::pages::{Animate, Page, animate};
use workbench::panel::{TokenPanel, assign, set_file};

struct Workbench {
    page: Page,
    pages: Vec<Option<AnyView>>,
    panel: Entity<TokenPanel>,
    meter: Entity<Meter>,
}

impl Workbench {
    fn new(cx: &mut Context<Self>) -> Self {
        let page = std::env::var("WORKBENCH_PAGE")
            .ok()
            .and_then(|name| Page::named(&name))
            .unwrap_or(Page::Foundations);
        Self {
            page,
            pages: vec![None; Page::iter().count()],
            panel: cx.new(TokenPanel::new),
            meter: cx.new(Meter::new),
        }
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // `text.base_size` drives the rem, so it must follow every edit.
        window.set_rem_size(cx.theme().font_size());
        let index = self.page as usize;
        let view = match &self.pages[index] {
            Some(view) => view.clone(),
            None => {
                let view = self.page.build(window, cx);
                self.pages[index] = Some(view.clone());
                view
            }
        };
        let colors = cx.theme().colors();
        let weak = cx.entity().downgrade();
        let animating = animate(cx);

        let tabs = Page::iter().map(|page| {
            let weak = weak.clone();
            let on = page == self.page;
            Button::new(
                SharedString::from(format!("page-{page:?}")),
                page.to_string(),
            )
            .size(ButtonSize::Compact)
            .style(if on {
                ButtonStyle::Filled
            } else {
                ButtonStyle::Subtle
            })
            .toggle_state(on)
            .on_click(move |_, _, cx| {
                weak.update(cx, |this, cx| {
                    this.page = page;
                    cx.notify();
                })
                .ok();
            })
        });

        v_flex()
            .size_full()
            .bg(colors.background)
            .text_color(colors.text)
            .child(
                h_flex()
                    .flex_none()
                    .gap(Spacing::Large.pixels())
                    .px(Spacing::Large.pixels())
                    .py(Spacing::Medium.pixels())
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(Headline::new("Token workbench").size(HeadlineSize::XSmall))
                    .child(h_flex().gap(Spacing::XSmall.pixels()).children(tabs))
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .gap(Spacing::XSmall.pixels())
                            .child(
                                Switch::new("animate", animating)
                                    .size(SwitchSize::Small)
                                    .on_click(|state, _, cx| {
                                        cx.set_global(Animate(*state == ToggleState::Selected));
                                        cx.refresh_windows();
                                    }),
                            )
                            .child(Label::new("Animate").size(TextSize::Small)),
                    )
                    .child(self.meter.clone()),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .child(view.cached(StyleRefinement::default().size_full())),
                    )
                    .child(
                        AnyView::from(self.panel.clone())
                            .cached(StyleRefinement::default().w(px(380.)).h_full()),
                    ),
            )
    }
}

/// `WORKBENCH_SCHEME` and `WORKBENCH_PROFILE`.
fn apply_env(cx: &mut App) {
    if let Some(scheme) = std::env::var("WORKBENCH_SCHEME").ok().and_then(|name| {
        schemes()
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&name))
    }) {
        let mut theme = cx.theme().clone();
        theme.set_palette(scheme.name.clone(), scheme.palette);
        Theme::set(theme, cx);
    }
    if let Some(profile) = std::env::var("WORKBENCH_PROFILE").ok().and_then(|name| {
        profiles()
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&name))
    }) {
        set_file((profile.tokens)(), cx);
    }
}

/// `WORKBENCH_SET=key=value,...`, e.g. `grid.unit=5,state.accent=base08`.
fn apply_set(cx: &mut App) {
    if let Ok(set) = std::env::var("WORKBENCH_SET") {
        let mut tokens = cx.theme().tokens().clone();
        for pair in set.split(',').filter(|p| !p.is_empty()) {
            let ok = pair
                .split_once('=')
                .is_some_and(|(key, value)| assign(&mut tokens, key.trim(), value.trim()));
            if !ok {
                eprintln!("workbench: WORKBENCH_SET ignores `{pair}`");
            }
        }
        set_file(tokens.to_partial(), cx);
    }
}

/// `WORKBENCH_SIZE=1600x1000`.
fn window_size() -> gpui::Size<Pixels> {
    std::env::var("WORKBENCH_SIZE")
        .ok()
        .and_then(|value| {
            let (w, h) = value.split_once('x')?;
            Some(size(px(w.parse().ok()?), px(h.parse().ok()?)))
        })
        .unwrap_or_else(|| size(px(1440.), px(900.)))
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
            cx.set_global(Animate(std::env::var_os("WORKBENCH_ANIMATE").is_some()));
            apply_env(cx);

            let bounds = Bounds::centered(None, window_size(), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    app_id: Some("workbench".into()),
                    ..Default::default()
                },
                |window, cx| {
                    window.set_rem_size(cx.theme().font_size());
                    cx.new(Workbench::new)
                },
            )
            .unwrap();

            // `WORKBENCH_LIVE=1` applies `WORKBENCH_SET` once the pages are
            // up, so a capture shows the live path, not a fresh build.
            if std::env::var_os("WORKBENCH_LIVE").is_some() {
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_secs(4)).await;
                    cx.update(apply_set);
                })
                .detach();
            } else {
                apply_set(cx);
            }
            cx.activate(true);
        });
}
