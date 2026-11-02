//! Launcher - the shell's command surface: scope, inspect and act zones.
//!
//! Bespoke, not a primitive: it lives in `ui::patterns`, so it is imported
//! by name rather than coming in through `use ui::*`. The frame owns the
//! zones; the index rows and the inspector are what the app feeds it. The
//! "Launcher" group has one story for each Figma state.

use gpui::div;
use ui::patterns::{
    ActionBar, ActionHint, Hero, IndexRow, Inspector, LAUNCHER_HEIGHT, LAUNCHER_WIDTH,
    LauncherFrame, Lead, Meta, ScopeChip, render_inspector, scope_count,
};

use crate::prelude::*;

const MATCHES: &[(IconName, &str, &str)] = &[
    (IconName::Globe, "Firefox", "Web browser"),
    (IconName::Terminal, "Foot", "Wayland terminal emulator"),
    (IconName::Image, "Firewatch", "Wallpaper collection"),
    (IconName::Settings, "Firewall", "Configure nftables rules"),
];

pub struct LauncherStory {
    input: InputBuffer,
    selected: usize,
}

impl Render for LauncherStory {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        let (icon, name, description) = MATCHES[self.selected];
        let inspector = Inspector::<()>::new(name)
            .hero(Hero::App(Lead::Icon(icon.into())))
            .subtitle(description)
            .fact("Command", name.to_lowercase())
            .fact("Windows", "0 open");
        let index = v_flex()
            .child(SectionLabel::new("Applications").count(MATCHES.len().to_string()))
            .children(
                MATCHES
                    .iter()
                    .enumerate()
                    .map(|(ix, (icon, name, detail))| {
                        let weak = weak.clone();
                        IndexRow::new(("match", ix), *name)
                            .lead((*icon).into())
                            .highlights(vec![0, 1, 2, 3])
                            .detail(Some((*detail).into()))
                            .meta(Meta::text("enter"))
                            .selected(ix == self.selected)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |this, cx| {
                                    this.selected = ix;
                                    cx.notify();
                                })
                                .ok();
                            })
                    }),
            );
        let frame = LauncherFrame::new(
            ScopeChip::none(),
            render_query_line(&self.input, "Search…", cx),
        )
        .trailing(scope_count("4 results"))
        .index(index)
        .inspector(render_inspector(&inspector, None, None, window, cx))
        .act(
            ActionBar::new(vec!["Home".into()])
                .secondary(ActionHint::new("Show Details", "shift enter"))
                .secondary(ActionHint::new("Actions", "tab"))
                .primary(ActionHint::new("Open", "enter")),
        );

        v_flex().gap(Spacing::XLarge.pixels()).child(example_group(
            "Launcher",
            vec![
                example(
                    "Scope, index, inspector, act",
                    div()
                        .w(px(LAUNCHER_WIDTH))
                        .h(px(LAUNCHER_HEIGHT))
                        .child(frame)
                        .into_any_element(),
                )
                .description("Click a row to move the selection."),
            ],
        ))
    }
}

pub fn build(_window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_cx| LauncherStory {
        input: InputBuffer::new("fire"),
        selected: 0,
    })
    .into()
}
