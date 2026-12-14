//! UPower service for battery and power profile monitoring.
//!
//! This module provides an event-driven subscriber for monitoring battery status
//! and power profiles via D-Bus. It uses `futures_signals` for reactive state
//! management and supports both read and write operations.

pub mod dbus;

use std::time::Duration;

use anyhow::Result;
use futures_signals::signal::Mutable;
use futures_util::StreamExt;
use futures_util::stream::select_all;
use tracing::{debug, info, warn};
use zbus::Connection;

use crate::Percent;
use crate::core::{MutableExt, snapshot_then_listen, watch_property};
use crate::lifecycle::{Lifecycle, ManagedService};
pub use dbus::{BatteryState, DeviceType, WarningLevel};
use dbus::{DeviceProxy, PowerProfilesProxy, UPowerService};

/// Power profile (performance/balanced/power-saver).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerProfile {
    #[default]
    Balanced,
    Performance,
    PowerSaver,
    Unknown,
}

impl From<&str> for PowerProfile {
    fn from(s: &str) -> Self {
        match s {
            "balanced" => PowerProfile::Balanced,
            "performance" => PowerProfile::Performance,
            "power-saver" => PowerProfile::PowerSaver,
            _ => PowerProfile::Unknown,
        }
    }
}

impl PowerProfile {
    /// Get the D-Bus string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            PowerProfile::Balanced => "balanced",
            PowerProfile::Performance => "performance",
            PowerProfile::PowerSaver => "power-saver",
            PowerProfile::Unknown => "unknown",
        }
    }

    /// Cycle to the next power profile.
    pub fn next(&self) -> Self {
        match self {
            PowerProfile::Balanced => PowerProfile::Performance,
            PowerProfile::Performance => PowerProfile::PowerSaver,
            PowerProfile::PowerSaver => PowerProfile::Balanced,
            PowerProfile::Unknown => PowerProfile::Balanced,
        }
    }

    /// Get a human-readable label.
    pub fn label(&self) -> &'static str {
        match self {
            PowerProfile::Balanced => "Balanced",
            PowerProfile::Performance => "Performance",
            PowerProfile::PowerSaver => "Power Saver",
            PowerProfile::Unknown => "Unknown",
        }
    }
}

/// How close a battery is to running out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryLevel {
    Critical,
    Low,
    Normal,
}

impl BatteryLevel {
    /// UPower's default thresholds, for a charge with no warning level of its own.
    pub fn from_percent(percent: u8) -> Self {
        match percent {
            0..=5 => Self::Critical,
            6..=20 => Self::Low,
            _ => Self::Normal,
        }
    }
}

/// Battery data from UPower.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BatteryData {
    /// Charge percentage (0-100).
    pub percentage: u8,
    /// Current charging/discharging state.
    pub state: BatteryState,
    /// Time remaining until empty (when discharging).
    pub time_to_empty: Option<Duration>,
    /// Time remaining until full (when charging).
    pub time_to_full: Option<Duration>,
    /// Battery health as capacity percentage.
    pub capacity: Option<f64>,
    /// Battery temperature in Celsius.
    pub temperature: Option<f64>,
    /// Energy rate in Watts (positive = discharging, negative = charging).
    pub energy_rate: Option<f64>,
    /// Warning level from UPower.
    pub warning_level: WarningLevel,
    /// Icon name suggested by UPower.
    pub icon_name: String,
}

impl BatteryData {
    /// Check if the battery is currently charging.
    pub fn is_charging(&self) -> bool {
        matches!(
            self.state,
            BatteryState::Charging | BatteryState::PendingCharge
        )
    }

    /// Check if the battery is fully charged.
    pub fn is_full(&self) -> bool {
        matches!(self.state, BatteryState::FullyCharged)
    }

    /// UPower's warning level, or the charge when UPower reports none.
    pub fn level(&self) -> BatteryLevel {
        match self.warning_level {
            WarningLevel::Critical | WarningLevel::Action => BatteryLevel::Critical,
            WarningLevel::Low => BatteryLevel::Low,
            WarningLevel::None | WarningLevel::Discharging => BatteryLevel::Normal,
            // Charging never colours (D4).
            WarningLevel::Unknown if self.is_charging() => BatteryLevel::Normal,
            WarningLevel::Unknown => BatteryLevel::from_percent(self.percentage),
        }
    }
}

