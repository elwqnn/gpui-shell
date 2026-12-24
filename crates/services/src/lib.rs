//! Services for system integration via D-Bus and other interfaces.
//!
//! This crate provides reactive services for monitoring and controlling
//! system components like battery, power profiles, compositor, audio, network, etc.

pub mod applications;
pub mod audio;
pub mod bluetooth;
pub mod brightness;
pub mod bus;
pub mod cache;
pub mod capture;
pub mod clipboard;
pub mod compositor;
pub mod core;
pub mod extensions;
pub mod files;
pub mod jobs;
pub mod latest;
pub mod lifecycle;
mod memory;
pub mod mpris;
pub mod network;
#[allow(clippy::too_many_arguments)]
// zbus's `#[interface(proxy(..))]` expands `notify` into a generated proxy method clippy flags
pub mod notification;
mod percent;
pub mod privacy;
pub mod process;
pub mod recent;
pub mod session;
pub mod status;
pub mod sysinfo;
pub mod themes;
pub mod tray;
pub mod upower;
pub mod wallpaper;
pub mod watcher;
pub mod widgets;

pub use applications::{Application, ApplicationsService, Target};
pub use audio::{AudioCommand, AudioData, AudioDevice, AudioSubscriber};
pub use bluetooth::{
    BluetoothCommand, BluetoothData, BluetoothDevice, BluetoothState, BluetoothSubscriber,
};
pub use brightness::{BrightnessCommand, BrightnessData, BrightnessSubscriber};
pub use clipboard::{ClipContent, ClipEntry, ClipboardCommand, ClipboardData, ClipboardSubscriber};
pub use compositor::{
    CompositorBackend, CompositorCommand, CompositorState, CompositorSubscriber, Monitor, Window,
    WindowGeometry, Workspace,
};
pub use core::ServiceCore;
pub use jobs::JobQueue;
pub use latest::{Latest, Ticket, debounce, timed};
pub use lifecycle::{Lifecycle, ManagedService, RunToken, ServiceMode};
pub use mpris::{
    LastPlayer, MprisCommand, MprisData, MprisPlayerData, MprisPlayerMetadata, MprisSubscriber,
    PlaybackPosition, PlaybackStatus, PlayerCommand,
};
pub use network::{
    AccessPoint, ActiveConnectionInfo, ConnectivityState, DeviceState, DeviceType, NetworkCommand,
    NetworkData, NetworkSubscriber, VpnProfile, WifiAttempt, WifiAttemptStatus,
};
pub use notification::{
    LocalSlot, Notification, NotificationCommand, NotificationData, NotificationSubscriber, Urgency,
};
pub use percent::Percent;
pub use privacy::{ApplicationNode, Media, PrivacyData, PrivacySubscriber};
pub use recent::Recent;
pub use session::{SessionCommand, SessionData, SessionSubscriber, SessionSwitch};
pub use status::ServiceStatus;
pub use sysinfo::{DiskInfo, NetworkInfo, Sample as SysInfoSample, SysInfoData, SysInfoSubscriber};
pub use themes::{
    Base16Palette, Base16Scheme, PROVIDERS as THEME_PROVIDERS, ThemeProvider, ThemeRepository,
    load_stylix_scheme,
};
pub use tray::{
    MenuLayout, MenuLayoutProps, TrayCommand, TrayData, TrayIcon, TrayItem, TraySubscriber,
};
pub use upower::{
    BatteryData, BatteryLevel, BatteryState, ChargeLimit, PowerProfile, UPowerCommand, UPowerData,
    UPowerSubscriber, WarningLevel,
};
pub use wallpaper::{WallpaperCommand, WallpaperData, WallpaperEngine, WallpaperSubscriber};
pub use watcher::FileWatcher;
pub use widgets::{WidgetsCommand, WidgetsState, WidgetsSubscriber};
