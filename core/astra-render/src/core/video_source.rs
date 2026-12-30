//! Zero-friction video frame upload queue shared across all Astra renderer backends.
//!
//! Mirrors [`crate::image_source`] for multi-planar and external-GPU video frames so
//! decoder workers and UI controllers can submit frames without holding a backend reference.
//! Updates for the same `surface_id` coalesce in place so slow frames never build a backlog.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

/// Pixel format describing the plane layout of a [`PendingVideoFrame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VideoPixelFormat {
    /// Packed 32-bit RGBA (`4` bytes per pixel).
    Rgba8,
    /// Bi-planar 4:2:0 YUV: full-resolution `Y` plane followed by interleaved `UV` chroma plane.
    Nv12,
    /// Tri-planar 4:2:0 YUV: separate `Y`, `U`, and `V` planes.
    I420,
    /// Packed 16-bit RGB565 (`2` bytes per pixel) for embedded/low-bandwidth displays.
    Rgb565,
    /// Opaque platform/GPU texture or IOSurface/DMABUF handle imported zero-copy by the backend.
    ExternalGpu,
}

/// Backing pixel buffers or GPU handle for a decoded video frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoPlanes {
    /// Packed RGBA8 pixel buffer with row stride in bytes (`stride >= width * 4`).
    Rgba8 { data: Vec<u8>, stride: u32 },
    /// Bi-planar NV12 buffers (`y_stride >= width`, `uv_stride >= width.div_ceil(2) * 2`).
    Nv12 {
        y: Vec<u8>,
        y_stride: u32,
        uv: Vec<u8>,
        uv_stride: u32,
    },
    /// Tri-planar I420 buffers (`y_stride >= width`, `u_stride/v_stride >= width.div_ceil(2)`).
    I420 {
        y: Vec<u8>,
        y_stride: u32,
        u: Vec<u8>,
        u_stride: u32,
        v: Vec<u8>,
        v_stride: u32,
    },
    /// Packed RGB565 pixel buffer with row stride in bytes (`stride >= width * 2`).
    Rgb565 { data: Vec<u8>, stride: u32 },
    /// Opaque non-zero external GPU surface handle.
    ExternalHandle { handle: u64 },
}

/// Decoded video frame queued for upload into the active renderer backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingVideoFrame {
    pub surface_id: u64,
    pub width: u32,
    pub height: u32,
    pub format: VideoPixelFormat,
    pub pts_ms: u64,
    pub planes: VideoPlanes,
}

impl PendingVideoFrame {
    /// Validates that dimensions are non-zero, `format` matches `planes`,
    /// strides meet minimum row widths, and plane buffers are large enough.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if self.width == 0 || self.height == 0 {
            return false;
        }
        match (self.format, &self.planes) {
            (VideoPixelFormat::Rgba8, VideoPlanes::Rgba8 { data, stride }) => {
                validate_plane(data.len(), *stride, self.width, 4, self.height)
            }
            (
                VideoPixelFormat::Nv12,
                VideoPlanes::Nv12 {
                    y,
                    y_stride,
                    uv,
                    uv_stride,
                },
            ) => {
                let uv_w = self.width.div_ceil(2);
                let uv_h = self.height.div_ceil(2);
                validate_plane(y.len(), *y_stride, self.width, 1, self.height)
                    && validate_plane(uv.len(), *uv_stride, uv_w, 2, uv_h)
            }
            (
                VideoPixelFormat::I420,
                VideoPlanes::I420 {
                    y,
                    y_stride,
                    u,
                    u_stride,
                    v,
                    v_stride,
                },
            ) => {
                let chroma_w = self.width.div_ceil(2);
                let chroma_h = self.height.div_ceil(2);
                validate_plane(y.len(), *y_stride, self.width, 1, self.height)
                    && validate_plane(u.len(), *u_stride, chroma_w, 1, chroma_h)
                    && validate_plane(v.len(), *v_stride, chroma_w, 1, chroma_h)
            }
            (VideoPixelFormat::Rgb565, VideoPlanes::Rgb565 { data, stride }) => {
                validate_plane(data.len(), *stride, self.width, 2, self.height)
            }
            (VideoPixelFormat::ExternalGpu, VideoPlanes::ExternalHandle { handle }) => *handle != 0,
            _ => false,
        }
    }
}

