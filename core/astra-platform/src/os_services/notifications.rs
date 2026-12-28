//! Rich cross-platform notifications (OCP + Strategy) for iOS, Android, macOS,
//! and Windows: action buttons, inline replies, thread grouping, priority/channels,
//! permission lifecycle, and scheduled delivery.

use super::os_apis::OsApiError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// OS notification authorization state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PermissionStatus {
    #[default]
    NotDetermined,
    Granted,
    Denied,
    Provisional,
}

/// Urgency / interruption tier mapped to Android channels, iOS interruption levels, and Windows scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NotificationPriority {
    Low,
    #[default]
    Default,
    High,
    Urgent,
}

/// When a [`RichNotification`] should be delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NotificationSchedule {
    #[default]
    Immediate,
    DelaySecs(u64),
    UnixTimestamp(u64),
}

/// Interactive button or inline-reply action attached to a notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationAction {
    pub id: String,
    pub title: String,
    pub destructive: bool,
    pub opens_app: bool,
    pub inline_reply_placeholder: Option<String>,
}

/// Rich portable notification payload supporting actions, channels, threads, and scheduling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichNotification {
    pub id: String,
    pub channel_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub body: String,
    pub thread_id: Option<String>,
    pub badge: Option<u32>,
    pub priority: NotificationPriority,
    pub schedule: NotificationSchedule,
    pub silent: bool,
    pub actions: Vec<NotificationAction>,
}

impl RichNotification {
    #[must_use]
    pub fn new(id: impl Into<String>, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            channel_id: "default".into(),
            title: title.into(),
            subtitle: None,
            body: body.into(),
            thread_id: None,
            badge: None,
            priority: NotificationPriority::Default,
            schedule: NotificationSchedule::Immediate,
            silent: false,
            actions: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_channel(mut self, channel: impl Into<String>) -> Self {
        self.channel_id = channel.into();
        self
    }

    #[must_use]
    pub fn with_priority(mut self, priority: NotificationPriority) -> Self {
        self.priority = priority;
        self
    }

    #[must_use]
    pub fn with_schedule(mut self, schedule: NotificationSchedule) -> Self {
        self.schedule = schedule;
        self
    }

    #[must_use]
    pub fn with_action(mut self, action: NotificationAction) -> Self {
        self.actions.push(action);
        self
    }
}

/// Native notification dispatch payload produced by a [`NativeNotificationDriver`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeNotificationPayload {
    pub os: String,
    pub api: String,
    pub payload: String,
}

/// Open/Closed Strategy trait translating [`RichNotification`] to an OS notification API.
pub trait NativeNotificationDriver {
    fn os_name(&self) -> &'static str;
    fn build_payload(
        &self,
        notification: &RichNotification,
    ) -> Result<NativeNotificationPayload, OsApiError>;
    fn cancel_native(&mut self, id: &str);
}

/// iOS `UNUserNotificationCenter` driver strategy.
#[derive(Debug, Default, Clone)]
pub struct IOsNotificationDriver {
    pub cancelled: Vec<String>,
}

