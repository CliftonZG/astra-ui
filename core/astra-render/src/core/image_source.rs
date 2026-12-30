//! Zero-friction RGBA8 image upload queue shared across all Astra renderer backends.
//!
//! Lets declarative views (e.g. `rgba_image(id, w, h, bytes)`) submit dynamically generated
//! bitmaps (QR codes, charts, `image::DynamicImage::into_rgba8()`) without needing a reference
//! to a specific GPU backend (`wgpu`, `metal`, or software). Updates for the same `id` coalesce
//! so rapid keystrokes never build a backlog.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// Decoded RGBA8 bitmap queued for upload into the active renderer backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRgbaImage {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

static NEXT_DYNAMIC_ID: AtomicU64 = AtomicU64::new(1_000_000_000);
static PENDING_IMAGES: OnceLock<Mutex<Vec<PendingRgbaImage>>> = OnceLock::new();

fn queue() -> &'static Mutex<Vec<PendingRgbaImage>> {
    PENDING_IMAGES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Allocates a globally unique texture ID in the dynamic range (`>= 1_000_000_000`) so it
/// never collides with low app-chosen static IDs (`1, 2, 3, ...`).
#[must_use]
pub fn allocate_image_id() -> u64 {
    NEXT_DYNAMIC_ID.fetch_add(1, Ordering::Relaxed)
}

/// Queues an RGBA8 bitmap for upload into the active renderer backend on the next frame.
///
/// If a pending upload already exists for `id`, it is replaced in place (coalesced).
/// Returns `false` if dimensions are zero or `rgba.len() < width * height * 4`.
pub fn submit_rgba_image(id: u64, width: u32, height: u32, rgba: Vec<u8>) -> bool {
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if width == 0 || height == 0 || expected == 0 || rgba.len() < expected {
        return false;
    }
    if let Ok(mut pending) = queue().lock() {
        if let Some(slot) = pending.iter_mut().find(|img| img.id == id) {
            slot.width = width;
            slot.height = height;
            slot.rgba = rgba;
        } else {
            pending.push(PendingRgbaImage {
                id,
                width,
                height,
                rgba,
            });
        }
    }
    true
}

pub(crate) fn has_pending() -> bool {
    PENDING_IMAGES
        .get()
        .is_some_and(|queue| queue.lock().is_ok_and(|items| !items.is_empty()))
}

/// Drains all pending RGBA8 uploads without allocating when the queue is empty.
#[must_use]
pub fn take_pending_rgba_images() -> Vec<PendingRgbaImage> {
    let Some(lock) = PENDING_IMAGES.get() else {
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

    #[test]
    fn submit_validates_bounds_and_coalesces_same_id() {
        let _ = take_pending_rgba_images();
        let id = allocate_image_id();
        assert!(id >= 1_000_000_000);
        assert!(!submit_rgba_image(id, 0, 4, vec![]));
        assert!(!submit_rgba_image(id, 2, 2, vec![0; 15]));
        assert!(submit_rgba_image(id, 2, 2, vec![1; 16]));
        assert!(submit_rgba_image(id, 2, 2, vec![2; 16]));

        let drained = take_pending_rgba_images();
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].id, id);
        assert_eq!(drained[0].rgba[0], 2);
        assert!(take_pending_rgba_images().is_empty());
    }
}
