//! Cross-platform native alarm & timer dispatch drivers (OCP + Strategy).
//!
//! Write **one** Clock app in Astra UI and call [`ClockAlarmPort::schedule_alarm`] /
//! [`ClockAlarmPort::schedule_timer`]. [`CrossPlatformClockService`] delegates to
//! an open [`NativeAlarmDriver`] strategy for the active OS:
//! - **iOS**: `UNUserNotificationCenter` (`UNCalendarNotificationTrigger` + critical/time-sensitive sound)
//! - **Android**: `AlarmManager.setAlarmClock` + `USAGE_ALARM` high-importance channel (Doze-safe)
//! - **macOS**: `UNUserNotificationCenter` / `NSSound` alarm cue
//! - **Windows**: WinRT `ScheduledToastNotification` (`<toast scenario="alarm">` looping audio)

use super::os_apis::{AlarmSpec, ClockAlarmPort, OsApiError, SystemSound, TimerSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Target OS family for native alarm scheduling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NativeAlarmTarget {
    IOs,
    Android,
    MacOs,
    Windows,
    Custom,
}

/// Platform-native scheduling payload emitted by a [`NativeAlarmDriver`] for the
/// host FFI bridge (Swift/ObjC, Kotlin/JNI, WinRT) to register with the OS scheduler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeAlarmPayload {
    pub target: NativeAlarmTarget,
    /// Native OS API entrypoint (e.g., `"AlarmManager.setAlarmClock"`).
    pub api: String,
    /// Structured native payload (JSON, WinRT Toast XML, or trigger spec).
    pub payload: String,
    /// Whether this alarm requests OS Doze/DND bypass (alarm/critical priority).
    pub bypass_dnd: bool,
}

/// Open/Closed Strategy trait translating portable [`AlarmSpec`] / [`TimerSpec`]
/// into OS-native alarm scheduling calls.
pub trait NativeAlarmDriver {
    fn target(&self) -> NativeAlarmTarget;
    fn build_alarm_payload(&self, alarm: &AlarmSpec) -> Result<NativeAlarmPayload, OsApiError>;
    fn build_timer_payload(&self, timer: &TimerSpec) -> Result<NativeAlarmPayload, OsApiError>;
    fn cancel_native(&mut self, id: &str);
    fn ring_now(&mut self, sound: &SystemSound) -> Result<NativeAlarmPayload, OsApiError>;
}

/// iOS `UNUserNotificationCenter` / AlarmKit driver strategy.
#[derive(Debug, Default, Clone)]
pub struct IOsAlarmDriver {
    pub cancelled_ids: Vec<String>,
}

impl NativeAlarmDriver for IOsAlarmDriver {
    fn target(&self) -> NativeAlarmTarget {
        NativeAlarmTarget::IOs
    }

    fn build_alarm_payload(&self, alarm: &AlarmSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let sound_name = match &alarm.sound {
            SystemSound::Custom(s) => s.as_str(),
            _ => "defaultCritical",
        };
        let payload = format!(
            "{{\"id\":\"{}\",\"title\":\"{}\",\"hour\":{},\"minute\":{},\"repeat_mask\":{},\"interruption_level\":\"time-sensitive\",\"sound\":\"{}\",\"snooze_minutes\":{}}}",
            alarm.id, alarm.label, alarm.hour, alarm.minute, alarm.repeat_days_mask, sound_name, alarm.snooze_minutes
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::IOs,
            api: "UNUserNotificationCenter.add(UNCalendarNotificationTrigger)".into(),
            payload,
            bypass_dnd: true,
        })
    }

    fn build_timer_payload(&self, timer: &TimerSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let payload = format!(
            "{{\"id\":\"{}\",\"title\":\"{}\",\"time_interval_secs\":{},\"interruption_level\":\"time-sensitive\"}}",
            timer.id, timer.label, timer.duration_secs
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::IOs,
            api: "UNUserNotificationCenter.add(UNTimeIntervalNotificationTrigger)".into(),
            payload,
            bypass_dnd: true,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled_ids.push(id.to_string());
    }

    fn ring_now(&mut self, sound: &SystemSound) -> Result<NativeAlarmPayload, OsApiError> {
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::IOs,
            api: "AudioServicesPlayAlertSound".into(),
            payload: format!("{sound:?}"),
            bypass_dnd: true,
        })
    }
}

/// Android `AlarmManager.setAlarmClock` (Doze-exempt exact alarm) driver strategy.
#[derive(Debug, Default, Clone)]
pub struct AndroidAlarmDriver {
    pub cancelled_ids: Vec<String>,
}

impl NativeAlarmDriver for AndroidAlarmDriver {
    fn target(&self) -> NativeAlarmTarget {
        NativeAlarmTarget::Android
    }

