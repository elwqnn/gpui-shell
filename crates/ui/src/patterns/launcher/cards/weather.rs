use gpui::{App, Div, Hsla, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px};

use super::{CardButton, CardFace, card_body, edge_radius, glyph, line, plate};
use crate::IconName::{
    self, GlyphCapsule as Capsule, GlyphCircle as Circle, GlyphDash as Dash,
    GlyphEllipse as Ellipse, GlyphSoftCross as Cross,
};
use crate::theme::Slot::{
    self, Base00, Base0a, Base0c, Base0d, Base0e, Base01, Base02, Base03, Base04, Base05, Base07,
};
use crate::{ActiveTheme, Spacing, TextRole, h_flex, v_flex};

/// The sides of the plate in the design, and the scale of its sky on the
/// narrow plate of a compact card.
const STAGE: f32 = 111.;
const STAGE_COMPACT: f32 = 0.65;
/// The box of the sky of an hour.
const HOUR: (f32, f32) = (24., 20.);
/// How much of the plate colour is over the card.
const DAY: f32 = 0.7;
const SNOW: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    PartlyCloudy,
    Cloudy,
    Showers,
    Rain,
    Storm,
    Snow,
    Fog,
    Night,
    /// No answer.
    Unknown,
}

/// One shape of a sky: the glyph, its side, its centre and its colour.
type Shape = (IconName, f32, (f32, f32), Slot);

impl Sky {
    /// The colour of the plate, how much of it, and the shapes from the back
    /// to the front.
    fn plate(self) -> (Slot, f32, &'static [Shape]) {
        match self {
            Self::Clear => (Base0d, DAY, &[(Circle, 96., (55.5, 55.5), Base0a)]),
            Self::PartlyCloudy => (
                Base0d,
                DAY,
                &[
                    (Circle, 74., (73., 43.), Base0a),
                    (Ellipse, 92., (52., 72.), Base05),
                ],
            ),
            Self::Cloudy => (
                Base0d,
                DAY,
                &[
                    (Ellipse, 85., (68., 44.), Base04),
                    (Ellipse, 92., (48., 70.), Base05),
                ],
            ),
            Self::Showers => (
                Base0d,
                DAY,
                &[
                    (Circle, 68., (77., 36.), Base0a),
                    (Ellipse, 92., (55., 59.5), Base05),
                    (Capsule, 22., (37.8, 87.), Base0c),
                    (Capsule, 22., (57.8, 93.), Base0c),
                    (Capsule, 22., (77.8, 87.), Base0c),
                ],
            ),
            Self::Rain => (
                Base0d,
                DAY,
                &[
                    (Ellipse, 92., (55.5, 54.), Base05),
                    (Capsule, 22., (37., 87.), Base0c),
                    (Capsule, 22., (57., 93.), Base0c),
                    (Capsule, 22., (77., 87.), Base0c),
                ],
            ),
            Self::Storm => (
                Base02,
                1.,
                &[
                    (Capsule, 32., (61.8, 58.), Base0a),
                    (Ellipse, 92., (55.5, 36.), Base04),
                    (Capsule, 32., (52.2, 76.), Base0a),
                ],
            ),
            Self::Snow => (
                Base0e,
                SNOW,
                &[
                    (Cross, 30., (29., 31.), Base07),
                    (Cross, 40., (82., 30.), Base07),
                    (Cross, 36., (54., 72.), Base07),
                    (Cross, 20., (18., 82.), Base07),
                    (Cross, 22., (89., 75.), Base07),
                ],
            ),
            Self::Fog => (
                Base03,
                1.,
                &[
                    (Dash, 70., (45., 33.), Base05),
                    (Dash, 70., (67., 55.), Base04),
                    (Dash, 70., (41., 77.), Base05),
                ],
            ),
            Self::Night => (
                Base01,
                1.,
                &[
                    (Circle, 90., (55., 57.), Base0a),
                    // The cut of the crescent.
                    (Circle, 78., (73., 41.), Base01),
                    (Cross, 14., (87., 31.), Base07),
                    (Circle, 8.6, (94., 74.), Base04),
                ],
            ),
            Self::Unknown => (Base01, 1., &[(Ellipse, 92., (55.5, 55.5), Base02)]),
        }
    }

