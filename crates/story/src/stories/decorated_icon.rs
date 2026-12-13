use crate::prelude::*;

pub struct DecoratedIconStory;

impl Render for DecoratedIconStory {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        v_flex().gap(Spacing::Large.pixels()).child(example_group(
            "DecoratedIcon",
            vec![
                example(
                    "With status dot",
                    h_flex()
                        .gap(Spacing::Large.pixels())
                        .items_center()
                        .child(DecoratedIcon::new(
                            Icon::new(IconName::File),
                            IconSize::Medium,
                            Some(IconDecoration::dot(Level::Accent)),
                        ))
                        .child(DecoratedIcon::new(
                            Icon::new(IconName::File),
                            IconSize::Medium,
                            Some(IconDecoration::dot(Level::Warning)),
                        ))
                        .child(DecoratedIcon::new(
                            Icon::new(IconName::File),
                            IconSize::Medium,
                            Some(IconDecoration::dot(Level::Error)),
                        ))
                        .child(DecoratedIcon::new(
                            Icon::new(IconName::File),
                            IconSize::Medium,
                            Some(IconDecoration::dot(Level::Success)),
                        ))
                        .into_any_element(),
                ),
                example(
                    "Without decoration",
                    DecoratedIcon::new(Icon::new(IconName::Folder), IconSize::Medium, None)
                        .into_any_element(),
                ),
                example(
                    "Larger icons",
                    h_flex()
                        .gap(Spacing::Large.pixels())
                        .items_center()
                        .child(DecoratedIcon::new(
                            Icon::new(IconName::Folder),
                            IconSize::XLarge,
                            Some(IconDecoration::dot(Level::Accent)),
                        ))
                        .into_any_element(),
                ),
            ],
        ))
    }
}

pub fn build(_window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_cx| DecoratedIconStory).into()
}