    fn build_alarm_payload(&self, alarm: &AlarmSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let payload = format!(
            "{{\"id\":\"{}\",\"label\":\"{}\",\"hour\":{},\"minute\":{},\"repeat_mask\":{},\"channel\":\"astra_alarms\",\"audio_usage\":\"USAGE_ALARM\",\"exact_allow_while_idle\":true}}",
            alarm.id, alarm.label, alarm.hour, alarm.minute, alarm.repeat_days_mask
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::Android,
            api: "AlarmManager.setAlarmClock".into(),
            payload,
            bypass_dnd: true,
        })
    }

    fn build_timer_payload(&self, timer: &TimerSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let payload = format!(
            "{{\"id\":\"{}\",\"label\":\"{}\",\"trigger_after_ms\":{},\"channel\":\"astra_timers\",\"audio_usage\":\"USAGE_ALARM\"}}",
            timer.id,
            timer.label,
            timer.duration_secs.saturating_mul(1000)
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::Android,
            api: "AlarmManager.setExactAndAllowWhileIdle".into(),
            payload,
            bypass_dnd: true,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled_ids.push(id.to_string());
    }

    fn ring_now(&mut self, sound: &SystemSound) -> Result<NativeAlarmPayload, OsApiError> {
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::Android,
            api: "RingtoneManager.TYPE_ALARM".into(),
            payload: format!("{sound:?}"),
            bypass_dnd: true,
        })
    }
}

/// macOS `UNUserNotificationCenter` + `NSSound` alarm driver strategy.
#[derive(Debug, Default, Clone)]
pub struct MacOsAlarmDriver {
    pub cancelled_ids: Vec<String>,
}

impl NativeAlarmDriver for MacOsAlarmDriver {
    fn target(&self) -> NativeAlarmTarget {
        NativeAlarmTarget::MacOs
    }

    fn build_alarm_payload(&self, alarm: &AlarmSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let payload = format!(
            "{{\"id\":\"{}\",\"title\":\"{}\",\"hour\":{},\"minute\":{},\"repeat_mask\":{},\"sound\":\"defaultCritical\"}}",
            alarm.id, alarm.label, alarm.hour, alarm.minute, alarm.repeat_days_mask
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::MacOs,
            api: "UNUserNotificationCenter.add(UNCalendarNotificationTrigger)".into(),
            payload,
            bypass_dnd: true,
        })
    }

    fn build_timer_payload(&self, timer: &TimerSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let payload = format!(
            "{{\"id\":\"{}\",\"title\":\"{}\",\"time_interval_secs\":{},\"sound\":\"defaultCritical\"}}",
            timer.id, timer.label, timer.duration_secs
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::MacOs,
            api: "UNUserNotificationCenter.add(UNTimeIntervalNotificationTrigger)".into(),
            payload,
            bypass_dnd: true,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled_ids.push(id.to_string());
    }

    fn ring_now(&mut self, sound: &SystemSound) -> Result<NativeAlarmPayload, OsApiError> {
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::MacOs,
            api: "NSSound.play".into(),
            payload: format!("{sound:?}"),
            bypass_dnd: true,
        })
    }
}

/// Windows WinRT `ScheduledToastNotification` (`scenario="alarm"`) driver strategy.
#[derive(Debug, Default, Clone)]
pub struct WindowsAlarmDriver {
    pub cancelled_ids: Vec<String>,
}

impl NativeAlarmDriver for WindowsAlarmDriver {
    fn target(&self) -> NativeAlarmTarget {
        NativeAlarmTarget::Windows
    }

    fn build_alarm_payload(&self, alarm: &AlarmSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let xml = format!(
            "<toast scenario=\"alarm\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{:02}:{:02}</text></binding></visual><audio src=\"ms-winsoundevent:Notification.Looping.Alarm\" loop=\"true\"/></toast>",
            alarm.label, alarm.hour, alarm.minute
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::Windows,
            api: "ToastNotifier.AddToSchedule(ScheduledToastNotification)".into(),
            payload: xml,
            bypass_dnd: true,
        })
    }

    fn build_timer_payload(&self, timer: &TimerSpec) -> Result<NativeAlarmPayload, OsApiError> {
        let xml = format!(
            "<toast scenario=\"alarm\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}s timer complete</text></binding></visual><audio src=\"ms-winsoundevent:Notification.Looping.Alarm2\" loop=\"true\"/></toast>",
            timer.label, timer.duration_secs
        );
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::Windows,
            api: "ToastNotifier.AddToSchedule(ScheduledToastNotification)".into(),
            payload: xml,
            bypass_dnd: true,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled_ids.push(id.to_string());
    }

    fn ring_now(&mut self, sound: &SystemSound) -> Result<NativeAlarmPayload, OsApiError> {
        Ok(NativeAlarmPayload {
            target: NativeAlarmTarget::Windows,
            api: "Windows.Media.Playback.MediaPlayer".into(),
            payload: format!("{sound:?}"),
            bypass_dnd: true,
        })
    }
}

/// Portable [`ClockAlarmPort`] service backed by a swappable [`NativeAlarmDriver`] strategy.
pub struct CrossPlatformClockService {
    driver: Box<dyn NativeAlarmDriver>,
    alarms: BTreeMap<String, AlarmSpec>,
    timers: BTreeMap<String, TimerSpec>,
    dispatched: Vec<NativeAlarmPayload>,
    utc_offset_secs: i32,
    time_zone: String,
}

