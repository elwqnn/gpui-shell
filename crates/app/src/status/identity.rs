//! Names to icons: apps (tray, focused window, media players), tray applets
//! and Bluetooth devices, in one table.

use IconName as I;
use Kind::{App, Applet, Device};
use Match::{Contains, Exact};
use services::BluetoothDevice;
use ui::IconName;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Brand marks, then what an app *is* (a terminal, a file manager).
    App,
    /// Tray-only: generic words like "power" would swallow window titles.
    Applet,
    Device,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Match {
    Exact,
    Contains,
}

/// First hit wins, so order carries weight: brand marks come before the
/// generic words they contain ("nextcloud" before "cloud", "dev.zed"
/// before "code").
const NAMES: &[(Kind, Match, &str, IconName)] = &[
    (App, Contains, "firefox", I::Firefox),
    // "chromium" lacks "chrome"; the alpha mask makes both marks one shape.
    (App, Contains, "chrome", I::Chrome),
    (App, Contains, "chromium", I::Chrome),
    (App, Contains, "brave", I::Chrome),
    (App, Contains, "telegram", I::Telegram),
    (App, Contains, "discord", I::Discord),
    (App, Contains, "vesktop", I::Discord),
    (App, Contains, "slack", I::Slack),
    (App, Contains, "spotify", I::Spotify),
    (App, Contains, "thunderbird", I::Thunderbird),
    (App, Contains, "1password", I::OnePassword),
    (App, Contains, "bitwarden", I::Bitwarden),
    (App, Contains, "dropbox", I::Dropbox),
    (App, Contains, "nextcloud", I::Nextcloud),
    (App, Contains, "syncthing", I::Syncthing),
    (App, Contains, "tailscale", I::Tailscale),
    (App, Contains, "kdeconnect", I::Kde),
    (App, Contains, "kde connect", I::Kde),
    (App, Contains, "alacritty", I::Alacritty),
    (App, Contains, "wezterm", I::Wezterm),
    (App, Contains, "neovim", I::Neovim),
    (App, Contains, "nvim", I::Neovim),
    // Zed's app id, not a bare "zed": that is in "optimized" and "analyzed".
    (App, Contains, "dev.zed", I::Zed),
    (App, Contains, "code", I::VisualStudioCode),
    (App, Contains, "kitty", I::SquareTerminal),
    (App, Contains, "ghostty", I::SquareTerminal),
    (App, Contains, "foot", I::SquareTerminal),
    (App, Contains, "terminal", I::SquareTerminal),
    (App, Contains, "nautilus", I::Folder),
    (App, Contains, "thunar", I::Folder),
    (App, Contains, "dolphin", I::Folder),
    (App, Contains, "files", I::Folder),
    (Applet, Exact, "discord", I::Discord),
    (Applet, Exact, "vesktop", I::Discord),
    (Applet, Exact, "slack", I::Slack),
    (Applet, Exact, "telegram", I::Telegram),
    (Applet, Exact, "telegram-desktop", I::Telegram),
    (Applet, Exact, "spotify", I::Spotify),
    (Applet, Exact, "firefox", I::Firefox),
    (Applet, Exact, "chrome", I::Chrome),
    (Applet, Exact, "google-chrome", I::Chrome),
    (Applet, Exact, "chromium", I::Chrome),
    (Applet, Exact, "chromium-browser", I::Chrome),
    (Applet, Exact, "thunderbird", I::Thunderbird),
    (Applet, Exact, "1password", I::OnePassword),
    (Applet, Exact, "bitwarden", I::Bitwarden),
    (Applet, Exact, "dropbox", I::Dropbox),
    (Applet, Exact, "nextcloud", I::Nextcloud),
    (Applet, Exact, "syncthing", I::Syncthing),
    (Applet, Exact, "syncthingtray", I::Syncthing),
    (Applet, Exact, "nm-applet", I::Wifi),
    (Applet, Exact, "network-manager", I::Wifi),
    (Applet, Exact, "network-manager-applet", I::Wifi),
    (Applet, Exact, "blueman", I::Bluetooth),
    (Applet, Exact, "blueman-applet", I::Bluetooth),
    (Applet, Exact, "blueman-tray", I::Bluetooth),
    (Applet, Exact, "pasystray", I::Volume),
    (Applet, Exact, "pavucontrol", I::Volume),
    (Applet, Exact, "udiskie", I::HardDrive),
    (Applet, Exact, "flameshot", I::Camera),
    (Applet, Exact, "kdeconnect", I::Kde),
    (Applet, Exact, "kdeconnectd", I::Kde),
    (Applet, Exact, "kde connect indicator", I::Kde),
    (Applet, Exact, "tailscale", I::Tailscale),
    (Applet, Exact, "tailscale-systray", I::Tailscale),
    (Applet, Exact, "remmina", I::ScreenShare),
    (Applet, Exact, "org.remmina.remmina", I::ScreenShare),
    (Applet, Exact, "org.remmina.remmina-status", I::ScreenShare),
    (Applet, Exact, "remmina-icon", I::ScreenShare),
    (Applet, Exact, "network", I::Wifi),
    (Applet, Exact, "network-wireless", I::Wifi),
    (Applet, Exact, "bluetooth", I::Bluetooth),
    (Applet, Exact, "bluetooth-active", I::Bluetooth),
    (Applet, Exact, "audio", I::Volume),
    (Applet, Exact, "audio-volume-high", I::Volume),
    (Applet, Exact, "battery", I::BatteryFull),
    (Applet, Exact, "battery-full", I::BatteryFull),
    // Go apps like Tailscale register as `systray_<pid>`.
    (Applet, Contains, "systray_", I::Network),
    (Applet, Contains, "network", I::Wifi),
    (Applet, Contains, "wifi", I::Wifi),
    (Applet, Contains, "nm-", I::Wifi),
    (Applet, Contains, "bluetooth", I::Bluetooth),
    (Applet, Contains, "blue", I::Bluetooth),
    (Applet, Contains, "audio", I::Volume),
    (Applet, Contains, "volume", I::Volume),
    (Applet, Contains, "pulse", I::Volume),
    (Applet, Contains, "battery", I::BatteryFull),
    (Applet, Contains, "power", I::BatteryFull),
    (Applet, Contains, "vpn", I::Network),
    (Applet, Contains, "cloud", I::Cloud),
    (Applet, Contains, "sync", I::Cloud),
    (Applet, Contains, "remote", I::ScreenShare),
    (Applet, Contains, "remmina", I::ScreenShare),
    // BlueZ icon names first: the device's own word beats its name.
    (Device, Exact, "audio-headset", I::Headphones),
    (Device, Exact, "audio-headphones", I::Headphones),
    (Device, Exact, "audio-card", I::Volume),
    (Device, Exact, "audio-speakers", I::Volume),
    (Device, Exact, "input-mouse", I::Mouse),
    (Device, Exact, "input-keyboard", I::Keyboard),
    (Device, Exact, "input-gaming", I::Gamepad),
    (Device, Exact, "phone", I::Phone),
    (Device, Contains, "airpod", I::Headphones),
    (Device, Contains, "headphone", I::Headphones),
    (Device, Contains, "headset", I::Headphones),
    (Device, Contains, "buds", I::Headphones),
    (Device, Contains, "mouse", I::Mouse),
    (Device, Contains, "keyboard", I::Keyboard),
    (Device, Contains, "speaker", I::Volume),
    (Device, Contains, "soundbar", I::Volume),
    (Device, Contains, "phone", I::Phone),
    (Device, Contains, "android", I::Phone),
    (Device, Contains, "watch", I::Clock),
    (Device, Contains, "controller", I::Gamepad),
    (Device, Contains, "gamepad", I::Gamepad),
];

