use gpui::{AnyElement, App, Div, IntoElement, RenderOnce, SharedString, Window, div, prelude::*};

use crate::patterns::surface::{SurfaceChrome, surface_gap};
use crate::theme::border_width;
use crate::{
    ActiveTheme, Color, Icon, IconName, IconSize, Label, LabelCommon, Level, Radius, Spacing,
    StyledExt, TextRole, h_flex, v_flex,
};

/// The most cards in the row.
pub const WIDGET_CARDS: usize = 4;

enum Content {
    Ready(AnyElement),
    Waiting(SharedString),
    Failed(SharedString, SharedString),
}

/// One card of [`widget_row`]. It has no size of its own.
#[derive(IntoElement)]
#[must_use = "WidgetCard does nothing unless rendered"]
pub struct WidgetCard {
    content: Content,
}

impl WidgetCard {
    /// `content` gets the whole card with no padding, and is clipped to it.
    pub fn ready(content: impl IntoElement) -> Self {
        Self {
            content: Content::Ready(content.into_any_element()),
        }
    }

    /// Before the first view.
    pub fn waiting(name: impl Into<SharedString>) -> Self {
        Self {
            content: Content::Waiting(name.into()),
        }
    }

    pub fn failed(name: impl Into<SharedString>, message: impl Into<SharedString>) -> Self {
        Self {
            content: Content::Failed(name.into(), message.into()),
        }
    }
}

impl RenderOnce for WidgetCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let notice = || {
            v_flex()
                .size_full()
                .px(Spacing::Large.pixels())
                .py(Spacing::Medium.pixels())
                .gap(Spacing::XXSmall.pixels())
        };
        let content = match self.content {
            Content::Ready(content) => content,
            Content::Waiting(name) => notice()
                .child(
                    Label::new(name)
                        .size(TextRole::Action)
                        .color(Color::Muted)
                        .truncate(),
                )
                .into_any_element(),
            Content::Failed(name, message) => notice()
                .child(
                    h_flex()
                        .gap(Spacing::XSmall.pixels())
                        .child(
                            Icon::new(IconName::CircleAlert)
                                .size(IconSize::Medium)
                                .color(Color::Level(Level::Error)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .child(Label::new(name).size(TextRole::Action).truncate()),
                        ),
                )
                .child(
                    div()
                        .debug_selector(|| "widget-message".into())
                        .flex_none()
                        .text_role(TextRole::Tag)
                        .text_color(colors.text_muted)
                        .text_ellipsis()
                        .line_clamp(3)
                        .child(message),
                )
                .into_any_element(),
        };
        SurfaceChrome::inner_card(cx)
            .paint(div())
            .debug_selector(|| "widget-card".into())
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .border(border_width())
            .border_color(colors.border)
            .child(content)
    }
}

/// The cards side by side, for [`LauncherFrame::widgets`](super::LauncherFrame::widgets).
pub fn widget_row(cards: impl IntoIterator<Item = WidgetCard>) -> Div {
    div()
        .size_full()
        .flex()
        .gap(surface_gap())
        .children(cards.into_iter().take(WIDGET_CARDS))
}

/// The digit that clicks an element of a card, over its top right corner.
#[derive(IntoElement)]
#[must_use = "WidgetKey does nothing unless rendered"]
pub struct WidgetKey {
    digit: usize,
    inside: bool,
}

impl WidgetKey {
    pub fn new(digit: usize) -> Self {
        Self {
            digit,
            inside: false,
        }
    }

    /// Whole in the corner, for an element at the edge of the card, which
    /// would cut the digit.
    pub fn inside(mut self) -> Self {
        self.inside = true;
        self
    }
}

impl RenderOnce for WidgetKey {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        // Half out of the element, so that its text stays readable.
        let out = Spacing::XSmall.pixels() * if self.inside { 1. } else { -1. };
        h_flex()
            .debug_selector(|| format!("widget-key-{}", self.digit))
            .absolute()
            .top(out)
            .right(out)
            .size(TextRole::DataSm.line_pixels())
            .justify_center()
            .rounded(Radius::Small.pixels())
            .bg(colors.elevated_surface_background)
            .border(border_width())
            .border_color(colors.border)
            .child(Label::new(self.digit.to_string()).size(TextRole::DataSm))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patterns::{LauncherFrame, ScopeChip};
    use crate::theme::dimension;
    use gpui::{Bounds, Context, Entity, Pixels, Render, TestAppContext, VisualTestContext, px};