fn validate_plane(
    byte_len: usize,
    stride: u32,
    row_pixels: u32,
    bytes_per_pixel: u32,
    rows: u32,
) -> bool {
    let Some(min_stride) = row_pixels.checked_mul(bytes_per_pixel) else {
        return false;
    };
    if stride < min_stride {
        return false;
    }
    let Some(required) = (stride as usize).checked_mul(rows as usize) else {
        return false;
    };
    required > 0 && byte_len >= required
}

static NEXT_VIDEO_SURFACE_ID: AtomicU64 = AtomicU64::new(2_000_000_000);
static PENDING_VIDEO_FRAMES: OnceLock<Mutex<Vec<PendingVideoFrame>>> = OnceLock::new();

fn queue() -> &'static Mutex<Vec<PendingVideoFrame>> {
    PENDING_VIDEO_FRAMES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Allocates a globally unique video surface ID in the dynamic range (`>= 2_000_000_000`)
/// so it never collides with static texture IDs or [`crate::allocate_image_id`].
#[must_use]
pub fn allocate_video_surface_id() -> u64 {
    NEXT_VIDEO_SURFACE_ID.fetch_add(1, Ordering::Relaxed)
}

/// Queues a decoded video frame for upload into the active renderer backend on the next frame.
///
/// If a pending frame already exists for `frame.surface_id`, it is replaced in place (coalesced).
/// Returns `false` if dimensions are zero, `format` and `planes` mismatch, strides are too small,
/// or any plane buffer is shorter than `stride * rows`.
pub fn submit_video_frame(frame: PendingVideoFrame) -> bool {
    if !frame.is_valid() {
        return false;
    }
    if let Ok(mut pending) = queue().lock() {
        if let Some(slot) = pending
            .iter_mut()
            .find(|existing| existing.surface_id == frame.surface_id)
        {
            *slot = frame;
        } else {
            pending.push(frame);
        }
        true
    } else {
        false
    }
}

pub(crate) fn has_pending() -> bool {
    PENDING_VIDEO_FRAMES
        .get()
        .is_some_and(|queue| queue.lock().is_ok_and(|items| !items.is_empty()))
}

