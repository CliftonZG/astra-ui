//! Non-blocking bridge from [`astra_image::ImageCache`] to [`crate::WgpuBackend`] texture slots.
//!
//! Matches newly evicted GPU texture IDs against newly decoded images with identical dimensions
//! so scrolling through thousands of thumbnails recycles existing `wgpu::Texture` + `BindGroup`
//! allocations via `queue.write_texture` instead of stalling the allocator.

use crate::WgpuBackend;
use astra_image::{DecodedImage, ImageCache};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Summary returned by [`GpuImageBridge::sync_from_cache`] so hosts know whether to redraw.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImageSyncStats {
    pub uploaded: usize,
    pub recycled: usize,
    pub evicted: usize,
    pub live_gpu_textures: usize,
}

impl ImageSyncStats {
    /// Returns `true` if any texture was uploaded, recycled, or evicted this frame.
    #[must_use]
    pub fn changed(self) -> bool {
        self.uploaded > 0 || self.recycled > 0 || self.evicted > 0
    }
}

/// Action planned for a single decoded image upload against the GPU slot pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotPlan {
    Recycle(u64),
    Upload,
}

/// Tracks live GPU texture dimensions and pools evicted slots for zero-churn reuse.
pub struct GpuImageBridge {
    live_dims: HashMap<u64, (u32, u32)>,
    idle_pool: VecDeque<(u64, u32, u32)>,
    max_idle_slots: usize,
}

impl Default for GpuImageBridge {
    fn default() -> Self {
        Self::new(16)
    }
}

impl GpuImageBridge {
    /// Creates a new bridge keeping up to `max_idle_slots` evicted textures warm for recycling.
    #[must_use]
    pub fn new(max_idle_slots: usize) -> Self {
        Self {
            live_dims: HashMap::new(),
            idle_pool: VecDeque::new(),
            max_idle_slots,
        }
    }

    /// Returns how many textures are currently tracked as live on the GPU.
    #[must_use]
    pub fn live_count(&self) -> usize {
        self.live_dims.len()
    }

    /// Returns how many evicted texture slots are currently warm in the recycle pool.
    #[must_use]
    pub fn idle_count(&self) -> usize {
        self.idle_pool.len()
    }

    /// Polls `cache` without blocking, recycles matching evicted GPU texture slots for newly
    /// decoded images, uploads new slots when no matching size is pooled, and frees overflow.
    pub fn sync_from_cache(
        &mut self,
        cache: &mut ImageCache,
        backend: &mut WgpuBackend,
    ) -> ImageSyncStats {
        let _ = cache.poll_ready();
        let evicted = cache.drain_evicted();
        let ready = cache.drain_ready();
        self.sync_events(&evicted, &ready, backend)
    }

    /// Applies pre-drained evicted IDs and ready images against `backend`.
    pub fn sync_events(
        &mut self,
        evicted: &[u64],
        ready: &[(u64, Arc<DecodedImage>)],
        backend: &mut WgpuBackend,
    ) -> ImageSyncStats {
        self.stage_evicted(evicted);
        let mut stats = ImageSyncStats::default();
        for (new_id, img) in ready {
            if self.live_dims.contains_key(new_id) || evicted.contains(new_id) {
                continue;
            }
            match self.plan_slot(*new_id, img.width, img.height) {
                SlotPlan::Recycle(old_id) => {
                    backend.recycle_image(old_id, *new_id, img.width, img.height, &img.rgba);
                    stats.recycled += 1;
                }
                SlotPlan::Upload => {
                    backend.upload_image(*new_id, img.width, img.height, &img.rgba);
                    stats.uploaded += 1;
                }
            }
        }
        for old_id in self.drain_overflow_idle() {
            backend.remove_image(old_id);
            stats.evicted += 1;
        }
        stats.live_gpu_textures = self.live_dims.len();
        stats
    }

    fn stage_evicted(&mut self, evicted: &[u64]) {
        for &id in evicted {
            if let Some((w, h)) = self.live_dims.remove(&id) {
                self.idle_pool.push_back((id, w, h));
            }
        }
    }

    fn plan_slot(&mut self, new_id: u64, width: u32, height: u32) -> SlotPlan {
        if let Some(pos) = self
            .idle_pool
            .iter()
            .position(|(_, w, h)| *w == width && *h == height)
        {
            let (old_id, _, _) = self.idle_pool.remove(pos).expect("index verified");
            self.live_dims.insert(new_id, (width, height));
            SlotPlan::Recycle(old_id)
        } else {
            self.live_dims.insert(new_id, (width, height));
            SlotPlan::Upload
        }
    }

    fn drain_overflow_idle(&mut self) -> Vec<u64> {
        let mut freed = Vec::new();
        while self.idle_pool.len() > self.max_idle_slots {
            if let Some((old_id, _, _)) = self.idle_pool.pop_front() {
                freed.push(old_id);
            }
        }
        freed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recycles_matching_evicted_slot_and_caps_idle_pool() {
        let mut bridge = GpuImageBridge::new(1);
        assert_eq!(bridge.plan_slot(1, 256, 160), SlotPlan::Upload);
        assert_eq!(bridge.plan_slot(2, 256, 160), SlotPlan::Upload);
        assert_eq!(bridge.plan_slot(3, 64, 64), SlotPlan::Upload);
        assert_eq!(bridge.live_count(), 3);

        // Evict #1 (256x160) and #3 (64x64) -> #4 (256x160) must recycle #1.
        bridge.stage_evicted(&[1, 3]);
        assert_eq!(bridge.plan_slot(4, 256, 160), SlotPlan::Recycle(1));
        assert_eq!(bridge.idle_count(), 1); // #3 (64x64) remains warm

        // Evicting another slot overflows max_idle_slots (1) and frees oldest (#3).
        bridge.stage_evicted(&[2]);
        let freed = bridge.drain_overflow_idle();
        assert_eq!(freed, vec![3]);
        assert_eq!(bridge.idle_count(), 1);
    }
}