/// The icon that BlueZ names for `device`, else one for its name.
pub fn device_icon(device: &BluetoothDevice) -> IconName {
    let icon_name = device.icon.as_deref().unwrap_or_default();
    icon(&[Device], &[icon_name, &device.name], I::Bluetooth)
}

/// The icon for the first of `keys` that a row of `kinds` names: exact rows
/// over every key first, then substring rows.
pub fn icon(kinds: &[Kind], keys: &[&str], fallback: IconName) -> IconName {
    // Every name is ASCII lowercase, so an ASCII fold matches without a copy.
    let hit = |row, key: &str, name: &str| match row {
        Exact => key.eq_ignore_ascii_case(name),
        Contains => key
            .as_bytes()
            .windows(name.len())
            .any(|w| w.eq_ignore_ascii_case(name.as_bytes())),
    };
    [Exact, Contains]
        .into_iter()
        .find_map(|style| {
            keys.iter().find_map(|key| {
                NAMES.iter().find_map(|&(kind, row, name, icon)| {
                    (row == style && kinds.contains(&kind) && hit(row, key, name)).then_some(icon)
                })
            })
        })
        .unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bluez_icon_wins_over_the_name() {
        let device = |bluez: &str, name: &str| icon(&[Device], &[bluez, name], IconName::Bluetooth);
        assert_eq!(device("audio-headset", "WH-1000XM4"), IconName::Headphones);
        assert_eq!(device("input-keyboard", "Studio Mouse"), IconName::Keyboard);
        assert_eq!(device("", "MX Master Mouse"), IconName::Mouse);
        assert_eq!(device("", "Studio Headset"), IconName::Headphones);
        assert_eq!(device("computer", "Desk"), IconName::Bluetooth);
    }

    #[test]
    fn window_titles_skip_the_tray_words() {
        let window = |haystack: &str| icon(&[App], &[haystack], IconName::Globe);
        assert_eq!(window("obsidian power plan"), IconName::Globe);
        assert_eq!(window("dev.zed.zed code.rs"), IconName::Zed);
        assert_eq!(
            icon(&[App, Applet], &["power-applet"], IconName::Circle),
            IconName::BatteryFull
        );
    }
}
