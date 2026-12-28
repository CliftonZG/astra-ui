//! Hardware & background OS capability ports (OCP + Strategy) for iOS, Android,
//! macOS, and Windows:
//! - [`LocationPort`]: CoreLocation / FusedLocationProvider / Windows Geolocation
//! - [`MediaCapturePort`]: AVFoundation & PHPicker / CameraX & Photo Picker / WinRT Capture
//! - [`BackgroundTaskPort`]: BGTaskScheduler / WorkManager / Windows BackgroundTask
//! - [`PushTokenPort`]: APNs / FCM / WNS remote push registration

use super::notifications::PermissionStatus;
use super::os_apis::OsApiError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Requested GPS / positioning precision tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LocationAccuracy {
    Coarse,
    #[default]
    Balanced,
    High,
    Navigation,
}

/// Geographic coordinate fix returned by [`LocationPort`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LocationFix {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude_m: Option<f64>,
    pub accuracy_m: f32,
    pub heading_deg: Option<f32>,
    pub speed_mps: Option<f32>,
    pub timestamp_secs: u64,
}

/// OCP Strategy port for OS geolocation (CoreLocation / Android FusedLocation / WinRT).
pub trait LocationPort {
    fn permission_status(&self) -> PermissionStatus;
    fn current_location(&self, accuracy: LocationAccuracy) -> Result<LocationFix, OsApiError>;
    fn start_updates(&mut self, accuracy: LocationAccuracy) -> Result<(), OsApiError>;
    fn stop_updates(&mut self);
}

/// Camera lens orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CameraFacing {
    Front,
    #[default]
    Back,
    External,
}

/// Media type filter for native photo/video/audio pickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MediaKind {
    #[default]
    Photo,
    Video,
    Audio,
}

/// Reference to a captured or user-selected media file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaAsset {
    pub uri: String,
    pub mime_type: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_secs: Option<f32>,
    pub byte_size: u64,
}

/// OCP Strategy port for camera capture and native media/photo pickers.
pub trait MediaCapturePort {
    fn camera_permission(&self) -> PermissionStatus;
    fn capture_photo(&mut self, facing: CameraFacing) -> Result<MediaAsset, OsApiError>;
    fn pick_media(
        &mut self,
        kind: MediaKind,
        allow_multiple: bool,
    ) -> Result<Vec<MediaAsset>, OsApiError>;
}

/// Execution constraints for OS background work (`BGTaskScheduler` / `WorkManager`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BackgroundConstraints {
    pub requires_network: bool,
    pub requires_charging: bool,
    pub min_interval_secs: u64,
}

/// Declarative periodic or deferred background job specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundTaskSpec {
    pub id: String,
    pub kind: String,
    pub constraints: BackgroundConstraints,
}

/// OCP Strategy port for OS-managed background refresh and sync jobs.
pub trait BackgroundTaskPort {
    fn schedule_task(&mut self, spec: BackgroundTaskSpec) -> Result<(), OsApiError>;
    fn cancel_task(&mut self, id: &str) -> bool;
    fn list_tasks(&self) -> Vec<BackgroundTaskSpec>;
}

/// Remote push notification transport provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PushProvider {
    Apns,
    Fcm,
    Wns,
    WebPush,
    Custom(String),
}

/// Registered device push token returned by [`PushTokenPort`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushRegistration {
    pub provider: PushProvider,
    pub token: String,
}

/// OCP Strategy port for remote push token registration (APNs / FCM / WNS).
pub trait PushTokenPort {
    fn register_for_push(&mut self) -> Result<PushRegistration, OsApiError>;
    fn current_token(&self) -> Option<PushRegistration>;
    fn unregister_push(&mut self);
}

/// Deterministic in-memory implementation of Location, MediaCapture, BackgroundTask,
/// and PushToken ports for cross-platform testing and development.
#[derive(Debug, Clone)]
pub struct MockDeviceCapabilities {
    pub location_permission: PermissionStatus,
    pub last_fix: LocationFix,
    pub updates_active: bool,
    pub camera_permission_state: PermissionStatus,
    pub picked_assets: Vec<MediaAsset>,
    pub tasks: BTreeMap<String, BackgroundTaskSpec>,
    pub push_provider: PushProvider,
    pub push_token: Option<PushRegistration>,
}

