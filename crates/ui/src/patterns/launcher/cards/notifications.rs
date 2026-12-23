use gpui::{
    App, IntoElement, Pixels, RenderOnce, SharedString, Window, div, prelude::*, px, relative,
};

use super::{CardButton, CardFace, glyph, line, plate, plate_side};
use crate::{ActiveTheme, IconName, Radius, Spacing, TextRole, h_flex, v_flex};

const GLYPH: Pixels = px(92.);
const GLYPH_COMPACT: Pixels = px(56.);
const TITLE_GAP: Pixels = px(12.);
const ROW: Pixels = px(16.);
/// The room of a press around its label.
const PRESS: Pixels = px(6.);
/// The share of a row that a long app name can take.
const APP_SHARE: f32 = 0.4;

pub struct NotificationLine {
    pub app: SharedString,
    pub text: SharedString,
    pub age: SharedString,
}

pub enum NotificationsBody {
    Rows(Vec<NotificationLine>),
    /// Do not disturb, with how many wait.
    Quiet(SharedString),
}

/// The last notifications, or do not disturb.
#[derive(IntoElement)]
#[must_use = "NotificationsCard does nothing unless rendered"]
pub struct NotificationsCard {
    pub face: CardFace,
    pub title: SharedString,
    pub body: NotificationsBody,
    /// The press beside the title.
    pub button: Option<(SharedString, CardButton)>,
}

impl RenderOnce for NotificationsCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, palette) = (*cx.theme().colors(), &cx.theme().palette);
        let (ground, icon, ink) = match &self.body {
            NotificationsBody::Rows(rows) if rows.is_empty() => {
                (palette.base01, IconName::GlyphEye, palette.base02)
            }
            NotificationsBody::Rows(_) => (palette.base0e, IconName::GlyphEye, palette.base00),
            NotificationsBody::Quiet(_) => (palette.base02, IconName::GlyphDash, palette.base04),
        };
        let side = if self.face.compact {
            GLYPH_COMPACT
        } else {
            GLYPH
        };
        let press = self.button.map(|(label, button)| {
            button
                .flex_none()
                .px(PRESS)
                .mr(-PRESS)
                .rounded(Radius::Small.pixels())
                .child(line(label, TextRole::Label, colors.accent))
        });
        // The long title of a compact card has no room for the press.
        let below = self.face.compact && matches!(self.body, NotificationsBody::Quiet(_));
        let (title_press, body_press) = if below { (None, press) } else { (press, None) };
        let body = v_flex().gap(Spacing::XSmall.pixels());
        let body = match self.body {
            NotificationsBody::Rows(rows) if rows.is_empty() => None,
            NotificationsBody::Rows(rows) => Some(body.children(rows.into_iter().map(|row| {
                h_flex()
                    .gap(Spacing::Medium.pixels())
                    .child(
                        line(row.app, TextRole::Label, colors.text)
                            .flex_none()
                            .max_w(relative(APP_SHARE)),
                    )
                    .child(line(row.text, TextRole::Tag, colors.text_muted).flex_1())
                    .child(line(row.age, TextRole::DataSm, colors.text_muted).flex_none())
            }))),
            NotificationsBody::Quiet(waiting) => Some(
                body.child(div().h(ROW))
                    .child(
                        h_flex()
                            .justify_between()
                            .child(line(waiting, TextRole::Label, colors.text))
                            .children(body_press),
                    )
                    .child(line(
                        "In the notification center",
                        TextRole::Tag,
                        colors.text_muted,
                    )),
            ),
        };
        h_flex()
            .size_full()
            .child(
                plate(self.face, ground)
                    .debug_selector(|| "notifications-plate".into())
                    .child(glyph(icon, side, ink)),
            )
            .child(
                plate_side(self.face)
                    .debug_selector(|| "notifications-list".into())
                    .gap(TITLE_GAP)
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(Spacing::XSmall.pixels())
                            .child(line(self.title, TextRole::Title, colors.text))
                            .children(title_press),
                    )
                    .children(body),
            )
    }
}
