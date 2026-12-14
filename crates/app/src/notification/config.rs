//! Notification module configuration.

use serde::{Deserialize, Serialize};
use ui::{IconName, IconSource};

use crate::config::icon::{self, ConfigIcon};

/// Notification popup screen position.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationPopupPosition {
    #[strum(to_string = "Top left")]
    TopLeft,
    #[default]
    #[strum(to_string = "Top right")]
    TopRight,
    #[strum(to_string = "Bottom left")]
    BottomLeft,
    #[strum(to_string = "Bottom right")]
    BottomRight,
}

/// Notification module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationConfig {
    pub popup_position: NotificationPopupPosition,
    /// Margins past the gap the popups keep from the bar and the screen
    /// edges. Only the margins on the anchored sides apply.
    pub popup_margin_top: f32,
    pub popup_margin_right: f32,
    pub popup_margin_bottom: f32,
    pub popup_margin_left: f32,
    /// Most popups shown at once; older ones stay in the notification center.
    pub popup_stack_limit: usize,
    #[serde(skip_serializing, deserialize_with = "removed_collapsed")]
    pub popup_card_collapsed_height: Option<()>,
    #[serde(skip_serializing, deserialize_with = "removed_expanded")]
    pub popup_card_expanded_height: Option<()>,
    pub icons: NotificationIcons,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            popup_position: NotificationPopupPosition::TopRight,
            popup_margin_top: 0.0,
            popup_margin_right: 0.0,
            popup_margin_bottom: 0.0,
            popup_margin_left: 0.0,
            popup_stack_limit: 16,
            popup_card_collapsed_height: None,
            popup_card_expanded_height: None,
            icons: NotificationIcons::default(),
        }
    }
}

fn removed_collapsed<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<()>, D::Error> {
    crate::config::removed_key(d, "notification.popup_card_collapsed_height")
}

fn removed_expanded<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<()>, D::Error> {
    crate::config::removed_key(d, "notification.popup_card_expanded_height")
}

/// Notification icons. Each is either a name from the embedded set (`bell =
/// "bell_ring"`) or a path to your own file. Omit a field - or give
/// something we can't resolve - to get the built-in icon.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationIcons {
    #[serde(
        deserialize_with = "icon::deserialize_lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub bell: Option<ConfigIcon>,
    #[serde(
        deserialize_with = "icon::deserialize_lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub bell_off: Option<ConfigIcon>,
    #[serde(
        deserialize_with = "icon::deserialize_lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub close: Option<ConfigIcon>,
    #[serde(
        deserialize_with = "icon::deserialize_lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub dnd: Option<ConfigIcon>,
}

impl NotificationIcons {
    pub fn bell(&self) -> IconSource {
        icon::source_or(self.bell.as_ref(), IconName::Bell)
    }

    pub fn bell_off(&self) -> IconSource {
        icon::source_or(self.bell_off.as_ref(), IconName::BellOff)
    }

    pub fn close(&self) -> IconSource {
        icon::source_or(self.close.as_ref(), IconName::Close)
    }

    pub fn dnd(&self) -> IconSource {
        icon::source_or(self.dnd.as_ref(), IconName::BellOff)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removed_card_heights_still_parse() {
        let config: NotificationConfig = toml::from_str(
            "popup_card_collapsed_height = 92.0\npopup_card_expanded_height = 170.0\n",
        )
        .expect("parses");
        assert_eq!(config.popup_card_collapsed_height, None);
        assert_eq!(config.popup_card_expanded_height, None);
    }
}
