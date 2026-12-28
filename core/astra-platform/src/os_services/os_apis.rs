//! Open/Closed OS API ports for recreating native system apps (Clock, Settings,
//! Reminders, Notes, Files, Control Center) across macOS, iOS, Android, and Windows.
//!
//! Each trait defines a clean Strategy boundary that OS backend crates implement
//! using native APIs (`UNUserNotificationCenter`, `IOPMAssertion`, `AlarmManager`,
//! `WinRT`, etc.) while [`MockOsBackend`] provides a deterministic in-memory
//! strategy for headless testing and rapid prototyping.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Structured error returned by OS capability calls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OsApiError {
    PermissionDenied(String),
    Unsupported(String),
    InvalidArgument(String),
    NotFound(String),
    BackendFailure(String),
}

/// System sound cue for alarms, timers, and subtle UI feedback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemSound {
    Alarm,
    TimerDone,
    Chime,
    Tick,
    Custom(String),
}

/// Declarative recurring or one-shot alarm specification (Clock app).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlarmSpec {
    pub id: String,
    pub label: String,
    /// Hour in 24h format (`0..=23`).
    pub hour: u8,
    /// Minute (`0..=59`).
    pub minute: u8,
    /// Weekday bitmask (`bit 0 = Mon .. bit 6 = Sun`; `0` = one-shot).
    pub repeat_days_mask: u8,
    pub enabled: bool,
    pub snooze_minutes: u8,
    pub sound: SystemSound,
}

/// Active countdown timer record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerSpec {
    pub id: String,
    pub label: String,
    pub duration_secs: u64,
    pub sound: SystemSound,
}

/// OCP Strategy port for system clock, timezones, alarms, timers, and alert sounds.
pub trait ClockAlarmPort {
    fn now_unix_secs(&self) -> u64;
    fn local_utc_offset_secs(&self) -> i32;
    fn time_zone_id(&self) -> String;
    fn schedule_alarm(&mut self, alarm: AlarmSpec) -> Result<String, OsApiError>;
    fn cancel_alarm(&mut self, id: &str) -> bool;
    fn list_alarms(&self) -> Vec<AlarmSpec>;
    fn schedule_timer(&mut self, timer: TimerSpec) -> Result<(), OsApiError>;
    fn cancel_timer(&mut self, id: &str) -> bool;
    fn list_timers(&self) -> Vec<TimerSpec>;
    fn play_system_sound(&mut self, sound: &SystemSound) -> Result<(), OsApiError>;
}

/// Handle representing an active OS sleep-prevention assertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WakeLockId(pub u64);

/// Device battery and thermal/power snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BatteryStatus {
    pub percent: f32,
    pub charging: bool,
    pub low_power_mode: bool,
}

/// OCP Strategy port for battery state and sleep/idle wake locks
/// (`IOPMAssertion` on macOS, `isIdleTimerDisabled` on iOS, `WakeLock` on Android,
/// `SetThreadExecutionState` on Windows).
pub trait PowerSleepPort {
    fn battery_status(&self) -> BatteryStatus;
    fn acquire_wake_lock(&mut self, reason: &str) -> Result<WakeLockId, OsApiError>;
    fn release_wake_lock(&mut self, id: WakeLockId) -> bool;
}

/// OCP Strategy port for system volume, display brightness, and Focus/DND state.
pub trait SystemSettingsPort {
    fn volume(&self) -> f32;
    fn set_volume(&mut self, level: f32) -> Result<(), OsApiError>;
    fn brightness(&self) -> f32;
    fn set_brightness(&mut self, level: f32) -> Result<(), OsApiError>;
    fn do_not_disturb(&self) -> bool;
    fn set_do_not_disturb(&mut self, enabled: bool) -> Result<(), OsApiError>;
}

/// OCP Strategy port for Dock / taskbar icon badges and menu bar / tray status text
/// (e.g., displaying a live `"04:59"` timer countdown in the macOS menu bar).
pub trait AppBadgeTrayPort {
    fn set_badge_count(&mut self, count: Option<u32>);
    fn set_status_bar_text(&mut self, text: Option<&str>);
}

/// OCP Strategy port for opening URLs, OS Settings panes, or revealing files in Finder/Explorer.
pub trait SystemLauncherPort {
    fn open_url(&mut self, url: &str) -> Result<(), OsApiError>;
    fn open_system_settings(&mut self, pane: &str) -> Result<(), OsApiError>;
    fn reveal_in_file_manager(&mut self, path: &str) -> Result<(), OsApiError>;
}

/// Deterministic in-memory implementation of all system app OS ports for testing,
/// headless simulation, and cross-platform development.
#[derive(Debug, Clone)]
pub struct MockOsBackend {
    pub now_secs: u64,
    pub utc_offset_secs: i32,
    pub time_zone: String,
    pub alarms: BTreeMap<String, AlarmSpec>,
    pub timers: BTreeMap<String, TimerSpec>,
    pub played_sounds: Vec<SystemSound>,
    pub battery: BatteryStatus,
    pub wake_locks: BTreeMap<WakeLockId, String>,
    next_wake_lock: u64,
    pub volume_level: f32,
    pub brightness_level: f32,
    pub dnd_enabled: bool,
    pub badge_count: Option<u32>,
    pub status_bar_text: Option<String>,
    pub launched_actions: Vec<String>,
}

