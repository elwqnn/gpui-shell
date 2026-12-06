//! Notification module configuration.

use serde::{Deserialize, Serialize};
use ui::dimension;
use ui::{IconName, IconSource};

use crate::icons::{self, ConfigIcon};

/// Notification popup screen position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationPopupPosition {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

impl NotificationPopupPosition {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "Top left",
            Self::TopRight => "Top right",
            Self::BottomLeft => "Bottom left",
            Self::BottomRight => "Bottom right",
        }
    }
}

/// Notification module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationConfig {
    pub center_width: f32,
    pub center_height: f32,
    pub popup_position: NotificationPopupPosition,
    pub popup_width: f32,
    /// Maximum height of the popup stack at rest; it is as tall as its
    /// notifications. Hovered, it fans out up to the screen height.
    pub popup_height: f32,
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
    /// Opacity of popup cards, from 0.0 to 1.0. Unset, it follows `opacity`
    /// in `theme.toml`. The notification center is a panel and follows
    /// `[panels] opacity`.
    pub opacity: Option<f32>,
    pub icons: NotificationIcons,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            center_width: dimension(|s| s.notification_center_width).as_f32(),
            center_height: dimension(|s| s.notification_center_height).as_f32(),
            popup_position: NotificationPopupPosition::TopRight,
            popup_width: dimension(|s| s.toast_width).as_f32(),
            popup_height: 320.0,
            popup_margin_top: 0.0,
            popup_margin_right: 0.0,
            popup_margin_bottom: 0.0,
            popup_margin_left: 0.0,
            popup_stack_limit: 16,
            popup_card_collapsed_height: None,
            popup_card_expanded_height: None,
            opacity: None,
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
    #[serde(with = "icon_field")]
    pub bell: Option<ConfigIcon>,
    #[serde(with = "icon_field")]
    pub bell_off: Option<ConfigIcon>,
    #[serde(with = "icon_field")]
    pub close: Option<ConfigIcon>,
    #[serde(with = "icon_field")]
    pub dnd: Option<ConfigIcon>,
}

impl NotificationIcons {
    pub fn bell(&self) -> IconSource {
        icons::source_or(self.bell.as_ref(), IconName::Bell)
    }

    pub fn bell_off(&self) -> IconSource {
        icons::source_or(self.bell_off.as_ref(), IconName::BellOff)
    }

    pub fn close(&self) -> IconSource {
        icons::source_or(self.close.as_ref(), IconName::Close)
    }

    pub fn dnd(&self) -> IconSource {
        icons::source_or(self.dnd.as_ref(), IconName::BellOff)
    }
}

/// `serde(with = ...)` pair so each icon field is both lenient on the way in
/// and omitted from the written config when it is unset.
mod icon_field {
    pub use crate::icons::deserialize_lenient as deserialize;

    pub fn serialize<S: serde::Serializer>(
        icon: &Option<crate::icons::ConfigIcon>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match icon {
            Some(icon) => serializer.serialize_some(icon),
            None => serializer.serialize_none(),
        }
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
