//! Pure-CPU video pool lifecycle, recycling, and LRU eviction tracker.

use super::types::VideoPlaneFormat;
use std::collections::{HashMap, VecDeque};

/// Configuration for [`super::VideoTexturePool`] capacity and texture recycling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoPoolConfig {
    /// Maximum number of active video surfaces retained before oldest-used eviction.
    pub max_active_surfaces: usize,
    /// Maximum number of idle plane sets kept warm for zero-allocation dimension reuse.
    pub max_idle_slots: usize,
}

impl Default for VideoPoolConfig {
    fn default() -> Self {
        Self {
            max_active_surfaces: 16,
            max_idle_slots: 8,
        }
    }
}

/// Allocation and reuse telemetry for [`super::VideoTexturePool`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VideoPoolStats {
    pub active_surfaces: usize,
    pub idle_slots: usize,
    pub external_surfaces: usize,
    pub allocations: u64,
    pub in_place_reuses: u64,
    pub idle_recycles: u64,
    pub evictions: u64,
}

/// Action chosen by [`VideoPoolTracker`] for an incoming Tier 2 upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolAction {
    /// Existing GPU textures on `surface_id` already match `(format, width, height)`.
    ReuseInPlace,
    /// Recycled an idle GPU texture set at `idle_index` matching `(format, width, height)`.
    RecycleIdle(usize),
    /// Allocate fresh GPU plane textures.
    Allocate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SlotKey {
    format: VideoPlaneFormat,
    width: u32,
    height: u32,
}

#[derive(Debug, Clone, Copy)]
struct TrackedEntry {
    key: SlotKey,
    last_used_tick: u64,
    is_external: bool,
}

/// Pure-CPU pool lifecycle and eviction state machine shared by [`super::VideoTexturePool`] and tests.
#[derive(Debug, Clone)]
pub struct VideoPoolTracker {
    config: VideoPoolConfig,
    tick: u64,
    active: HashMap<u64, TrackedEntry>,
    idle: VecDeque<SlotKey>,
    stats: VideoPoolStats,
}

impl VideoPoolTracker {
    /// Creates a new tracker with the given pool configuration.
    #[must_use]
    pub fn new(config: VideoPoolConfig) -> Self {
        Self {
            config,
            tick: 0,
            active: HashMap::new(),
            idle: VecDeque::new(),
            stats: VideoPoolStats::default(),
        }
    }

    /// Plans a Tier 2 planar upload for `surface_id`, returning the action and any evicted IDs.
    pub fn plan_upload(
        &mut self,
        surface_id: u64,
        format: VideoPlaneFormat,
        width: u32,
        height: u32,
    ) -> (PoolAction, Vec<u64>) {
        self.tick += 1;
        let key = SlotKey {
            format,
            width,
            height,
        };
        if let Some(entry) = self.active.get_mut(&surface_id) {
            if !entry.is_external && entry.key == key {
                entry.last_used_tick = self.tick;
                self.stats.in_place_reuses += 1;
                return (PoolAction::ReuseInPlace, Vec::new());
            }
            let old = self.active.remove(&surface_id).expect("verified key");
            if !old.is_external {
                self.push_idle(old.key);
            }
        }

        let action = if let Some(idx) = self.idle.iter().position(|k| *k == key) {
            self.idle.remove(idx);
            self.stats.idle_recycles += 1;
            PoolAction::RecycleIdle(idx)
        } else {
            self.stats.allocations += 1;
            PoolAction::Allocate
        };

        self.active.insert(
            surface_id,
            TrackedEntry {
                key,
                last_used_tick: self.tick,
                is_external: false,
            },
        );
        let evicted = self.enforce_capacity(surface_id);
        self.sync_counts();
        (action, evicted)
    }

    /// Records registration of a Tier 1 external GPU texture for `surface_id`.
    pub fn record_external(
        &mut self,
        surface_id: u64,
        format: VideoPlaneFormat,
        width: u32,
        height: u32,
    ) -> Vec<u64> {
        self.tick += 1;
        if let Some(old) = self.active.remove(&surface_id) {
            if !old.is_external {
                self.push_idle(old.key);
            }
        }
        self.active.insert(
            surface_id,
            TrackedEntry {
                key: SlotKey {
                    format,
                    width,
                    height,
                },
                last_used_tick: self.tick,
                is_external: true,
            },
        );
        let evicted = self.enforce_capacity(surface_id);
        self.sync_counts();
        evicted
    }