/// Battery charge limit, on hardware that supports one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeLimit {
    pub enabled: bool,
    /// Percentage charging stops at.
    pub end_threshold: Option<u8>,
}

/// Complete UPower service data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UPowerData {
    /// Battery data (None if no battery present).
    pub battery: Option<BatteryData>,
    /// Current power profile.
    pub power_profile: PowerProfile,
    /// Whether power profiles daemon is available.
    pub power_profiles_available: bool,
    /// Whether running on battery power; `None` when UPower can't tell.
    /// Unlike the battery state, it doesn't flip when charging pauses.
    pub on_battery: Option<bool>,
    /// Whether the lid is closed (if applicable).
    pub lid_closed: Option<bool>,
    /// `None` when no battery supports a charge limit.
    pub charge_limit: Option<ChargeLimit>,
}

impl UPowerData {
    /// Initialize data from D-Bus.
    async fn init(conn: &Connection) -> Result<Self> {
        let upower = UPowerService::new(conn).await?;

        // Get display device (composite battery)
        let device = upower.get_display_device().await?;
        let device_proxy = DeviceProxy::builder(conn)
            .path(device.inner().path())?
            .build()
            .await?;

        // Check if battery is present
        let battery = if device_proxy.is_present().await.unwrap_or(false) {
            Some(Self::fetch_battery_data(&device_proxy).await)
        } else {
            None
        };

        // Get power profile if available
        let (power_profile, power_profiles_available) = match PowerProfilesProxy::new(conn).await {
            Ok(pp) => {
                let profile = pp
                    .active_profile()
                    .await
                    .map(|s| PowerProfile::from(s.as_str()))
                    .unwrap_or_default();
                (profile, true)
            }
            Err(_) => (PowerProfile::default(), false),
        };

        // Get system power state
        let on_battery = upower.on_battery().await.ok();
        let lid_closed = if upower.lid_is_present().await.unwrap_or(false) {
            Some(upower.lid_is_closed().await.unwrap_or(false))
        } else {
            None
        };

        let charge_limit = match charge_limit_device(conn).await {
            Some(device) => Self::fetch_charge_limit(&device).await,
            None => None,
        };

        Ok(Self {
            battery,
            power_profile,
            power_profiles_available,
            on_battery,
            lid_closed,
            charge_limit,
        })
    }

    async fn fetch_charge_limit(device: &DeviceProxy<'_>) -> Option<ChargeLimit> {
        let enabled = device.charge_threshold_enabled().await.ok()?;
        let end_threshold = device
            .charge_end_threshold()
            .await
            .ok()
            .filter(|t| (1..=100).contains(t))
            .map(|t| t as u8);
        Some(ChargeLimit {
            enabled,
            end_threshold,
        })
    }

    /// Fetch battery data from device proxy.
    async fn fetch_battery_data(device: &DeviceProxy<'_>) -> BatteryData {
        let percentage = Percent::new(device.percentage().await.unwrap_or(0.0)).round();
        let state = device.state().await.unwrap_or_default();

        let time_to_empty = device
            .time_to_empty()
            .await
            .ok()
            .filter(|&t| t > 0)
            .map(|t| Duration::from_secs(t as u64));

        let time_to_full = device
            .time_to_full()
            .await
            .ok()
            .filter(|&t| t > 0)
            .map(|t| Duration::from_secs(t as u64));

        let capacity = device.capacity().await.ok().filter(|&c| c > 0.0);
        let temperature = device.temperature().await.ok().filter(|&t| t > 0.0);
        let energy_rate = device.energy_rate().await.ok().filter(|&r| r != 0.0);
        let warning_level = device.warning_level().await.unwrap_or_default();
        let icon_name = device.icon_name().await.unwrap_or_default();

        BatteryData {
            percentage,
            state,
            time_to_empty,
            time_to_full,
            capacity,
            temperature,
            energy_rate,
            warning_level,
            icon_name,
        }
    }
}