impl Default for MockDeviceCapabilities {
    fn default() -> Self {
        Self {
            location_permission: PermissionStatus::Granted,
            last_fix: LocationFix {
                latitude: 37.7749,
                longitude: -122.4194,
                altitude_m: Some(16.0),
                accuracy_m: 5.0,
                heading_deg: None,
                speed_mps: Some(0.0),
                timestamp_secs: 1_760_000_000,
            },
            updates_active: false,
            camera_permission_state: PermissionStatus::Granted,
            picked_assets: Vec::new(),
            tasks: BTreeMap::new(),
            push_provider: PushProvider::Apns,
            push_token: None,
        }
    }
}

impl LocationPort for MockDeviceCapabilities {
    fn permission_status(&self) -> PermissionStatus {
        self.location_permission
    }

    fn current_location(&self, _accuracy: LocationAccuracy) -> Result<LocationFix, OsApiError> {
        if self.location_permission != PermissionStatus::Granted {
            return Err(OsApiError::PermissionDenied(
                "location permission denied".into(),
            ));
        }
        Ok(self.last_fix)
    }

    fn start_updates(&mut self, _accuracy: LocationAccuracy) -> Result<(), OsApiError> {
        if self.location_permission != PermissionStatus::Granted {
            return Err(OsApiError::PermissionDenied(
                "location permission denied".into(),
            ));
        }
        self.updates_active = true;
        Ok(())
    }

    fn stop_updates(&mut self) {
        self.updates_active = false;
    }
}

impl MediaCapturePort for MockDeviceCapabilities {
    fn camera_permission(&self) -> PermissionStatus {
        self.camera_permission_state
    }

    fn capture_photo(&mut self, facing: CameraFacing) -> Result<MediaAsset, OsApiError> {
        if self.camera_permission_state != PermissionStatus::Granted {
            return Err(OsApiError::PermissionDenied(
                "camera permission denied".into(),
            ));
        }
        Ok(MediaAsset {
            uri: format!("astra://capture/{facing:?}.jpg"),
            mime_type: "image/jpeg".into(),
            width: Some(4032),
            height: Some(3024),
            duration_secs: None,
            byte_size: 1_240_000,
        })
    }

    fn pick_media(
        &mut self,
        _kind: MediaKind,
        allow_multiple: bool,
    ) -> Result<Vec<MediaAsset>, OsApiError> {
        if allow_multiple {
            Ok(self.picked_assets.clone())
        } else {
            Ok(self.picked_assets.first().cloned().into_iter().collect())
        }
    }
}

impl BackgroundTaskPort for MockDeviceCapabilities {
    fn schedule_task(&mut self, spec: BackgroundTaskSpec) -> Result<(), OsApiError> {
        if spec.id.is_empty() {
            return Err(OsApiError::InvalidArgument("task id cannot be empty".into()));
        }
        self.tasks.insert(spec.id.clone(), spec);
        Ok(())
    }

    fn cancel_task(&mut self, id: &str) -> bool {
        self.tasks.remove(id).is_some()
    }

    fn list_tasks(&self) -> Vec<BackgroundTaskSpec> {
        self.tasks.values().cloned().collect()
    }
}

impl PushTokenPort for MockDeviceCapabilities {
    fn register_for_push(&mut self) -> Result<PushRegistration, OsApiError> {
        let reg = PushRegistration {
            provider: self.push_provider.clone(),
            token: "astra_mock_push_token_001".into(),
        };
        self.push_token = Some(reg.clone());
        Ok(reg)
    }

    fn current_token(&self) -> Option<PushRegistration> {
        self.push_token.clone()
    }

    fn unregister_push(&mut self) {
        self.push_token = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_device_capabilities_covers_location_camera_background_and_push() {
        let mut dev = MockDeviceCapabilities::default();

        let fix = dev.current_location(LocationAccuracy::High).unwrap();
        assert!((fix.latitude - 37.7749).abs() < 1e-4);
        dev.start_updates(LocationAccuracy::Navigation).unwrap();
        assert!(dev.updates_active);
        dev.stop_updates();
        assert!(!dev.updates_active);

        let photo = dev.capture_photo(CameraFacing::Back).unwrap();
        assert_eq!(photo.mime_type, "image/jpeg");

        dev.schedule_task(BackgroundTaskSpec {
            id: "sync_weather".into(),
            kind: "refresh".into(),
            constraints: BackgroundConstraints {
                requires_network: true,
                requires_charging: false,
                min_interval_secs: 900,
            },
        })
        .unwrap();
        assert_eq!(dev.list_tasks().len(), 1);
        assert!(dev.cancel_task("sync_weather"));

        let push = dev.register_for_push().unwrap();
        assert_eq!(push.provider, PushProvider::Apns);
        assert!(dev.current_token().is_some());
        dev.unregister_push();
        assert!(dev.current_token().is_none());
    }
}