    type Cards = Box<dyn Fn() -> Vec<WidgetCard>>;

    struct Launcher(Cards);

    impl Render for Launcher {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            LauncherFrame::new(ScopeChip::none(), div()).widgets(widget_row((self.0)()))
        }
    }

    fn launcher(cx: &mut TestAppContext) -> (Entity<Launcher>, &mut VisualTestContext) {
        cx.update(|cx| crate::Theme::set(crate::Theme::default(), cx));
        cx.add_window_view(|window, cx| {
            window.set_rem_size(cx.theme().font_size());
            Launcher(Box::new(Vec::new))
        })
    }

    fn draw(
        launcher: &Entity<Launcher>,
        cx: &mut VisualTestContext,
        cards: impl Fn() -> Vec<WidgetCard> + 'static,
    ) {
        launcher.update(cx, |launcher, cx| {
            launcher.0 = Box::new(cards);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
        cx.debug_bounds(selector).unwrap()
    }

    const FILLS: [&str; 5] = ["fill-0", "fill-1", "fill-2", "fill-3", "fill-4"];

    fn fill(ix: usize) -> WidgetCard {
        WidgetCard::ready(div().size_full().debug_selector(move || FILLS[ix].into()))
    }

    #[gpui::test]
    fn the_cards_share_the_row(cx: &mut TestAppContext) {
        let (launcher, cx) = launcher(cx);
        for count in [1, 3, 4] {
            draw(&launcher, cx, move || (0..count).map(fill).collect());
            let row = bounds(cx, "launcher-widgets");
            assert_eq!(row.size.height, dimension(|s| s.launcher_widgets_height));
            let cards: Vec<_> = FILLS[..count].iter().map(|id| bounds(cx, id)).collect();
            let (first, last) = (cards[0], cards[count - 1]);
            let pad = Spacing::Large.pixels() + border_width();
            let (top, bottom) = (row.top() + pad, row.bottom() - pad - border_width());
            for card in &cards {
                // Edges snap to whole pixels.
                let off = (card.size.width - first.size.width).abs();
                assert!(off <= px(1.), "{count} cards: {cards:?}");
                assert_eq!((card.top(), card.bottom()), (top, bottom));
            }
            let sides = (row.left() + pad, row.right() - pad);
            assert_eq!((first.left(), last.right()), sides);
        }
    }

    #[gpui::test]
    fn a_fifth_card_is_left_out(cx: &mut TestAppContext) {
        let (launcher, cx) = launcher(cx);
        draw(&launcher, cx, || (0..5).map(fill).collect());
        assert!(cx.debug_bounds("fill-3").is_some());
        assert!(cx.debug_bounds("fill-4").is_none());
    }

    #[gpui::test]
    fn large_content_does_not_grow_its_card(cx: &mut TestAppContext) {
        let (launcher, cx) = launcher(cx);
        draw(&launcher, cx, || (0..3).map(fill).collect());
        let (row, card) = (bounds(cx, "launcher-widgets"), bounds(cx, "widget-card"));
        draw(&launcher, cx, || {
            let large = div().flex_none().w(px(5000.)).h(px(5000.));
            vec![fill(0), fill(1), WidgetCard::ready(large)]
        });
        assert_eq!(bounds(cx, "launcher-widgets"), row);
        assert_eq!(bounds(cx, "widget-card"), card);
    }

    #[gpui::test]
    fn an_error_takes_three_lines_inside_its_card(cx: &mut TestAppContext) {
        let (launcher, cx) = launcher(cx);
        let line = TextRole::Tag.line_pixels();
        for (message, lines) in [
            ("Short".to_string(), 1.),
            ("word ".repeat(400), 3.),
            ("a\n".repeat(1000), 3.),
            ("x".repeat(3000), 3.),
        ] {
            draw(&launcher, cx, move || {
                vec![fill(0), WidgetCard::failed("Timer", message.clone())]
            });
            let text = bounds(cx, "widget-message");
            assert_eq!(text.size.height, line * lines);
            assert!(text.bottom() <= bounds(cx, "widget-card").bottom());
        }
    }
}
