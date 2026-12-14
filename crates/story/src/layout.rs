//! Layout helpers for rendering story examples in a consistent format.
//!
//! Inspired by Zed's `ComponentExample` / `ComponentExampleGroup` from the
//! `component` crate, adapted to the shell's theme tokens.

use gpui::{
    AnyElement, AnyView, App, AppContext, Context, IntoElement, ParentElement, Pixels, Render,
    RenderOnce, ScrollHandle, SharedString, Size, Styled, Window, div, prelude::FluentBuilder, px,
};
use ui::*;

/// A single variant example: name label above a bordered card containing the element.
#[derive(IntoElement)]
pub struct StoryExample {
    name: SharedString,
    description: Option<SharedString>,
    element: AnyElement,
}

impl StoryExample {
    pub fn new(name: impl Into<SharedString>, element: AnyElement) -> Self {
        Self {
            name: name.into(),
            description: None,
            element,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }
}

impl RenderOnce for StoryExample {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        v_flex()
            .gap(Spacing::Medium.pixels())
            .child(
                v_flex()
                    .child(Label::new(self.name).size(TextSize::Small))
                    .when_some(self.description, |this, desc| {
                        this.child(Label::new(desc).size(TextSize::XSmall).color(Color::Muted))
                    }),
            )
            .child(
                div()
                    .w_full()
                    .p(Spacing::Large.pixels())
                    .flex()
                    .items_center()
                    .gap(Spacing::Medium.pixels())
                    .rounded(Radius::Small.pixels())
                    .border_1()
                    .border_color(colors.border_variant)
                    .child(self.element),
            )
    }
}

/// A titled group of examples: uppercase section label with a horizontal rule,
/// followed by a list of [`StoryExample`]s.
#[derive(IntoElement)]
pub struct StoryExampleGroup {
    title: SharedString,
    examples: Vec<StoryExample>,
}

impl StoryExampleGroup {
    pub fn new(title: impl Into<SharedString>, examples: Vec<StoryExample>) -> Self {
        Self {
            title: title.into(),
            examples,
        }
    }
}

impl RenderOnce for StoryExampleGroup {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        v_flex()
            .gap(Spacing::Medium.pixels())
            .child(
                h_flex()
                    .items_center()
                    .gap(Spacing::Medium.pixels())
                    .child(
                        Label::new(SharedString::from(self.title.to_uppercase()))
                            .size(TextSize::XSmall)
                            .color(Color::Muted),
                    )
                    .child(div().h(px(1.0)).flex_1().bg(colors.border_variant)),
            )
            .children(self.examples)
    }
}

/// Convenience: create a single example.
pub fn example(name: impl Into<SharedString>, element: AnyElement) -> StoryExample {
    StoryExample::new(name, element)
}

/// Convenience: create a titled group of examples.
pub fn example_group(
    title: impl Into<SharedString>,
    examples: Vec<StoryExample>,
) -> StoryExampleGroup {
    StoryExampleGroup::new(title, examples)
}

struct PanelStory {
    scroll: ScrollHandle,
    size: fn() -> Size<Pixels>,
    fill_height: bool,
    panel: Box<dyn Fn(&ScrollHandle) -> AnyElement>,
}

impl Render for PanelStory {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let size = (self.size)();
        div()
            .w(size.width)
            .when(self.fill_height, |this| this.h(size.height))
            .child((self.panel)(&self.scroll))
    }
}

/// A shell panel at its window size, rebuilt from fixtures on each render
/// so a token edit resizes it. Its height is a cap the content fits under,
/// unless it `fill_height`s.
pub fn panel_story<E: IntoElement>(
    size: fn() -> Size<Pixels>,
    fill_height: bool,
    panel: impl Fn(&ScrollHandle) -> E + 'static,
    cx: &mut App,
) -> AnyView {
    cx.new(|_| PanelStory {
        scroll: ScrollHandle::new(),
        size,
        fill_height,
        panel: Box::new(move |scroll| panel(scroll).into_any_element()),
    })
    .into()
}

/// Something loud behind the content, so a translucent surface has
/// something to be translucent over.
pub fn backdrop(cx: &App) -> impl IntoElement {
    let colors = cx.theme().colors();
    let status = &colors.status;
    let blob = |color: gpui::Hsla, size: f32, top: f32, left: f32| {
        gpui::div()
            .absolute()
            .top(px(top))
            .left(px(left))
            .size(px(size))
            .rounded(px(size / 2.))
            .bg(color)
    };
    gpui::div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(gpui::linear_gradient(
            135.,
            gpui::linear_color_stop(colors.accent, 0.),
            gpui::linear_color_stop(status.error, 1.),
        ))
        .child(blob(status.success, 260., 40., 120.))
        .child(blob(status.warning, 180., 220., 420.))
        .child(blob(colors.text, 140., 90., 640.))
        .child(blob(status.info, 320., 320., 180.))
        .children((0..14).map(|i| {
            gpui::div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(i as f32 * 90.))
                .w(px(12.))
                .bg(colors.background)
        }))
        // A light wash keeps the story captions legible over the noise.
        .child(
            gpui::div()
                .absolute()
                .inset_0()
                .bg(colors.background.fade(Opacity::Subtle)),
        )
}
