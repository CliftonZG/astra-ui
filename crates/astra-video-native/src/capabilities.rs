//! Platform target identification and hardware capability detection.

use crate::types::VideoCodec;

/// Concrete OS-native (or software fallback) video decoder backend target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeVideoTarget {
    /// Apple AVFoundation (`AVPlayer` / `AVPlayerItemVideoOutput` -> `IOSurface`).
    AppleAvFoundation,
    /// Windows Media Foundation (`IMFMediaEngine` -> DXGI shared surface).
    WindowsMediaFoundation,
    /// Linux GStreamer (`playbin3` / `appsink` -> `DMA-BUF`).
    LinuxGStreamer,
    /// Embedded Linux V4L2 M2M stateless/stateful decoder -> `DMA-BUF` / DRM overlay.
    LinuxV4l2M2m,
    /// Android `MediaCodec` + `SurfaceTexture` / `AHardwareBuffer` JNI bridge.
    AndroidMediaCodec,
    /// Web `HTMLVideoElement` / WebCodecs `VideoFrame` -> WebGPU external image.
    WebVideo,
    /// Cross-platform worker-thread software/procedural fallback backend.
    SoftwareFallback,
}

/// Zero-copy GPU or display surface kind produced by a native backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    /// macOS / iOS `IOSurface` backed by `CVPixelBuffer`.
    IOSurface,
    /// Windows DXGI shared `ID3D11Texture2D` handle.
    DxgiSharedHandle,
    /// Linux `DMA-BUF` prime file descriptor.
    DmaBuf,
    /// Android `AHardwareBuffer` native handle.
    AHardwareBuffer,
    /// Web `HTMLVideoElement` / `VideoFrame` external image source.
    WebVideoElement,
    /// Embedded Linux DRM/KMS hardware overlay plane.
    DrmOverlay,
    /// CPU RGBA8 pixel buffer fallback.
    SoftwareFallback,
}

/// Policy passed to [`crate::create_native_backend`] when selecting a backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendPreference {
    /// Select the best backend available on the current host, falling back to
    /// [`NativeVideoTarget::SoftwareFallback`] if hardware decode is unavailable.
    #[default]
    Auto,
    /// Prefer a hardware-accelerated zero-copy backend; return an error if none
    /// is available on the current host instead of silently falling back.
    PreferHardware,
    /// Require a specific [`NativeVideoTarget`] regardless of host default.
    ForceTarget(NativeVideoTarget),
    /// Always construct [`crate::backends::SoftwareFallbackBackend`].
    SoftwareOnly,
}

/// Hardware decode and zero-copy surface capabilities for a target platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeVideoCapabilities {
    /// The selected or inspected backend target.
    pub target: NativeVideoTarget,
    /// Primary surface handle kind emitted by this target.
    pub surface_kind: SurfaceKind,
    /// Whether this target supports hardware-accelerated decoding.
    pub hardware_decode: bool,
    /// Whether decoded frames can be imported into the GPU/display without CPU copies.
    pub zero_copy: bool,
    /// Whether direct DRM/KMS hardware overlay scanout is supported.
    pub supports_drm_overlay: bool,
    /// Whether this target is native to the current compile-time OS/architecture.
    pub available_on_host: bool,
    /// Codecs supported by this target.
    pub supported_codecs: Vec<VideoCodec>,
}

impl NativeVideoCapabilities {
    /// Detects the primary native video capabilities for the current build target.
    pub fn detect() -> Self {
        Self::for_target(Self::host_default_target())
    }