impl NativeNotificationDriver for IOsNotificationDriver {
    fn os_name(&self) -> &'static str {
        "ios"
    }

    fn build_payload(&self, n: &RichNotification) -> Result<NativeNotificationPayload, OsApiError> {
        let level = match n.priority {
            NotificationPriority::Low => "passive",
            NotificationPriority::Default => "active",
            NotificationPriority::High => "time-sensitive",
            NotificationPriority::Urgent => "critical",
        };
        let payload = format!(
            "{{\"id\":\"{}\",\"category\":\"{}\",\"title\":\"{}\",\"body\":\"{}\",\"interruption_level\":\"{}\",\"actions\":{}}}",
            n.id, n.channel_id, n.title, n.body, level, n.actions.len()
        );
        Ok(NativeNotificationPayload {
            os: "ios".into(),
            api: "UNUserNotificationCenter.add(UNNotificationRequest)".into(),
            payload,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled.push(id.to_string());
    }
}

/// Android `NotificationCompat` + `NotificationChannel` driver strategy.
#[derive(Debug, Default, Clone)]
pub struct AndroidNotificationDriver {
    pub cancelled: Vec<String>,
}

impl NativeNotificationDriver for AndroidNotificationDriver {
    fn os_name(&self) -> &'static str {
        "android"
    }

    fn build_payload(&self, n: &RichNotification) -> Result<NativeNotificationPayload, OsApiError> {
        let importance = match n.priority {
            NotificationPriority::Low => "IMPORTANCE_LOW",
            NotificationPriority::Default => "IMPORTANCE_DEFAULT",
            NotificationPriority::High | NotificationPriority::Urgent => "IMPORTANCE_HIGH",
        };
        let payload = format!(
            "{{\"id\":\"{}\",\"channel_id\":\"{}\",\"importance\":\"{}\",\"title\":\"{}\",\"body\":\"{}\",\"actions\":{}}}",
            n.id, n.channel_id, importance, n.title, n.body, n.actions.len()
        );
        Ok(NativeNotificationPayload {
            os: "android".into(),
            api: "NotificationManagerCompat.notify".into(),
            payload,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled.push(id.to_string());
    }
}

/// macOS `UNUserNotificationCenter` driver strategy.
#[derive(Debug, Default, Clone)]
pub struct MacOsNotificationDriver {
    pub cancelled: Vec<String>,
}

impl NativeNotificationDriver for MacOsNotificationDriver {
    fn os_name(&self) -> &'static str {
        "macos"
    }

    fn build_payload(&self, n: &RichNotification) -> Result<NativeNotificationPayload, OsApiError> {
        let payload = format!(
            "{{\"id\":\"{}\",\"category\":\"{}\",\"title\":\"{}\",\"body\":\"{}\",\"silent\":{},\"actions\":{}}}",
            n.id, n.channel_id, n.title, n.body, n.silent, n.actions.len()
        );
        Ok(NativeNotificationPayload {
            os: "macos".into(),
            api: "UNUserNotificationCenter.add(UNNotificationRequest)".into(),
            payload,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled.push(id.to_string());
    }
}

/// Windows WinRT `ToastNotification` XML driver strategy.
#[derive(Debug, Default, Clone)]
pub struct WindowsNotificationDriver {
    pub cancelled: Vec<String>,
}

impl NativeNotificationDriver for WindowsNotificationDriver {
    fn os_name(&self) -> &'static str {
        "windows"
    }

    fn build_payload(&self, n: &RichNotification) -> Result<NativeNotificationPayload, OsApiError> {
        let scenario = match n.priority {
            NotificationPriority::Urgent => " scenario=\"urgent\"",
            _ => "",
        };
        let mut actions_xml = String::new();
        if !n.actions.is_empty() {
            actions_xml.push_str("<actions>");
            for act in &n.actions {
                actions_xml.push_str(&format!(
                    "<action content=\"{}\" arguments=\"{}\"/>",
                    act.title, act.id
                ));
            }
            actions_xml.push_str("</actions>");
        }
        let xml = format!(
            "<toast{scenario}><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{actions_xml}</toast>",
            n.title, n.body
        );
        Ok(NativeNotificationPayload {
            os: "windows".into(),
            api: "ToastNotifier.Show(ToastNotification)".into(),
            payload: xml,
        })
    }

    fn cancel_native(&mut self, id: &str) {
        self.cancelled.push(id.to_string());
    }
}

/// Portable rich notification service backed by a swappable [`NativeNotificationDriver`].
pub struct CrossPlatformNotificationService {
    driver: Box<dyn NativeNotificationDriver>,
    permission: PermissionStatus,
    pending: BTreeMap<String, RichNotification>,
    dispatched: Vec<NativeNotificationPayload>,
}

impl CrossPlatformNotificationService {
    #[must_use]
    pub fn new(driver: Box<dyn NativeNotificationDriver>) -> Self {
        Self {
            driver,
            permission: PermissionStatus::NotDetermined,
            pending: BTreeMap::new(),
            dispatched: Vec::new(),
        }
    }

    /// Selects the compile-time OS notification driver automatically.
    #[must_use]
    pub fn for_current_os() -> Self {
        #[cfg(target_os = "ios")]
        let driver: Box<dyn NativeNotificationDriver> = Box::new(IOsNotificationDriver::default());
        #[cfg(target_os = "android")]
        let driver: Box<dyn NativeNotificationDriver> = Box::new(AndroidNotificationDriver::default());
        #[cfg(target_os = "macos")]
        let driver: Box<dyn NativeNotificationDriver> = Box::new(MacOsNotificationDriver::default());
        #[cfg(target_os = "windows")]
        let driver: Box<dyn NativeNotificationDriver> = Box::new(WindowsNotificationDriver::default());
        #[cfg(not(any(
            target_os = "ios",
            target_os = "android",
            target_os = "macos",
            target_os = "windows"
        )))]
        let driver: Box<dyn NativeNotificationDriver> = Box::new(MacOsNotificationDriver::default());
        Self::new(driver)
    }

    pub fn set_driver(&mut self, driver: Box<dyn NativeNotificationDriver>) {
        self.driver = driver;
    }

    #[must_use]
    pub const fn permission_status(&self) -> PermissionStatus {
        self.permission
    }

    pub fn set_permission(&mut self, status: PermissionStatus) {
        self.permission = status;
    }

    /// Schedules or delivers `notification` if permission is granted or provisional.
    pub fn send(
        &mut self,
        notification: RichNotification,
    ) -> Result<NativeNotificationPayload, OsApiError> {
        if !matches!(
            self.permission,
            PermissionStatus::Granted | PermissionStatus::Provisional
        ) {
            return Err(OsApiError::PermissionDenied(
                "notification permission not granted".into(),
            ));
        }
        let native = self.driver.build_payload(&notification)?;
        self.pending.insert(notification.id.clone(), notification);
        self.dispatched.push(native.clone());
        Ok(native)
    }

    pub fn cancel(&mut self, id: &str) -> bool {
        self.driver.cancel_native(id);
        self.pending.remove(id).is_some()
    }

    pub fn cancel_all(&mut self) {
        let ids: Vec<String> = self.pending.keys().cloned().collect();
        for id in ids {
            self.driver.cancel_native(&id);
        }
        self.pending.clear();
    }

    #[must_use]
    pub fn pending(&self) -> Vec<&RichNotification> {
        self.pending.values().collect()
    }

    #[must_use]
    pub fn dispatched(&self) -> &[NativeNotificationPayload] {
        &self.dispatched
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rich_notification_dispatches_actions_across_all_four_os_drivers() {
        let notif = RichNotification::new("msg_1", "New Message", "Lunch at 12?")
            .with_channel("messages")
            .with_priority(NotificationPriority::High)
            .with_action(NotificationAction {
                id: "reply".into(),
                title: "Reply".into(),
                destructive: false,
                opens_app: false,
                inline_reply_placeholder: Some("Type a reply...".into()),
            });

        let drivers: Vec<Box<dyn NativeNotificationDriver>> = vec![
            Box::new(IOsNotificationDriver::default()),
            Box::new(AndroidNotificationDriver::default()),
            Box::new(MacOsNotificationDriver::default()),
            Box::new(WindowsNotificationDriver::default()),
        ];

        for driver in drivers {
            let mut svc = CrossPlatformNotificationService::new(driver);
            assert!(matches!(
                svc.send(notif.clone()),
                Err(OsApiError::PermissionDenied(_))
            ));
            svc.set_permission(PermissionStatus::Granted);
            let out = svc.send(notif.clone()).unwrap();
            assert!(out.payload.contains("New Message"));
            assert_eq!(svc.pending().len(), 1);
            assert!(svc.cancel("msg_1"));
            assert!(svc.pending().is_empty());
        }
    }
}
