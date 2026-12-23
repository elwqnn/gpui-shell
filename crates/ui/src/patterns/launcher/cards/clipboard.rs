use gpui::{
    App, Hsla, IntoElement, Pixels, RenderOnce, SharedString, Window, prelude::*, px, relative,
};

use super::{CardButton, CardFace, card_body, card_padding, edge_radius, glyph, line};
use crate::theme::border_width;
use crate::{ActiveTheme, IconName, Spacing, TextRole, h_flex, v_flex};

const CELL: Pixels = px(37.);
const GLYPH: Pixels = px(23.);

/// The rows that a [`ClipboardCard`] has room for.
pub const CLIPBOARD_ROWS: usize = 3;

pub enum ClipKind {
    Text,
    Color(Hsla),
    Image,
    Files,
}

pub struct ClipLine {
    pub kind: ClipKind,
    pub text: SharedString,
    pub age: SharedString,
    pub button: CardButton,
}

/// The last clips. Each one is a press.
#[derive(IntoElement)]
#[must_use = "ClipboardCard does nothing unless rendered"]
pub struct ClipboardCard {
    pub face: CardFace,
    /// [`CLIPBOARD_ROWS`] at most.
    pub clips: Vec<ClipLine>,
}

impl RenderOnce for ClipboardCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, palette) = (*cx.theme().colors(), &cx.theme().palette);
        if self.clips.is_empty() {
            let text = line("Nothing copied yet", TextRole::Title, colors.text_muted);
            return card_body(self.face).child(text);
        }
        let radius = edge_radius();
        let rows = self.clips.into_iter().enumerate().map(|(ix, clip)| {
            let (ground, icon) = match clip.kind {
                ClipKind::Text => (palette.base02, Some(IconName::GlyphDash)),
                ClipKind::Color(color) => (color, None),
                ClipKind::Image => (palette.base0f, Some(IconName::GlyphEllipse)),
                ClipKind::Files => (palette.base02, Some(IconName::GlyphSquircle)),
            };
            let role = match clip.kind {
                ClipKind::Text | ClipKind::Color(_) => TextRole::DataSm,
                ClipKind::Image | ClipKind::Files => TextRole::Tag,
            };
            let (first, last) = (ix == 0, ix + 1 == CLIPBOARD_ROWS);
            let cell = h_flex()
                .flex_none()
                .h_full()
                .w(CELL)
                .justify_center()
                .when(first, |el| el.rounded_tl(radius))
                .when(last, |el| el.rounded_bl(radius))
                .bg(ground)
                .children(icon.map(|icon| glyph(icon, GLYPH, palette.base05)));
            clip.button
                .at_edge()
                .flex()
                .items_center()
                .w_full()
                .h(relative(1. / CLIPBOARD_ROWS as f32))
                .gap(Spacing::Large.pixels())
                .pr(card_padding(self.face))
                .when(first, |el| el.rounded_t(radius))
                .when(last, |el| el.rounded_b(radius))
                .when(!last, |el| {
                    el.border_b(border_width()).border_color(palette.base01)
                })
                .child(cell)
                .child(line(clip.text, role, colors.text).flex_1())
                .child(line(clip.age, TextRole::DataSm, colors.text_muted).flex_none())
        });
        v_flex().size_full().children(rows)
    }
}