    /// Releases `surface_id`, moving Tier 2 textures into the idle pool (returning `true` if moved).
    pub fn release(&mut self, surface_id: u64) -> Option<bool> {
        let entry = self.active.remove(&surface_id)?;
        let parked_in_idle = if entry.is_external {
            false
        } else {
            self.push_idle(entry.key);
            true
        };
        self.sync_counts();
        Some(parked_in_idle)
    }

    /// Returns the current pool statistics snapshot.
    #[must_use]
    pub fn stats(&self) -> VideoPoolStats {
        self.stats
    }

    fn push_idle(&mut self, key: SlotKey) {
        if self.config.max_idle_slots == 0 {
            return;
        }
        while self.idle.len() >= self.config.max_idle_slots {
            self.idle.pop_front();
        }
        self.idle.push_back(key);
    }

    fn enforce_capacity(&mut self, protect_id: u64) -> Vec<u64> {
        let mut evicted = Vec::new();
        while self.active.len() > self.config.max_active_surfaces.max(1) {
            let Some((&victim_id, _)) = self
                .active
                .iter()
                .filter(|(&id, _)| id != protect_id)
                .min_by_key(|(_, e)| e.last_used_tick)
            else {
                break;
            };
            if let Some(entry) = self.active.remove(&victim_id) {
                if !entry.is_external {
                    self.push_idle(entry.key);
                }
                self.stats.evictions += 1;
                evicted.push(victim_id);
            }
        }
        evicted
    }

    fn sync_counts(&mut self) {
        self.stats.active_surfaces = self.active.len();
        self.stats.idle_slots = self.idle.len();
        self.stats.external_surfaces = self.active.values().filter(|e| e.is_external).count();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_reuses_in_place_recycles_idle_and_evicts_lru() {
        let mut tracker = VideoPoolTracker::new(VideoPoolConfig {
            max_active_surfaces: 2,
            max_idle_slots: 2,
        });

        let (a1, ev1) = tracker.plan_upload(1, VideoPlaneFormat::Nv12, 1280, 720);
        assert_eq!(a1, PoolAction::Allocate);
        assert!(ev1.is_empty());

        let (a2, ev2) = tracker.plan_upload(1, VideoPlaneFormat::Nv12, 1280, 720);
        assert_eq!(a2, PoolAction::ReuseInPlace);
        assert!(ev2.is_empty());

        let (a3, _) = tracker.plan_upload(2, VideoPlaneFormat::I420, 640, 360);
        assert_eq!(a3, PoolAction::Allocate);

        let (a4, ev4) = tracker.plan_upload(3, VideoPlaneFormat::Nv12, 1920, 1080);
        assert_eq!(a4, PoolAction::Allocate);
        assert_eq!(ev4, vec![1]);
        assert_eq!(tracker.stats().evictions, 1);
        assert_eq!(tracker.stats().idle_slots, 1);

        let (a5, ev5) = tracker.plan_upload(4, VideoPlaneFormat::Nv12, 1280, 720);
        assert_eq!(a5, PoolAction::RecycleIdle(0));
        assert_eq!(ev5, vec![2]);
        assert_eq!(tracker.stats().idle_recycles, 1);
        assert_eq!(tracker.stats().allocations, 3);
    }

    #[test]
    fn tracker_external_surfaces_do_not_enter_idle_pool() {
        let mut tracker = VideoPoolTracker::new(VideoPoolConfig::default());
        tracker.record_external(10, VideoPlaneFormat::Rgba8, 1920, 1080);
        assert_eq!(tracker.stats().external_surfaces, 1);

        let parked = tracker.release(10);
        assert_eq!(parked, Some(false));
        assert_eq!(tracker.stats().idle_slots, 0);
        assert_eq!(tracker.stats().external_surfaces, 0);
    }
}
