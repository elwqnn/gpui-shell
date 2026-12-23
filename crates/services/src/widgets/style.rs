//! The style of a widget element. A value that does not fit drops its key.

use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer};
use serde_json::Value;

/// A larger size is no card, and an image of it takes too much memory.
const MAX_PX: f64 = 2000.0;
const MAX_FONT_PX: f64 = 200.0;
const MAX_COLOR: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Auto,
    Px(f32),
    /// A part of the parent, from 0 to 1.
    Relative(f32),
}

macro_rules! words {
    ($($name:ident { $($(#[$attr:meta])* $word:ident),* $(,)? })*) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($(#[$attr])* $word),* }
    )*};
}

words! {
    Display { Flex, None }
    FlexDirection { Row, RowReverse, Column, ColumnReverse }
    FlexWrap { #[serde(rename = "nowrap")] NoWrap, Wrap, WrapReverse }
    Align {
        #[serde(alias = "flex-start")] Start,
        #[serde(alias = "flex-end")] End,
        Center,
        Baseline,
        Stretch,
    }
    Justify {
        #[serde(alias = "flex-start")] Start,
        #[serde(alias = "flex-end")] End,
        Center,
        SpaceBetween,
        SpaceAround,
        SpaceEvenly,
    }
    Position { Relative, Absolute }
    TextAlign { #[serde(alias = "start")] Left, Center, #[serde(alias = "end")] Right }
    WhiteSpace { Normal, #[serde(rename = "nowrap")] NoWrap }
    TextOverflow { Ellipsis }
    Overflow { Hidden }
    Cursor { Pointer }
}

macro_rules! style {
    ($($read:literal => $ty:ty { $($field:ident),* $(,)? })*) => {
        /// The keys of CSS. Sizes are in px, colours are text to parse.
        #[derive(Debug, Clone, Default, PartialEq, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct Style {$($(
            #[serde(deserialize_with = $read)]
            pub $field: Option<$ty>,
        )*)*}
    };
}

style! {
    "word" => Display { display }
    "word" => FlexDirection { flex_direction }
    "word" => FlexWrap { flex_wrap }
    "word" => Align { align_items, align_self }
    "word" => Justify { justify_content }
    "word" => Position { position }
    "word" => TextAlign { text_align }
    "word" => WhiteSpace { white_space }
    "word" => TextOverflow { text_overflow }
    "word" => Overflow { overflow, overflow_x, overflow_y }
    "word" => Cursor { cursor }
    "size" => f32 {
        flex_grow, flex_shrink, flex_basis, gap, row_gap, column_gap,
        padding, padding_top, padding_right, padding_bottom, padding_left,
        border_width, border_top_width, border_right_width, border_bottom_width, border_left_width,
        border_radius, border_top_left_radius, border_top_right_radius,
        border_bottom_right_radius, border_bottom_left_radius,
    }
    "offset" => f32 {
        margin, margin_top, margin_right, margin_bottom, margin_left,
        top, right, bottom, left,
    }
    "font_size" => f32 { font_size, line_height }
    "part" => f32 { opacity }
    "weight" => f32 { font_weight }
    "lines" => u32 { line_clamp }
    "length" => Length { width, height, min_width, min_height, max_width, max_height }
    "color" => String { background_color, background, color, border_color }
    "state" => Box<Style> { hover, active }
}

crate::memory::heap_size!(Style {
    background_color,
    background,
    color,
    border_color,
    hover,
    active
});

fn read<'de, D: Deserializer<'de>, T>(
    from: D,
    f: impl FnOnce(Value) -> Option<T>,
) -> Result<Option<T>, D::Error> {
    Value::deserialize(from).map(f)
}

fn between(value: &Value, min: f64, max: f64) -> Option<f32> {
    let number = value.as_f64()?;
    (min..=max).contains(&number).then_some(number as f32)
}

fn word<'de, D: Deserializer<'de>, T: DeserializeOwned>(from: D) -> Result<Option<T>, D::Error> {
    read(from, |value| T::deserialize(value).ok())
}

fn size<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f32>, D::Error> {
    read(from, |value| between(&value, 0.0, MAX_PX))
}

fn offset<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f32>, D::Error> {
    read(from, |value| between(&value, -MAX_PX, MAX_PX))
}

fn font_size<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f32>, D::Error> {
    read(from, |value| between(&value, 0.0, MAX_FONT_PX))
}

fn part<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f32>, D::Error> {
    read(from, |value| between(&value, 0.0, 1.0))
}

fn lines<'de, D: Deserializer<'de>>(from: D) -> Result<Option<u32>, D::Error> {
    read(from, |value| between(&value, 1.0, 100.0).map(|n| n as u32))
}

fn weight<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f32>, D::Error> {
    read(from, |value| match value.as_str() {
        None => between(&value, 1.0, 1000.0),
        Some("thin") => Some(100.0),
        Some("extralight") => Some(200.0),
        Some("light") => Some(300.0),
        Some("normal") => Some(400.0),
        Some("medium") => Some(500.0),
        Some("semibold") => Some(600.0),
        Some("bold") => Some(700.0),
        Some("extrabold") => Some(800.0),
        Some("black") => Some(900.0),
        Some(number) => number.parse().ok().filter(|n| (1.0..=1000.0).contains(n)),
    })
}

fn length<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Length>, D::Error> {
    read(from, |value| match value.as_str() {
        None => between(&value, 0.0, MAX_PX).map(Length::Px),
        Some("auto") => Some(Length::Auto),
        Some(text) => {
            let percent: f32 = text.strip_suffix('%')?.parse().ok()?;
            let fits = (0.0..=100.0).contains(&percent);
            fits.then_some(Length::Relative(percent / 100.0))
        }
    })
}

fn color<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    read(from, |value| match value {
        Value::String(text) if text.len() <= MAX_COLOR => Some(text),
        _ => None,
    })
}

fn state<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Box<Style>>, D::Error> {
    read(from, |value| {
        let style = Style::deserialize(value).ok()?;
        Some(Box::new(Style {
            hover: None,
            active: None,
            ..style
        }))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_bad_value_drops_its_key_only() {
        let style = Style::deserialize(json!({
            "display": "grid", "flexDirection": "column", "alignItems": "flex-end",
            "justifyContent": "space-between", "whiteSpace": "nowrap",
            "gap": 8, "padding": -1, "marginTop": -4, "left": "auto", "borderTopLeftRadius": 1e9,
            "width": "50%", "height": 12.5, "minWidth": "auto", "maxWidth": "9000%",
            "maxHeight": "inf%", "opacity": 2, "fontSize": 5000, "fontWeight": "bold",
            "lineClamp": 2, "overflow": "scroll", "overflowX": "hidden",
            "color": 1, "backgroundColor": "#222", "background": "x".repeat(65),
            "borderColor": null, "boxShadow": [{}],
            "hover": {"color": "#fff", "gap": "x", "hover": {"gap": 1}}, "active": 3,
        }));
        let expected = Style {
            flex_direction: Some(FlexDirection::Column),
            align_items: Some(Align::End),
            justify_content: Some(Justify::SpaceBetween),
            white_space: Some(WhiteSpace::NoWrap),
            gap: Some(8.0),
            margin_top: Some(-4.0),
            width: Some(Length::Relative(0.5)),
            height: Some(Length::Px(12.5)),
            min_width: Some(Length::Auto),
            font_weight: Some(700.0),
            line_clamp: Some(2),
            overflow_x: Some(Overflow::Hidden),
            background_color: Some("#222".into()),
            hover: Some(Box::new(Style {
                color: Some("#fff".into()),
                ..Style::default()
            })),
            ..Style::default()
        };
        assert_eq!(style.unwrap(), expected);
    }
}