crate::memory::heap_size!(BatteryData { icon_name });
crate::memory::heap_size!(UPowerData { battery });

/// Commands for controlling the UPower service.
#[derive(Debug, Clone)]
pub enum UPowerCommand {
    /// Set a specific power profile.
    SetPowerProfile(PowerProfile),
    /// Cycle to the next power profile.
    CyclePowerProfile,
    /// Turn the battery charge limit on or off.
    SetChargeLimit(bool),
    /// Refresh battery data.
    Refresh,
}

/// The laptop battery that supports a charge limit, if any. The display
/// device is a composite and never does.
async fn charge_limit_device(conn: &Connection) -> Option<DeviceProxy<'static>> {
    let upower = UPowerService::new(conn).await.ok()?;
    for path in upower.enumerate_devices().await.ok()? {
        let Ok(builder) = DeviceProxy::builder(conn).path(path) else {
            continue;
        };
        let Ok(device) = builder.build().await else {
            continue;
        };
        let is_system_battery = device.device_type().await.ok() == Some(DeviceType::Battery)
            && device.power_supply().await.unwrap_or(false);
        // Errors on UPower without charge threshold support.
        if is_system_battery && device.charge_threshold_supported().await.unwrap_or(false) {
            return Some(device);
        }
    }
    None
}

/// Event-driven UPower subscriber.
///
/// This subscriber monitors battery status and power profiles via D-Bus signals,
/// providing reactive state updates through `futures_signals`.
#[derive(Debug, Clone, Default)]
pub struct UPowerSubscriber {
    core: crate::ServiceCore<UPowerData, UPowerCommand>,
}