impl Default for MockOsBackend {
    fn default() -> Self {
        Self {
            now_secs: 1_760_000_000,
            utc_offset_secs: 0,
            time_zone: "UTC".into(),
            alarms: BTreeMap::new(),
            timers: BTreeMap::new(),
            played_sounds: Vec::new(),
            battery: BatteryStatus {
                percent: 0.85,
                charging: false,
                low_power_mode: false,
            },
            wake_locks: BTreeMap::new(),
            next_wake_lock: 1,
            volume_level: 0.7,
            brightness_level: 0.8,
            dnd_enabled: false,
            badge_count: None,
            status_bar_text: None,
            launched_actions: Vec::new(),
        }
    }
}

impl ClockAlarmPort for MockOsBackend {
    fn now_unix_secs(&self) -> u64 {
        self.now_secs
    }

    fn local_utc_offset_secs(&self) -> i32 {
        self.utc_offset_secs
    }

    fn time_zone_id(&self) -> String {
        self.time_zone.clone()
    }

    fn schedule_alarm(&mut self, alarm: AlarmSpec) -> Result<String, OsApiError> {
        if alarm.hour > 23 || alarm.minute > 59 {
            return Err(OsApiError::InvalidArgument("invalid alarm time".into()));
        }
        let id = alarm.id.clone();
        self.alarms.insert(id.clone(), alarm);
        Ok(id)
    }

    fn cancel_alarm(&mut self, id: &str) -> bool {
        self.alarms.remove(id).is_some()
    }

    fn list_alarms(&self) -> Vec<AlarmSpec> {
        self.alarms.values().cloned().collect()
    }

    fn schedule_timer(&mut self, timer: TimerSpec) -> Result<(), OsApiError> {
        if timer.duration_secs == 0 {
            return Err(OsApiError::InvalidArgument("timer duration must be > 0".into()));
        }
        self.timers.insert(timer.id.clone(), timer);
        Ok(())
    }

    fn cancel_timer(&mut self, id: &str) -> bool {
        self.timers.remove(id).is_some()
    }

    fn list_timers(&self) -> Vec<TimerSpec> {
        self.timers.values().cloned().collect()
    }

    fn play_system_sound(&mut self, sound: &SystemSound) -> Result<(), OsApiError> {
        self.played_sounds.push(sound.clone());
        Ok(())
    }
}

impl PowerSleepPort for MockOsBackend {
    fn battery_status(&self) -> BatteryStatus {
        self.battery
    }

    fn acquire_wake_lock(&mut self, reason: &str) -> Result<WakeLockId, OsApiError> {
        let id = WakeLockId(self.next_wake_lock);
        self.next_wake_lock += 1;
        self.wake_locks.insert(id, reason.to_string());
        Ok(id)
    }

    fn release_wake_lock(&mut self, id: WakeLockId) -> bool {
        self.wake_locks.remove(&id).is_some()
    }
}

impl SystemSettingsPort for MockOsBackend {
    fn volume(&self) -> f32 {
        self.volume_level
    }

    fn set_volume(&mut self, level: f32) -> Result<(), OsApiError> {
        self.volume_level = level.clamp(0.0, 1.0);
        Ok(())
    }

    fn brightness(&self) -> f32 {
        self.brightness_level
    }

    fn set_brightness(&mut self, level: f32) -> Result<(), OsApiError> {
        self.brightness_level = level.clamp(0.0, 1.0);
        Ok(())
    }

    fn do_not_disturb(&self) -> bool {
        self.dnd_enabled
    }

    fn set_do_not_disturb(&mut self, enabled: bool) -> Result<(), OsApiError> {
        self.dnd_enabled = enabled;
        Ok(())
    }
}

impl AppBadgeTrayPort for MockOsBackend {
    fn set_badge_count(&mut self, count: Option<u32>) {
        self.badge_count = count;
    }

    fn set_status_bar_text(&mut self, text: Option<&str>) {
        self.status_bar_text = text.map(ToOwned::to_owned);
    }
}

impl SystemLauncherPort for MockOsBackend {
    fn open_url(&mut self, url: &str) -> Result<(), OsApiError> {
        self.launched_actions.push(format!("url:{url}"));
        Ok(())
    }

    fn open_system_settings(&mut self, pane: &str) -> Result<(), OsApiError> {
        self.launched_actions.push(format!("settings:{pane}"));
        Ok(())
    }

    fn reveal_in_file_manager(&mut self, path: &str) -> Result<(), OsApiError> {
        self.launched_actions.push(format!("reveal:{path}"));
        Ok(())
    }
}
