//! Open/Closed **OS Capability Service Bus** (`OsServiceRegistry` & `OsApiPlugin`).
//!
//! Enables system apps (Clock, Settings, Calendar, Files, Control Center) to call
//! OS APIs through two complementary OCP extension mechanisms:
//! 1. **Typed Rust capabilities** (`register_service` / `service::<T>()` / `service_mut::<T>()`),
//!    so any crate can register `ClockAlarmPort`, `PowerSleepPort`, `HealthKitPort`,
//!    `EventKitPort`, etc. without modifying `astra-platform`.
//! 2. **Dynamic command plugins** (`OsApiPlugin` + `invoke("namespace.op", payload)`),
//!    so native macOS/iOS/Android/Windows host bridges can expose arbitrary OS APIs
//!    (Objective-C, Swift, JNI, WinRT) behind a uniform, testable strategy interface.

use super::os_apis::OsApiError;
use std::any::{Any, TypeId};
use std::collections::BTreeMap;

/// Open/Closed plugin strategy for dynamic native OS API invocation
/// (e.g., `"macos.clock.schedule_alarm"`, `"android.alarm_manager.set"`, `"winrt.toast.show"`).
pub trait OsApiPlugin {
    /// Plugin namespace prefix (e.g. `"macos.clock"`, `"android.settings"`).
    fn namespace(&self) -> &str;
    /// Invokes `operation` inside this namespace with a JSON or plain-text `payload`.
    fn invoke(&mut self, operation: &str, payload: &str) -> Result<String, OsApiError>;
}

/// Extensible OCP registry holding both strongly typed OS service implementations
/// and dynamically dispatched [`OsApiPlugin`] bridges.
#[derive(Default)]
pub struct OsServiceRegistry {
    typed: BTreeMap<TypeId, Box<dyn Any>>,
    plugins: BTreeMap<String, Box<dyn OsApiPlugin>>,
}

impl OsServiceRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a registry pre-loaded with [`super::alarm_dispatch::CrossPlatformClockService::for_current_os`]
    /// and [`super::os_apis::MockOsBackend`] so apps can call OS APIs immediately.
    #[must_use]
    pub fn with_default_host() -> Self {
        let mut reg = Self::new();
        reg.register_service(super::alarm_dispatch::CrossPlatformClockService::for_current_os());
        reg.register_service(super::notifications::CrossPlatformNotificationService::for_current_os());
        reg.register_service(super::os_apis::MockOsBackend::default());
        reg.register_service(super::app_capabilities::MockAppCapabilities::default());
        reg.register_service(super::device_capabilities::MockDeviceCapabilities::default());
        reg
    }

    /// Registers a concrete typed OS service (e.g. `MockOsBackend`, `MacOsClockBridge`).
    pub fn register_service<T: Any + 'static>(&mut self, service: T) {
        self.typed.insert(TypeId::of::<T>(), Box::new(service));
    }

    /// Looks up an immutable reference to a registered typed OS service.
    #[must_use]
    pub fn service<T: Any + 'static>(&self) -> Option<&T> {
        self.typed.get(&TypeId::of::<T>())?.downcast_ref::<T>()
    }

    /// Looks up a mutable reference to a registered typed OS service.
    #[must_use]
    pub fn service_mut<T: Any + 'static>(&mut self) -> Option<&mut T> {
        self.typed.get_mut(&TypeId::of::<T>())?.downcast_mut::<T>()
    }

    /// Registers a dynamic native OS API plugin under its [`OsApiPlugin::namespace`].
    pub fn register_plugin(&mut self, plugin: Box<dyn OsApiPlugin>) {
        self.plugins.insert(plugin.namespace().to_string(), plugin);
    }

    /// Returns `true` if a plugin for `namespace` is installed on the current host.
    #[must_use]
    pub fn has_plugin(&self, namespace: &str) -> bool {
        self.plugins.contains_key(namespace)
    }

    /// Invokes a namespaced OS API operation (`"namespace/operation"` or `"namespace::operation"`).
    pub fn invoke(&mut self, qualified_op: &str, payload: &str) -> Result<String, OsApiError> {
        let (ns, op) = qualified_op
            .split_once("::")
            .or_else(|| qualified_op.split_once('/'))
            .ok_or_else(|| {
                OsApiError::InvalidArgument(format!(
                    "expected 'namespace::operation', got '{qualified_op}'"
                ))
            })?;

        let plugin = self
            .plugins
            .get_mut(ns)
            .ok_or_else(|| OsApiError::Unsupported(format!("no OS plugin for '{ns}'")))?;
        plugin.invoke(op, payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os_services::os_apis::{
        AlarmSpec, AppBadgeTrayPort, ClockAlarmPort, MockOsBackend, PowerSleepPort, SystemSound,
        TimerSpec,
    };

    struct MacOsClockPlugin {
        scheduled: Vec<String>,
    }

    impl OsApiPlugin for MacOsClockPlugin {
        fn namespace(&self) -> &str {
            "macos.clock"
        }

        fn invoke(&mut self, operation: &str, payload: &str) -> Result<String, OsApiError> {
            match operation {
                "set_menubar_timer" => {
                    self.scheduled.push(payload.to_string());
                    Ok(format!("ok:{payload}"))
                }
                other => Err(OsApiError::Unsupported(other.into())),
            }
        }
    }

    #[test]
    fn os_service_registry_drives_clock_app_and_custom_os_plugins() {
        let mut reg = OsServiceRegistry::new();
        reg.register_service(MockOsBackend::default());
        reg.register_plugin(Box::new(MacOsClockPlugin {
            scheduled: Vec::new(),
        }));

        // Strongly typed Clock / Power / Tray calls
        let os = reg.service_mut::<MockOsBackend>().unwrap();
        let alarm_id = os
            .schedule_alarm(AlarmSpec {
                id: "wake_7am".into(),
                label: "Morning".into(),
                hour: 7,
                minute: 0,
                repeat_days_mask: 0b001_1111, // Mon-Fri
                enabled: true,
                snooze_minutes: 9,
                sound: SystemSound::Alarm,
            })
            .unwrap();
        assert_eq!(alarm_id, "wake_7am");
        os.schedule_timer(TimerSpec {
            id: "pasta".into(),
            label: "Pasta".into(),
            duration_secs: 480,
            sound: SystemSound::TimerDone,
        })
        .unwrap();
        let lock = os.acquire_wake_lock("Stopwatch running").unwrap();
        os.set_status_bar_text(Some("08:00"));
        assert_eq!(os.list_alarms().len(), 1);
        assert_eq!(os.list_timers().len(), 1);
        assert!(os.release_wake_lock(lock));

        // Dynamic OCP native plugin call
        assert!(reg.has_plugin("macos.clock"));
        let res = reg.invoke("macos.clock::set_menubar_timer", "08:00").unwrap();
        assert_eq!(res, "ok:08:00");
        assert!(matches!(
            reg.invoke("ios.healthkit::steps", ""),
            Err(OsApiError::Unsupported(_))
        ));
    }
}