    /// Returns the default [`NativeVideoTarget`] compiled for this host OS/architecture.
    pub fn host_default_target() -> NativeVideoTarget {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            NativeVideoTarget::AppleAvFoundation
        }
        #[cfg(target_os = "windows")]
        {
            NativeVideoTarget::WindowsMediaFoundation
        }
        #[cfg(target_os = "linux")]
        {
            NativeVideoTarget::LinuxGStreamer
        }
        #[cfg(target_os = "android")]
        {
            NativeVideoTarget::AndroidMediaCodec
        }
        #[cfg(target_arch = "wasm32")]
        {
            NativeVideoTarget::WebVideo
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android",
            target_arch = "wasm32"
        )))]
        {
            NativeVideoTarget::SoftwareFallback
        }
    }

    /// Returns whether `target` is natively available on the current host platform.
    pub fn is_target_available_on_host(target: NativeVideoTarget) -> bool {
        match target {
            NativeVideoTarget::AppleAvFoundation => {
                cfg!(any(target_os = "macos", target_os = "ios"))
            }
            NativeVideoTarget::WindowsMediaFoundation => cfg!(target_os = "windows"),
            NativeVideoTarget::LinuxGStreamer | NativeVideoTarget::LinuxV4l2M2m => {
                cfg!(target_os = "linux")
            }
            NativeVideoTarget::AndroidMediaCodec => cfg!(target_os = "android"),
            NativeVideoTarget::WebVideo => cfg!(target_arch = "wasm32"),
            NativeVideoTarget::SoftwareFallback => true,
        }
    }

    /// Builds a capability descriptor for any [`NativeVideoTarget`].
    ///
    /// This works cross-platform so tests and diagnostics can inspect every
    /// backend's surface contract regardless of the host OS.
    pub fn for_target(target: NativeVideoTarget) -> Self {
        let available_on_host = Self::is_target_available_on_host(target);
        match target {
            NativeVideoTarget::AppleAvFoundation => Self {
                target,
                surface_kind: SurfaceKind::IOSurface,
                hardware_decode: true,
                zero_copy: true,
                supports_drm_overlay: false,
                available_on_host,
                supported_codecs: vec![VideoCodec::H264, VideoCodec::Hevc, VideoCodec::Av1],
            },
            NativeVideoTarget::WindowsMediaFoundation => Self {
                target,
                surface_kind: SurfaceKind::DxgiSharedHandle,
                hardware_decode: true,
                zero_copy: true,
                supports_drm_overlay: false,
                available_on_host,
                supported_codecs: vec![
                    VideoCodec::H264,
                    VideoCodec::Hevc,
                    VideoCodec::Vp9,
                    VideoCodec::Av1,
                ],
            },
            NativeVideoTarget::LinuxGStreamer => Self {
                target,
                surface_kind: SurfaceKind::DmaBuf,
                hardware_decode: true,
                zero_copy: true,
                supports_drm_overlay: true,
                available_on_host,
                supported_codecs: vec![
                    VideoCodec::H264,
                    VideoCodec::Hevc,
                    VideoCodec::Vp9,
                    VideoCodec::Av1,
                ],
            },
            NativeVideoTarget::LinuxV4l2M2m => Self {
                target,
                surface_kind: SurfaceKind::DrmOverlay,
                hardware_decode: true,
                zero_copy: true,
                supports_drm_overlay: true,
                available_on_host,
                supported_codecs: vec![VideoCodec::H264, VideoCodec::Hevc, VideoCodec::Vp9],
            },
            NativeVideoTarget::AndroidMediaCodec => Self {
                target,
                surface_kind: SurfaceKind::AHardwareBuffer,
                hardware_decode: true,
                zero_copy: true,
                supports_drm_overlay: false,
                available_on_host,
                supported_codecs: vec![
                    VideoCodec::H264,
                    VideoCodec::Hevc,
                    VideoCodec::Vp9,
                    VideoCodec::Av1,
                ],
            },
            NativeVideoTarget::WebVideo => Self {
                target,
                surface_kind: SurfaceKind::WebVideoElement,
                hardware_decode: true,
                zero_copy: true,
                supports_drm_overlay: false,
                available_on_host,
                supported_codecs: vec![VideoCodec::H264, VideoCodec::Vp9, VideoCodec::Av1],
            },
            NativeVideoTarget::SoftwareFallback => Self {
                target,
                surface_kind: SurfaceKind::SoftwareFallback,
                hardware_decode: false,
                zero_copy: false,
                supports_drm_overlay: false,
                available_on_host: true,
                supported_codecs: vec![VideoCodec::SoftwareRgba],
            },
        }
    }

    /// Returns `true` if `codec` is advertised by this capability set.
    pub fn supports_codec(&self, codec: VideoCodec) -> bool {
        self.supported_codecs.contains(&codec)
    }
}
