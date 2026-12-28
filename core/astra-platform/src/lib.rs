//! Multiplatform windowing, input, focus management, and accessibility semantics.
//!
//! # Example
//!
//! ```rust
//! use astra_platform::{FocusManager, SemanticsNode, SemanticsRole, SemanticsState, SemanticsTree};
//!
//! let mut tree = SemanticsTree::new();
//! tree.upsert(SemanticsNode {
//!     id: 1,
//!     role: SemanticsRole::Button,
//!     label: "Increment".into(),
//!     state: SemanticsState::default(),
//!     children: vec![],
//!     bounds: None,
//! });
//! assert_eq!(tree.len(), 1);
//!
//! let mut focus = FocusManager::new();
//! focus.set_order(vec![1, 2]);
//! assert_eq!(focus.focus_next(), Some(1));
//! assert_eq!(focus.focus_next(), Some(2));
//! assert_eq!(focus.focus_next(), Some(1));
//! ```

pub mod core;
pub mod i18n_sys;
pub mod input_sys;
pub mod os_services;

pub use backends::{
    A11yTreeDiff, AccessKitBridgeAdapter, WebAdapter, WindowsAdapter, WindowsSystemMetrics,
};
pub use core::{dynamic_theme, platform, responsive, services, window};
pub use i18n_sys::{i18n, i18n_format};
pub use input_sys::{gestures, haptics, input, zoom};
pub use os_services::{accessibility, alarm_dispatch, app_capabilities, audio_out, backends, device_capabilities, notifications, os_apis, os_registry, storage, system};

pub use accessibility::{
    AccessibilityAction, AccessibilityAnnouncement, AccessibilityBridgePort, FocusManager,
    NoopAccessibilityBridge, SemanticsNode, SemanticsRole, SemanticsState, SemanticsTree,
};
pub use dynamic_theme::{
    DynamicColorRoles, DynamicColorSource, NoopSystemThemePort, SystemThemePort,
    SystemThemeSnapshot, ThemeSource,
};
pub use gestures::{GestureConfig, GestureEvent, GestureRecognizer, SwipeDirection};
pub use haptics::{
    HapticCapabilities, HapticEffect, HapticPolicy, HapticPort, HapticStep, HapticStyle,
    NoopHapticPort,
};
pub use i18n::{
    placeholder_names, LayoutDirection, Locale, PlaceholderMismatch, ResourceKey, StringCatalog,
};
pub use i18n_format::{
    format_currency, format_date, format_number, format_percent, plural_category, DateStyle,
    NumberFormatOptions, PluralCategory, PluralForms,
};
pub use input::{
    ClipboardPort, EncoderEvent, FileDialogFilter, FileDialogOptions, FileDialogPort, GesturePhase,
    HardwareButtonEvent, ImeEvent, InputEvent, KeyEvent, Modifiers, NoopFileDialogPort,
    NoopSoftKeyboardPort, PointerButton, PointerEvent, SoftKeyboardPort,
};
pub use platform::{PlatformAdapter, PlatformCapabilities, PlatformTarget};
pub use responsive::{PlatformKind, ResponsiveBreakpoint};
pub use services::{AdaptiveTokens, DesignLanguage};
pub use storage::{KeyValueStoragePort, MemoryKeyValueStorage};
pub use os_apis::{
    AlarmSpec, AppBadgeTrayPort, BatteryStatus, ClockAlarmPort, MockOsBackend, OsApiError,
    PowerSleepPort, SystemLauncherPort, SystemSettingsPort, SystemSound, TimerSpec, WakeLockId,
};
pub use alarm_dispatch::{
    AndroidAlarmDriver, CrossPlatformClockService, IOsAlarmDriver, MacOsAlarmDriver,
    NativeAlarmDriver, NativeAlarmPayload, NativeAlarmTarget, WindowsAlarmDriver,
};
pub use app_capabilities::{
    AppLifecycleState, BiometricAuthPort, BiometricKind, ConnectivityPort, LifecycleDeepLinkPort,
    MockAppCapabilities, NetworkStatus, NetworkTransport, SecureVaultPort, SharePayload,
    ShareSheetPort,
};
pub use notifications::{
    AndroidNotificationDriver, CrossPlatformNotificationService, IOsNotificationDriver,
    MacOsNotificationDriver, NativeNotificationDriver, NativeNotificationPayload,
    NotificationAction, NotificationPriority, NotificationSchedule, PermissionStatus,
    RichNotification, WindowsNotificationDriver,
};
pub use device_capabilities::{
    BackgroundConstraints, BackgroundTaskPort, BackgroundTaskSpec, CameraFacing, LocationAccuracy,
    LocationFix, LocationPort, MediaAsset, MediaCapturePort, MediaKind, MockDeviceCapabilities,
    PushProvider, PushRegistration, PushTokenPort,
};
pub use os_registry::{OsApiPlugin, OsServiceRegistry};
pub use system::{
    DragDropPayload, NotificationPort, NotificationRequest, SystemPreferences, WindowChrome,
};
pub use window::{
    DisplayId, DisplayInfo, MultiWindowRegistry, PlatformWindow, SafeAreaInsets, SurfaceMetrics,
    WindowConfig, WindowEvent, WindowId, WindowRecord,
};
pub use zoom::{ZoomAnchor, ZoomState};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_traversal_wraps_forward_and_backward() {
        let mut focus = FocusManager::new();
        focus.set_order(vec![10, 20, 30]);
        assert_eq!(focus.focus_next(), Some(10));
        assert_eq!(focus.focus_prev(), Some(30));
        assert_eq!(focus.focus_next(), Some(10));
    }
}
