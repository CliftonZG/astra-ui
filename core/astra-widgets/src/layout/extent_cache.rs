//! Keyed variable-extent cache and prefix-index for virtualized lazy containers.

use crate::virtual_list::LazyMetrics;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

const EXTENT_EPSILON: f32 = 0.5;
const DEFAULT_MAX_CACHED_KEYS: usize = 4096;

/// Cached primary-axis extents keyed by stable item key, paired with lazy prefix offsets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtentCache {
    estimated_extent: f32,
    spacing: f32,
    max_cached_keys: usize,
    measured_by_key: BTreeMap<String, f32>,
    recency: VecDeque<String>,
    revision: u64,
    cached_key_count: usize,
    cached_total_items: usize,
    cached_revision: u64,
    prefix_offsets: Vec<f32>,
}

impl ExtentCache {
    /// Creates an extent cache from fixed [`LazyMetrics`] defaults.
    #[must_use]
    pub fn from_metrics(metrics: LazyMetrics) -> Self {
        Self::new(metrics.item_extent, metrics.spacing)
    }

    /// Creates an extent cache with an estimated item extent and spacing.
    #[must_use]
    pub fn new(estimated_extent: f32, spacing: f32) -> Self {
        Self {
            estimated_extent: estimated_extent.max(1.0),
            spacing: spacing.max(0.0),
            max_cached_keys: DEFAULT_MAX_CACHED_KEYS,
            measured_by_key: BTreeMap::new(),
            recency: VecDeque::new(),
            revision: 1,
            cached_key_count: 0,
            cached_total_items: 0,
            cached_revision: 0,
            prefix_offsets: Vec::new(),
        }
    }