impl std::ops::Deref for UPowerSubscriber {
    type Target = crate::ServiceCore<UPowerData, UPowerCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl UPowerSubscriber {
    /// Create a new UPower subscriber. Monitoring starts with
    /// [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }

    async fn execute(&self, command: UPowerCommand) -> Result<()> {
        match command {
            UPowerCommand::SetPowerProfile(profile) => {
                self.set_power_profile(profile).await?;
            }
            UPowerCommand::CyclePowerProfile => {
                // Ask the daemon rather than the cache: a second click queued
                // behind the first must not see the profile it is replacing.
                let conn = crate::bus::system().await?;
                let current = PowerProfilesProxy::new(&conn)
                    .await?
                    .active_profile()
                    .await?;
                self.set_power_profile(PowerProfile::from(current.as_str()).next())
                    .await?;
            }
            UPowerCommand::SetChargeLimit(enabled) => {
                let conn = crate::bus::system().await?;
                let device = charge_limit_device(&conn)
                    .await
                    .ok_or_else(|| anyhow::anyhow!("No battery supports a charge limit"))?;
                device.enable_charge_threshold(enabled).await?;
                debug!("Set charge limit: {}", enabled);
                // Some kernels apply it without a PropertiesChanged.
                self.data.update_if_changed(|data| {
                    if let Some(limit) = data.charge_limit.as_mut() {
                        limit.enabled = enabled;
                    }
                });
            }
            UPowerCommand::Refresh => {
                self.refresh().await?;
            }
        }
        Ok(())
    }

    /// Set the power profile.
    async fn set_power_profile(&self, profile: PowerProfile) -> Result<()> {
        let conn = crate::bus::system().await?;
        let pp = PowerProfilesProxy::new(&conn).await?;
        pp.set_active_profile(profile.as_str()).await?;
        debug!("Set power profile to: {:?}", profile);
        Ok(())
    }

    /// Refresh all data from D-Bus.
    async fn refresh(&self) -> Result<()> {
        let conn = crate::bus::system().await?;
        let new_data = UPowerData::init(&conn).await?;
        self.data.update_if_changed(|d| *d = new_data);
        debug!("Refreshed UPower data");
        Ok(())
    }
}

/// Apply a battery property; with no battery there is nothing to update.
fn battery<V>(apply: fn(&mut BatteryData, V)) -> impl Fn(&mut UPowerData, V) + Clone {
    move |data, value| {
        if let Some(battery) = data.battery.as_mut() {
            apply(battery, value);
        }
    }
}

fn seconds(value: i64) -> Option<Duration> {
    (value > 0).then(|| Duration::from_secs(value as u64))
}

/// Follow UPower until the battery comes or goes (`Ok`) or the bus goes
/// (`Err`). Each handler writes only on a real change.
async fn listen(data: &Mutable<UPowerData>, conn: &Connection) -> Result<()> {
    let upower = UPowerService::new(conn).await?;
    let device = upower.get_display_device().await?;
    let device = DeviceProxy::builder(conn)
        .path(device.inner().path())?
        .build()
        .await?;

    let mut streams = vec![
        watch_property(
            data,
            device.receive_percentage_changed().await,
            battery(|b, value: f64| b.percentage = Percent::new(value).round()),
        ),
        watch_property(
            data,
            device.receive_state_changed().await,
            battery(|b, value| b.state = value),
        ),
        watch_property(
            data,
            device.receive_time_to_empty_changed().await,
            battery(|b, value| b.time_to_empty = seconds(value)),
        ),
        watch_property(
            data,
            device.receive_time_to_full_changed().await,
            battery(|b, value| b.time_to_full = seconds(value)),
        ),
        watch_property(
            data,
            device.receive_warning_level_changed().await,
            battery(|b, value| b.warning_level = value),
        ),
        watch_property(
            data,
            upower.receive_on_battery_changed().await,
            |data, value| data.on_battery = Some(value),
        ),
    ];

    match PowerProfilesProxy::new(conn).await {
        Ok(pp) => streams.push(watch_property(
            data,
            pp.receive_active_profile_changed().await,
            |data, value: String| data.power_profile = PowerProfile::from(value.as_str()),
        )),
        Err(e) => warn!("PowerProfiles not available: {}", e),
    }

    if let Some(device) = charge_limit_device(conn).await {
        streams.push(watch_property(
            data,
            device.receive_charge_threshold_enabled_changed().await,
            |data, value| {
                if let Some(limit) = data.charge_limit.as_mut() {
                    limit.enabled = value;
                }
            },
        ));
    }

    let mut presence = device.receive_is_present_changed().await;
    let mut events = select_all(streams);
    loop {
        tokio::select! {
            // The stream opens with the current value: only a flip counts.
            Some(change) = presence.next() => {
                let present = change.get().await.unwrap_or(false);
                if present != data.lock_ref().battery.is_some() {
                    debug!("Battery presence changed");
                    return Ok(());
                }
            }
            Some(()) = events.next() => {}
            else => anyhow::bail!("UPower event streams ended"),
        }
    }
}

impl ManagedService for UPowerSubscriber {
    fn name(&self) -> &'static str {
        "UPower"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    fn start(&self) {
        let data = self.data.clone();
        self.begin(self.clone(), |this, command, _| async move {
            this.execute(command).await
        })
        .supervise(self.name(), move |token| {
            let data = data.clone();
            async move {
                info!("UPower subscriber started");
                let conn = crate::bus::system().await?;
                let (data, conn) = (&data, &conn);
                snapshot_then_listen(
                    data,
                    &token,
                    || UPowerData::init(conn),
                    || listen(data, conn),
                )
                .await
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_falls_back_to_the_charge() {
        let battery = |warning_level, percentage| BatteryData {
            warning_level,
            percentage,
            ..Default::default()
        };
        assert_eq!(battery(WarningLevel::Low, 80).level(), BatteryLevel::Low);
        assert_eq!(battery(WarningLevel::None, 3).level(), BatteryLevel::Normal);
        assert_eq!(
            battery(WarningLevel::Unknown, 5).level(),
            BatteryLevel::Critical
        );
        assert_eq!(
            battery(WarningLevel::Unknown, 20).level(),
            BatteryLevel::Low
        );
        assert_eq!(
            battery(WarningLevel::Unknown, 21).level(),
            BatteryLevel::Normal
        );
        let charging = BatteryData {
            state: BatteryState::Charging,
            ..battery(WarningLevel::Unknown, 3)
        };
        assert_eq!(charging.level(), BatteryLevel::Normal);
    }
}