impl CrossPlatformClockService {
    #[must_use]
    pub fn new(driver: Box<dyn NativeAlarmDriver>) -> Self {
        Self {
            driver,
            alarms: BTreeMap::new(),
            timers: BTreeMap::new(),
            dispatched: Vec::new(),
            utc_offset_secs: 0,
            time_zone: "UTC".into(),
        }
    }

    /// Selects the compile-time OS alarm driver automatically (macOS, iOS, Android, Windows).
    #[must_use]
    pub fn for_current_os() -> Self {
        #[cfg(target_os = "ios")]
        let driver: Box<dyn NativeAlarmDriver> = Box::new(IOsAlarmDriver::default());
        #[cfg(target_os = "android")]
        let driver: Box<dyn NativeAlarmDriver> = Box::new(AndroidAlarmDriver::default());
        #[cfg(target_os = "macos")]
        let driver: Box<dyn NativeAlarmDriver> = Box::new(MacOsAlarmDriver::default());
        #[cfg(target_os = "windows")]
        let driver: Box<dyn NativeAlarmDriver> = Box::new(WindowsAlarmDriver::default());
        #[cfg(not(any(
            target_os = "ios",
            target_os = "android",
            target_os = "macos",
            target_os = "windows"
        )))]
        let driver: Box<dyn NativeAlarmDriver> = Box::new(MacOsAlarmDriver::default());
        Self::new(driver)
    }

    /// Swaps the underlying [`NativeAlarmDriver`] at runtime (Strategy pattern).
    pub fn set_driver(&mut self, driver: Box<dyn NativeAlarmDriver>) {
        self.driver = driver;
    }

    #[must_use]
    pub fn target(&self) -> NativeAlarmTarget {
        self.driver.target()
    }

    /// Returns all native OS alarm payloads emitted for host FFI dispatch or audit.
    #[must_use]
    pub fn dispatched_payloads(&self) -> &[NativeAlarmPayload] {
        &self.dispatched
    }
}

impl ClockAlarmPort for CrossPlatformClockService {
    fn now_unix_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    fn local_utc_offset_secs(&self) -> i32 {
        self.utc_offset_secs
    }

    fn time_zone_id(&self) -> String {
        self.time_zone.clone()
    }

    fn schedule_alarm(&mut self, alarm: AlarmSpec) -> Result<String, OsApiError> {
        if alarm.hour > 23 || alarm.minute > 59 {
            return Err(OsApiError::InvalidArgument("invalid alarm hour/minute".into()));
        }
        let native = self.driver.build_alarm_payload(&alarm)?;
        let id = alarm.id.clone();
        self.alarms.insert(id.clone(), alarm);
        self.dispatched.push(native);
        Ok(id)
    }

    fn cancel_alarm(&mut self, id: &str) -> bool {
        self.driver.cancel_native(id);
        self.alarms.remove(id).is_some()
    }

    fn list_alarms(&self) -> Vec<AlarmSpec> {
        self.alarms.values().cloned().collect()
    }

    fn schedule_timer(&mut self, timer: TimerSpec) -> Result<(), OsApiError> {
        if timer.duration_secs == 0 {
            return Err(OsApiError::InvalidArgument("timer duration must be > 0".into()));
        }
        let native = self.driver.build_timer_payload(&timer)?;
        self.timers.insert(timer.id.clone(), timer);
        self.dispatched.push(native);
        Ok(())
    }

    fn cancel_timer(&mut self, id: &str) -> bool {
        self.driver.cancel_native(id);
        self.timers.remove(id).is_some()
    }

    fn list_timers(&self) -> Vec<TimerSpec> {
        self.timers.values().cloned().collect()
    }

    fn play_system_sound(&mut self, sound: &SystemSound) -> Result<(), OsApiError> {
        let native = self.driver.ring_now(sound)?;
        self.dispatched.push(native);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_alarm_spec_dispatches_natively_across_ios_android_macos_and_windows() {
        let alarm = AlarmSpec {
            id: "morning".into(),
            label: "Wake Up".into(),
            hour: 7,
            minute: 30,
            repeat_days_mask: 0b0011_111,
            enabled: true,
            snooze_minutes: 9,
            sound: SystemSound::Alarm,
        };

        let drivers: Vec<Box<dyn NativeAlarmDriver>> = vec![
            Box::new(IOsAlarmDriver::default()),
            Box::new(AndroidAlarmDriver::default()),
            Box::new(MacOsAlarmDriver::default()),
            Box::new(WindowsAlarmDriver::default()),
        ];

        for driver in drivers {
            let expected_target = driver.target();
            let mut clock = CrossPlatformClockService::new(driver);
            clock.schedule_alarm(alarm.clone()).unwrap();
            let last = clock.dispatched_payloads().last().unwrap();
            assert_eq!(last.target, expected_target);
            assert!(last.bypass_dnd);
            assert!(last.payload.contains("Wake Up"));
        }
    }
}