    /// Current cache revision; only increments on meaningful extent or config changes.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Updates fallback extent and spacing, bumping revision only when changed.
    pub fn update_defaults(&mut self, estimated_extent: f32, spacing: f32) -> bool {
        let next_est = estimated_extent.max(1.0);
        let next_spacing = spacing.max(0.0);
        let changed = (next_est - self.estimated_extent).abs() > EXTENT_EPSILON
            || (next_spacing - self.spacing).abs() > EXTENT_EPSILON;
        if changed {
            self.estimated_extent = next_est;
            self.spacing = next_spacing;
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Records a measured extent for `key` (optionally namespaced by `content_type`); returns `true` only if it changed beyond epsilon.
    pub fn record_measured(&mut self, key: &str, content_type: Option<&str>, extent: f32) -> bool {
        if !extent.is_finite() || extent <= 0.0 || key.is_empty() {
            return false;
        }
        let cache_key = match content_type {
            Some(ct) if !ct.is_empty() => format!("{ct}::{key}"),
            _ => key.to_owned(),
        };
        let changed = match self.measured_by_key.get(&cache_key) {
            Some(&prev) => (extent - prev).abs() > EXTENT_EPSILON,
            None => true,
        };
        self.measured_by_key.insert(cache_key.clone(), extent);
        self.touch_recency(&cache_key);
        self.evict_if_needed();
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Returns the currently cached measured extent for `(key, content_type)`, if any.
    #[must_use]
    pub fn measured_extent(&self, key: &str, content_type: Option<&str>) -> Option<f32> {
        let cache_key = Self::cache_key(key, content_type);
        self.measured_by_key
            .get(&cache_key)
            .or_else(|| self.measured_by_key.get(key))
            .copied()
    }

    /// Invalidates a single cached item by key without discarding unrelated measurements.
    ///
    /// Returns `true` if a cached entry was present and removed.
    pub fn invalidate_key(&mut self, key: &str, content_type: Option<&str>) -> bool {
        self.remove_key(key, content_type)
    }

    /// Invalidates a single item at `index` and incrementally patches `prefix_offsets` from
    /// `index` onward back to `estimated_extent` without clearing any other cached keys.
    ///
    /// Updating the tail item (e.g. a streaming chat turn) runs in O(1) time.
    pub fn invalidate_index(
        &mut self,
        index: usize,
        key: &str,
        content_type: Option<&str>,
    ) -> bool {
        let prev_rev = self.revision;
        let removed = self.remove_key(key, content_type);
        if self.can_patch_prefix_at(index, prev_rev) {
            self.patch_prefix_at(index, self.estimated_extent);
            self.cached_revision = self.revision;
        }
        removed
    }

    /// Updates the measured extent of a single item at `index` and incrementally shifts
    /// `prefix_offsets[index + 1..]` in place without rebuilding earlier rows or discarding
    /// other cached keys. Updating the tail item runs in O(1) time.
    pub fn update_item_extent(
        &mut self,
        index: usize,
        key: &str,
        content_type: Option<&str>,
        extent: f32,
    ) -> bool {
        let prev_rev = self.revision;
        let changed = self.record_measured(key, content_type, extent);
        if changed && self.can_patch_prefix_at(index, prev_rev) {
            self.patch_prefix_at(index, extent.max(1.0));
            self.cached_revision = self.revision;
        }
        changed
    }

    /// Evicts a single cached key on explicit disposal.
    pub fn remove_key(&mut self, key: &str, content_type: Option<&str>) -> bool {
        let cache_key = Self::cache_key(key, content_type);
        let removed = self.measured_by_key.remove(&cache_key).is_some();
        if removed {
            self.recency.retain(|k| k != &cache_key);
            self.revision = self.revision.wrapping_add(1);
        }
        removed
    }

    fn cache_key(key: &str, content_type: Option<&str>) -> String {
        match content_type {
            Some(ct) if !ct.is_empty() => format!("{ct}::{key}"),
            _ => key.to_owned(),
        }
    }

    fn can_patch_prefix_at(&self, index: usize, prev_rev: u64) -> bool {
        self.cached_revision == prev_rev
            && self.cached_total_items > 0
            && index < self.cached_total_items
            && self.prefix_offsets.len() == self.cached_total_items + 1
    }

    fn patch_prefix_at(&mut self, index: usize, next_extent: f32) {
        let gap = if index + 1 < self.cached_total_items {
            self.spacing
        } else {
            0.0
        };
        let old_extent =
            (self.prefix_offsets[index + 1] - self.prefix_offsets[index] - gap).max(1.0);
        let delta = next_extent.max(1.0) - old_extent;
        if delta.abs() <= f32::EPSILON {
            return;
        }
        for slot in &mut self.prefix_offsets[index + 1..] {
            *slot = (*slot + delta).max(0.0);
        }
        self.cached_key_count = self.measured_by_key.len();
    }

    /// Clears all measured extents (for host resets or workspace switches).
    pub fn clear_measured(&mut self) {
        if !self.measured_by_key.is_empty() {
            self.measured_by_key.clear();
            self.recency.clear();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Rebuilds the lazy prefix-offset table when `total_items` or `revision` changes.
    pub fn ensure_prefix_offsets(&mut self, total_items: usize, key_at: impl Fn(usize) -> String) {
        self.ensure_prefix_offsets_typed(total_items, key_at, |_| None);
    }

    /// Rebuilds the lazy prefix-offset table with `content_type` namespacing.
    pub fn ensure_prefix_offsets_typed(
        &mut self,
        total_items: usize,
        key_at: impl Fn(usize) -> String,
        content_type_at: impl Fn(usize) -> Option<String>,
    ) {
        if total_items == 0 {
            self.prefix_offsets.clear();
            self.cached_total_items = 0;
            self.cached_revision = self.revision;
            return;
        }
        if self.cached_total_items == total_items
            && self.cached_revision == self.revision
            && self.prefix_offsets.len() == total_items + 1
        {
            return;
        }
        let mut offsets = Vec::with_capacity(total_items + 1);
        offsets.push(0.0);
        let mut cursor = 0.0_f32;
        for idx in 0..total_items {
            let key = key_at(idx);
            let content_type = content_type_at(idx);
            let cache_key = match content_type {
                Some(ref ct) if !ct.is_empty() => format!("{ct}::{key}"),
                _ => key.clone(),
            };
            let extent = self
                .measured_by_key
                .get(&cache_key)
                .or_else(|| self.measured_by_key.get(&key))
                .copied()
                .unwrap_or(self.estimated_extent)
                .max(1.0);
            cursor += extent;
            if idx + 1 < total_items {
                cursor += self.spacing;
            }
            offsets.push(cursor);
        }
        self.prefix_offsets = offsets;
        self.cached_total_items = total_items;
        self.cached_revision = self.revision;
        self.cached_key_count = self.measured_by_key.len();
    }

    /// Cumulative start offset for `index` after [`Self::ensure_prefix_offsets`].
    #[must_use]
    pub fn start_offset(&self, index: usize) -> f32 {
        if self.prefix_offsets.is_empty() {
            let stride = self.estimated_extent + self.spacing;
            return index as f32 * stride;
        }
        self.prefix_offsets
            .get(index)
            .copied()
            .unwrap_or_else(|| *self.prefix_offsets.last().unwrap_or(&0.0))
    }

    /// Total scrollable extent across all items.
    #[must_use]
    pub fn content_extent(&self, total_items: usize) -> f32 {
        if total_items == 0 {
            return 0.0;
        }
        if self.cached_total_items == total_items && !self.prefix_offsets.is_empty() {
            return *self.prefix_offsets.last().unwrap_or(&0.0);
        }
        total_items as f32 * self.estimated_extent
            + total_items.saturating_sub(1) as f32 * self.spacing
    }

    /// Binary search for the first item index whose start offset is `<= offset`.
    #[must_use]
    pub fn index_at_offset(&self, offset: f32, total_items: usize) -> usize {
        if total_items == 0 {
            return 0;
        }
        let target = offset.max(0.0);
        if self.cached_total_items != total_items || self.prefix_offsets.len() != total_items + 1 {
            let stride = self.estimated_extent + self.spacing;
            return ((target / stride).floor() as usize).min(total_items - 1);
        }
        let pos = self.prefix_offsets[..total_items].partition_point(|&start| start <= target);
        pos.saturating_sub(1).min(total_items - 1)
    }

    /// Number of measured keys currently retained.
    #[must_use]
    pub fn measured_len(&self) -> usize {
        self.cached_key_count.max(self.measured_by_key.len())
    }

    fn touch_recency(&mut self, key: &str) {
        if let Some(pos) = self.recency.iter().position(|k| k == key) {
            self.recency.remove(pos);
        }
        self.recency.push_back(key.to_owned());
    }

    fn evict_if_needed(&mut self) {
        while self.measured_by_key.len() > self.max_cached_keys {
            let Some(oldest) = self.recency.pop_front() else {
                break;
            };
            self.measured_by_key.remove(&oldest);
        }
    }
}
