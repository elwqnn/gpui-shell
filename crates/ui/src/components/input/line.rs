use gpui::{AnyElement, App, div, prelude::*, px};

use super::buffer::{CursorPlacement, InputBuffer};
use crate::{ActiveTheme, Radius, Spacing, StyledExt, TextRole, dimension};

fn caret(cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .w(dimension(|s| s.accent_line))
        .h(dimension(|s| s.caret_height))
        .rounded(Radius::Full.pixels())
        .bg(cx.theme().colors().accent)
        .ml(Spacing::XXSmall.pixels())
}

pub fn render_input_line(buffer: &InputBuffer, placeholder: &str, cx: &App) -> AnyElement {
    input_line(
        buffer,
        placeholder,
        || caret(cx),
        Spacing::XSmall.pixels(),
        cx,
    )
}

pub fn render_query_line(buffer: &InputBuffer, placeholder: &str, cx: &App) -> AnyElement {
    let tall_caret = || {
        caret(cx)
            .h(dimension(|s| s.query_caret_height))
            .ml_0()
            .mr(Spacing::XXSmall.pixels())
    };
    input_line(buffer, placeholder, tall_caret, px(0.), cx)
}

fn input_line(
    buffer: &InputBuffer,
    placeholder: &str,
    cursor_el: impl Fn() -> gpui::Div,
    placeholder_gap: gpui::Pixels,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors();

    if buffer.is_empty() {
        return div()
            .flex()
            .items_center()
            .child(cursor_el())
            .child(
                div()
                    .ml(placeholder_gap)
                    .text_color(colors.text_placeholder)
                    .child(placeholder.to_string()),
            )
            .into_any_element();
    }

    let parts = buffer.plain_render_parts();
    let mut line = div().flex().items_center();

    if !parts.before.is_empty() {
        line = line.child(parts.before.to_string());
    }

    if parts.cursor == CursorPlacement::Between || parts.cursor == CursorPlacement::BeforeSelection
    {
        line = line.child(cursor_el());
    }

    if let Some(selected) = parts.selected {
        line = line.child(
            div()
                .px(Spacing::XXSmall.pixels())
                .bg(colors.element_selected)
                .rounded(Radius::Small.pixels())
                .child(selected.to_string()),
        );
    }

    if parts.cursor == CursorPlacement::AfterSelection {
        line = line.child(cursor_el());
    }

    if !parts.after.is_empty() {
        line = line.child(parts.after.to_string());
    }

    line.into_any_element()
}

pub fn render_masked_input_line(
    buffer: &InputBuffer,
    placeholder: &str,
    mask: char,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors();
    let cursor_el = || caret(cx);

    if buffer.is_empty() {
        return div()
            .flex()
            .items_center()
            .child(cursor_el())
            .child(
                div()
                    .ml(Spacing::XSmall.pixels())
                    .text_color(colors.text_placeholder)
                    .child(placeholder.to_string()),
            )
            .into_any_element();
    }

    let parts = buffer.masked_render_parts(mask);
    let mut line = div().flex().items_center().text_role(TextRole::DataMd);

    if !parts.before.is_empty() {
        line = line.child(parts.before);
    }

    if parts.cursor == CursorPlacement::Between || parts.cursor == CursorPlacement::BeforeSelection
    {
        line = line.child(cursor_el());
    }

    if let Some(selected) = parts.selected {
        line = line.child(
            div()
                .px(Spacing::XXSmall.pixels())
                .bg(colors.element_selected)
                .rounded(Radius::XSmall.pixels())
                .child(selected),
        );
    }

    if parts.cursor == CursorPlacement::AfterSelection {
        line = line.child(cursor_el());
    }

    if !parts.after.is_empty() {
        line = line.child(parts.after);
    }

    line.into_any_element()
}