/// Drains all pending video frame uploads without allocating when the queue is empty.
#[must_use]
pub fn take_pending_video_frames() -> Vec<PendingVideoFrame> {
    let Some(lock) = PENDING_VIDEO_FRAMES.get() else {
        return Vec::new();
    };
    let Ok(mut pending) = lock.lock() else {
        return Vec::new();
    };
    if pending.is_empty() {
        Vec::new()
    } else {
        std::mem::take(&mut *pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DisplayList, DrawCommand, Rect, VideoFit};

    #[test]
    fn submit_validates_all_formats_and_coalesces_same_surface() {
        let _ = take_pending_video_frames();
        let surface_id = allocate_video_surface_id();
        assert!(surface_id >= 2_000_000_000);

        // Zero dimensions rejected.
        assert!(!submit_video_frame(PendingVideoFrame {
            surface_id,
            width: 0,
            height: 4,
            format: VideoPixelFormat::Rgba8,
            pts_ms: 0,
            planes: VideoPlanes::Rgba8 {
                data: vec![],
                stride: 0,
            },
        }));

        // Short RGBA8 buffer rejected.
        assert!(!submit_video_frame(PendingVideoFrame {
            surface_id,
            width: 2,
            height: 2,
            format: VideoPixelFormat::Rgba8,
            pts_ms: 0,
            planes: VideoPlanes::Rgba8 {
                data: vec![0; 15],
                stride: 8,
            },
        }));

        // Format/planes mismatch rejected.
        assert!(!submit_video_frame(PendingVideoFrame {
            surface_id,
            width: 2,
            height: 2,
            format: VideoPixelFormat::Nv12,
            pts_ms: 0,
            planes: VideoPlanes::Rgba8 {
                data: vec![0; 16],
                stride: 8,
            },
        }));

        // Valid RGBA8 followed by newer NV12 on same surface_id coalesces.
        assert!(submit_video_frame(PendingVideoFrame {
            surface_id,
            width: 2,
            height: 2,
            format: VideoPixelFormat::Rgba8,
            pts_ms: 16,
            planes: VideoPlanes::Rgba8 {
                data: vec![1; 16],
                stride: 8,
            },
        }));
        assert!(submit_video_frame(PendingVideoFrame {
            surface_id,
            width: 4,
            height: 4,
            format: VideoPixelFormat::Nv12,
            pts_ms: 33,
            planes: VideoPlanes::Nv12 {
                y: vec![16; 16],
                y_stride: 4,
                uv: vec![128; 8],
                uv_stride: 4,
            },
        }));

        let drained = take_pending_video_frames();
        let mine: Vec<_> = drained
            .into_iter()
            .filter(|f| f.surface_id == surface_id)
            .collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].format, VideoPixelFormat::Nv12);
        assert_eq!(mine[0].pts_ms, 33);
        assert!(take_pending_video_frames().is_empty());
    }

    #[test]
    fn i420_rgb565_and_external_gpu_validation() {
        let surface_id = allocate_video_surface_id();
        let i420 = PendingVideoFrame {
            surface_id,
            width: 3,
            height: 3,
            format: VideoPixelFormat::I420,
            pts_ms: 10,
            planes: VideoPlanes::I420 {
                y: vec![0; 9],
                y_stride: 3,
                u: vec![128; 4],
                u_stride: 2,
                v: vec![128; 4],
                v_stride: 2,
            },
        };
        assert!(i420.is_valid());

        let rgb565 = PendingVideoFrame {
            surface_id,
            width: 4,
            height: 2,
            format: VideoPixelFormat::Rgb565,
            pts_ms: 20,
            planes: VideoPlanes::Rgb565 {
                data: vec![0; 16],
                stride: 8,
            },
        };
        assert!(rgb565.is_valid());

        let zero_handle = PendingVideoFrame {
            surface_id,
            width: 1920,
            height: 1080,
            format: VideoPixelFormat::ExternalGpu,
            pts_ms: 30,
            planes: VideoPlanes::ExternalHandle { handle: 0 },
        };
        assert!(!zero_handle.is_valid());

        let valid_handle = PendingVideoFrame {
            planes: VideoPlanes::ExternalHandle { handle: 42 },
            ..zero_handle
        };
        assert!(valid_handle.is_valid());
    }

    #[test]
    fn video_surface_command_serde_translate_and_opacity() {
        assert_eq!(VideoFit::default(), VideoFit::Contain);
        let cmd = DrawCommand::VideoSurface {
            rect: Rect::new(10.0, 20.0, 320.0, 180.0),
            radius: 12.0,
            surface_id: 77,
            fit: VideoFit::Cover,
            opacity: 0.8,
        };
        let mut dl = DisplayList::new();
        dl.push(cmd.clone());
        let json = serde_json::to_string(&dl).expect("serialize video surface");
        let decoded: DisplayList = serde_json::from_str(&json).expect("deserialize video surface");
        assert_eq!(decoded, dl);

        let moved = cmd.translate(5.0, -4.0);
        assert_eq!(
            moved,
            DrawCommand::VideoSurface {
                rect: Rect::new(15.0, 16.0, 320.0, 180.0),
                radius: 12.0,
                surface_id: 77,
                fit: VideoFit::Cover,
                opacity: 0.8,
            }
        );

        let faded = cmd.scale_opacity(0.5);
        match faded {
            DrawCommand::VideoSurface { opacity, .. } => {
                assert!((opacity - 0.4).abs() < 1e-6);
            }
            other => panic!("expected VideoSurface, got {other:?}"),
        }
    }
}