    /// The shapes of the sky of an hour, on the card.
    fn hour(self) -> &'static [Shape] {
        match self {
            Self::Clear => &[(Circle, 20., (12., 10.), Base0a)],
            Self::PartlyCloudy | Self::Cloudy | Self::Fog => &[(Ellipse, 24., (12., 10.), Base05)],
            Self::Showers | Self::Rain | Self::Storm | Self::Snow => &[
                (Capsule, 10., (7., 14.), Base0c),
                (Capsule, 10., (12., 16.), Base0c),
                (Capsule, 10., (17., 14.), Base0c),
                (Ellipse, 24., (12., 7.), Base05),
            ],
            Self::Night => &[
                (Circle, 22., (11., 10.), Base0a),
                (Circle, 19., (15.2, 5.5), Base00),
            ],
            Self::Unknown => &[(Dash, 16., (12., 10.), Base02)],
        }
    }
}

/// `shapes` in a box of `width` by `height`, all of it at `scale`.
fn draw((width, height): (f32, f32), scale: f32, shapes: &[Shape], cx: &App) -> Div {
    let theme = cx.theme();
    let ink = |slot| match slot {
        // The cut has the colour of the card.
        Base00 => theme.colors().background,
        Base0a => theme.colors().accent,
        slot => theme.palette.slot(slot),
    };
    div()
        .relative()
        .flex_none()
        .w(px(width * scale))
        .h(px(height * scale))
        .children(shapes.iter().map(|&(name, side, (x, y), slot)| {
            glyph(name, px(side * scale), ink(slot))
                .absolute()
                .left(px((x - side / 2.) * scale))
                .top(px((y - side / 2.) * scale))
        }))
}

/// How many hours the card has room for.
pub fn weather_hours(face: CardFace) -> usize {
    if face.compact { 3 } else { 5 }
}

pub struct WeatherHour {
    pub sky: Sky,
    /// `15:00`.
    pub time: SharedString,
}

/// The sky on a plate, the temperature and the next hours.
#[derive(IntoElement)]
#[must_use = "WeatherCard does nothing unless rendered"]
pub struct WeatherCard {
    pub face: CardFace,
    pub sky: Sky,
    /// `12°`. `None` leaves its room to the text.
    pub temperature: Option<SharedString>,
    pub title: SharedString,
    pub detail: SharedString,
    pub hours: Vec<WeatherHour>,
    /// A press on the whole card.
    pub set_up: Option<CardButton>,
}

impl RenderOnce for WeatherCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let known = self.sky != Sky::Unknown;
        let (slot, share, shapes) = self.sky.plate();
        let color: Hsla = cx.theme().palette.slot(slot).opacity(share);
        // Four characters of the display size leave no room in a compact card.
        let (scale, role, gap) = match self.face.compact {
            true => (STAGE_COMPACT, TextRole::Prefix, Spacing::Medium),
            false => (1., TextRole::Display, Spacing::XLarge),
        };
        let temperature = self.temperature.map(|text| {
            let color = if known {
                colors.text
            } else {
                colors.text_muted
            };
            line(text, role, color).flex_none()
        });
        let hours = self.hours.into_iter().map(|hour| {
            v_flex()
                .items_center()
                .gap(Spacing::XXSmall.pixels())
                .child(draw(HOUR, 1., hour.sky.hour(), cx))
                .child(line(hour.time, TextRole::ValueXs, colors.text_muted))
        });
        let facts = v_flex()
            .debug_selector(|| "weather-facts".into())
            .flex_1()
            .min_w_0()
            .gap(Spacing::XSmall.pixels())
            .child(
                h_flex().gap(gap.pixels()).children(temperature).child(
                    v_flex()
                        .debug_selector(|| "weather-text".into())
                        .min_w_0()
                        .child(line(self.title, TextRole::Action, colors.text))
                        .child(line(self.detail, TextRole::Tag, colors.text_muted)),
                ),
            )
            .child(h_flex().justify_between().children(hours));
        let card = h_flex()
            .size_full()
            .child(
                plate(self.face, color)
                    .debug_selector(|| "weather-sky".into())
                    .child(draw((STAGE, STAGE), scale, shapes, cx)),
            )
            .child(card_body(self.face).flex_1().min_w_0().child(facts));
        match self.set_up {
            Some(button) => button
                .at_edge()
                .size_full()
                .rounded(edge_radius())
                .child(card)
                .into_any_element(),
            None => card.into_any_element(),
        }
    }
}
