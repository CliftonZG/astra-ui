//! Backend factory selecting the best available native video decoder for the current host.

use crate::backends::{
    AvFoundationBackend, GStreamerBackend, MediaCodecBackend, MediaFoundationBackend,
    SoftwareFallbackBackend, V4l2M2mConfig, WebVideoBackend,
};
use crate::capabilities::{BackendPreference, NativeVideoCapabilities, NativeVideoTarget};
use crate::types::{NativeVideoBackend, NativeVideoError};

/// Creates a boxed [`NativeVideoBackend`] according to `preference` and the host platform.
///
/// - [`BackendPreference::Auto`]: selects the host's native backend when available,
///   or falls back to [`SoftwareFallbackBackend`].
/// - [`BackendPreference::PreferHardware`]: selects the host's hardware backend,
///   returning [`NativeVideoError::UnsupportedTarget`] if none is available.
/// - [`BackendPreference::ForceTarget`]: constructs the exact requested backend
///   (returning an error if that target is unsupported on this host, except
///   [`NativeVideoTarget::SoftwareFallback`] which is always available).
/// - [`BackendPreference::SoftwareOnly`]: always returns [`SoftwareFallbackBackend`].
pub fn create_native_backend(
    preference: BackendPreference,
) -> Result<Box<dyn NativeVideoBackend>, NativeVideoError> {
    match preference {
        BackendPreference::SoftwareOnly => Ok(Box::new(SoftwareFallbackBackend::new())),
        BackendPreference::Auto => {
            let host = NativeVideoCapabilities::host_default_target();
            if NativeVideoCapabilities::is_target_available_on_host(host) {
                Ok(instantiate_target(host))
            } else {
                Ok(Box::new(SoftwareFallbackBackend::new()))
            }
        }
        BackendPreference::PreferHardware => {
            let caps = NativeVideoCapabilities::detect();
            if caps.hardware_decode && caps.available_on_host {
                Ok(instantiate_target(caps.target))
            } else {
                Err(NativeVideoError::UnsupportedTarget {
                    requested: caps.target,
                    reason: "no hardware-accelerated native backend is available on this host; use BackendPreference::Auto or BackendPreference::SoftwareOnly".to_string(),
                })
            }
        }
        BackendPreference::ForceTarget(target) => {
            if !NativeVideoCapabilities::is_target_available_on_host(target) {
                return Err(NativeVideoError::UnsupportedTarget {
                    requested: target,
                    reason: format!(
                        "target {target:?} is not supported on host default {:?}; pass BackendPreference::Auto or SoftwareOnly",
                        NativeVideoCapabilities::host_default_target()
                    ),
                });
            }
            Ok(instantiate_target(target))
        }
    }
}

fn instantiate_target(target: NativeVideoTarget) -> Box<dyn NativeVideoBackend> {
    match target {
        NativeVideoTarget::AppleAvFoundation => Box::new(AvFoundationBackend::new()),
        NativeVideoTarget::WindowsMediaFoundation => Box::new(MediaFoundationBackend::new()),
        NativeVideoTarget::LinuxGStreamer => Box::new(GStreamerBackend::new()),
        NativeVideoTarget::LinuxV4l2M2m => {
            Box::new(GStreamerBackend::new_v4l2_m2m(V4l2M2mConfig::default()))
        }
        NativeVideoTarget::AndroidMediaCodec => Box::new(MediaCodecBackend::new()),
        NativeVideoTarget::WebVideo => Box::new(WebVideoBackend::new()),
        NativeVideoTarget::SoftwareFallback => Box::new(SoftwareFallbackBackend::new()),
    }
}
