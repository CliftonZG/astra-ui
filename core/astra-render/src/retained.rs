//! Shared retained-renderer primitives used by both `astra-render-wgpu` and `astra-render-metal`:
//!
//! - [`FrameStats`] — real-time compositing telemetry (partial-damage hits vs full rebuilds).
//! - [`LayerLifecycle`] — single source of truth for lazy offscreen-layer grow/shrink/reclaim timing.
//! - [`Mailbox`] / [`StagedFrame`] / [`WorkBatch`] — generic atomic single-slot coalescing mailbox
//!   with overlap-collapsing damage merging (zero double-blending, zero torn resize frames).

use crate::display_list::{DisplayList, Rect};
use crate::effects::EffectQuality;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Real-time GPU compositing telemetry proving partial-damage hits vs full backdrop rebuilds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameStats {
    pub last_path: &'static str,
    pub backdrop_cache_hits: u64,
    pub full_backdrop_renders: u64,
    pub overlay_vertices: usize,
    pub damage_pixels: u64,
    pub total_pixels: u64,
}

/// Shared lazy offscreen-layer sizing and idle-reclaim policy across GPU backends.
#[derive(Debug, Clone, Copy)]
pub struct LayerLifecycle {
    pub reclaim_idle: Duration,
    pub shrink_idle: Duration,
    pub shrink_step: u32,
    pub grow_step: u32,
    pub shrink_area_pct: u64,
}

impl Default for LayerLifecycle {
    fn default() -> Self {
        Self {
            reclaim_idle: Duration::from_secs(15),
            shrink_idle: Duration::from_secs(60),
            shrink_step: 256,
            grow_step: 512,
            shrink_area_pct: 75,
        }
    }
}

impl LayerLifecycle {
    /// Rounds `(width, height)` up to `shrink_step` for initial allocation or idle shrink.
    #[must_use]
    pub fn target_size(&self, width: u32, height: u32) -> (u32, u32) {
        let step = self.shrink_step.max(1);
        (width.div_ceil(step) * step, height.div_ceil(step) * step)
    }

    /// Rounds a growing layer up to `grow_step` so drag-resize bursts halve reallocation churn.
    #[must_use]
    pub fn grown_size(&self, cur: (u32, u32), needed: (u32, u32)) -> (u32, u32) {
        let step = self.grow_step.max(1);
        (
            needed.0.max(cur.0).div_ceil(step) * step,
            needed.1.max(cur.1).div_ceil(step) * step,
        )
    }

    /// Returns remaining cooldown before releasing idle offscreen layers when glass is inactive.
    #[must_use]
    pub fn time_until_reclaim(
        &self,
        has_layers: bool,
        has_active_glass: bool,
        last_glass_used_at: Option<Instant>,
    ) -> Option<Duration> {
        if !has_layers || has_active_glass {
            return None;
        }
        let elapsed = last_glass_used_at
            .map(|t| t.elapsed())
            .unwrap_or(self.reclaim_idle);
        Some(self.reclaim_idle.saturating_sub(elapsed))
    }

    /// Returns remaining cooldown before shrinking oversized offscreen layers while glass stays open.
    #[must_use]
    pub fn time_until_shrink(
        &self,
        backing: (u32, u32),
        active: (u32, u32),
        has_active_glass: bool,
        surface_dirty: bool,
        last_resize_at: Instant,
    ) -> Option<Duration> {
        if !has_active_glass || surface_dirty || active.0 == 0 || active.1 == 0 {
            return None;
        }
        let (target_w, target_h) = self.target_size(active.0, active.1);
        let backing_px = u64::from(backing.0) * u64::from(backing.1);
        let active_px = u64::from(active.0) * u64::from(active.1);
        if (target_w < backing.0 || target_h < backing.1)
            && active_px * 100 < backing_px * self.shrink_area_pct
        {
            Some(self.shrink_idle.saturating_sub(last_resize_at.elapsed()))
        } else {
            None
        }
    }
}

/// Cached display-list update for a single retained backdrop node.
#[derive(Clone)]
pub struct NodeUpdate<S> {
    pub list: DisplayList,
    pub width: f32,
    pub height: f32,
    pub style: S,
}

/// Overlay display-list frame submitted alongside a present request.
#[derive(Clone)]
pub struct OverlayFrame<S> {
    pub list: DisplayList,
    pub width: f32,
    pub height: f32,
    pub style: S,
}

/// Full backdrop rebuild or partial-damage overlay present mode.
#[derive(Clone)]
pub enum PresentKind {
    FullBackdrop,
    OverlayPartial(Vec<Rect>),
}

/// Coalesced frame awaiting execution on the dedicated render thread.
#[derive(Clone)]
pub struct PendingFrame<S> {
    pub overlay: Option<OverlayFrame<S>>,
    pub present: PresentKind,
}

/// UI-thread staging buffer committed atomically into [`Mailbox`] on present.
pub struct StagedFrame<S> {
    pub clear_color: Option<[f64; 4]>,
    pub effect_quality: Option<EffectQuality>,
    pub scale_factor: Option<f64>,
    pub resize: Option<(u32, u32)>,
    pub removed_backdrop_nodes: Vec<u64>,
    pub updated_backdrop_nodes: BTreeMap<u64, NodeUpdate<S>>,
    pub overlay: Option<OverlayFrame<S>>,
}

impl<S> Default for StagedFrame<S> {
    fn default() -> Self {
        Self {
            clear_color: None,
            effect_quality: None,
            scale_factor: None,
            resize: None,
            removed_backdrop_nodes: Vec::new(),
            updated_backdrop_nodes: BTreeMap::new(),
            overlay: None,
        }
    }
}

/// Drained batch of state mutations + optional frame consumed by the background render thread.
pub struct WorkBatch<S> {
    pub clear_color: Option<[f64; 4]>,
    pub effect_quality: Option<EffectQuality>,
    pub scale_factor: Option<f64>,
    pub resize: Option<(u32, u32)>,
    pub removed_backdrop_nodes: Vec<u64>,
    pub updated_backdrop_nodes: BTreeMap<u64, NodeUpdate<S>>,
    pub pending_frame: Option<PendingFrame<S>>,
}

/// Single-slot coalescing frame mailbox shared between `ThreadedWgpuRenderer` and
/// `ThreadedMetalRenderer`.
pub struct Mailbox<S> {
    pub clear_color: Option<[f64; 4]>,
    pub effect_quality: Option<EffectQuality>,
    pub scale_factor: Option<f64>,
    pub resize: Option<(u32, u32)>,
    pub removed_backdrop_nodes: Vec<u64>,
    pub updated_backdrop_nodes: BTreeMap<u64, NodeUpdate<S>>,
    pub pending_frame: Option<PendingFrame<S>>,
    pub paused: bool,
    pub shutdown: bool,
}

impl<S> Default for Mailbox<S> {
    fn default() -> Self {
        Self {
            clear_color: None,
            effect_quality: None,
            scale_factor: None,
            resize: None,
            removed_backdrop_nodes: Vec::new(),
            updated_backdrop_nodes: BTreeMap::new(),
            pending_frame: None,
            paused: false,
            shutdown: false,
        }
    }
}

impl<S> Mailbox<S> {
    #[must_use]
    pub fn has_work(&self) -> bool {
        self.shutdown
            || (!self.paused
                && (self.clear_color.is_some()
                    || self.effect_quality.is_some()
                    || self.scale_factor.is_some()
                    || self.resize.is_some()
                    || !self.removed_backdrop_nodes.is_empty()
                    || !self.updated_backdrop_nodes.is_empty()
                    || self.pending_frame.is_some()))
    }

    /// Merges a new present request without ever downgrading `FullBackdrop` to `OverlayPartial`
    /// or double-blending overlapping semi-transparent overlay damage rects.
    pub fn merge_present(&mut self, overlay: Option<OverlayFrame<S>>, present: PresentKind) {
        let next_present = match (self.pending_frame.take().map(|p| p.present), present) {
            (Some(PresentKind::FullBackdrop), _) | (_, PresentKind::FullBackdrop) => {
                PresentKind::FullBackdrop
            }
            (Some(PresentKind::OverlayPartial(mut prev)), PresentKind::OverlayPartial(next)) => {
                for r in next {
                    merge_damage_rect(&mut prev, r);
                }
                PresentKind::OverlayPartial(prev)
            }
            (None, PresentKind::OverlayPartial(next)) => {
                let mut merged = Vec::with_capacity(next.len());
                for r in next {
                    merge_damage_rect(&mut merged, r);
                }
                PresentKind::OverlayPartial(merged)
            }
        };
        self.pending_frame = Some(PendingFrame {
            overlay,
            present: next_present,
        });
    }

    /// Commits a UI-staged frame atomically so the worker never observes a resize mismatched
    /// with half-updated backdrop nodes.
    pub fn apply_staged(&mut self, staged: StagedFrame<S>, present: PresentKind) {
        if let Some(c) = staged.clear_color {
            self.clear_color = Some(c);
        }
        if let Some(q) = staged.effect_quality {
            self.effect_quality = Some(q);
        }
        if let Some(s) = staged.scale_factor {
            self.scale_factor = Some(s);
        }
        if let Some(r) = staged.resize {
            self.resize = Some(r);
        }
        for id in staged.removed_backdrop_nodes {
            self.updated_backdrop_nodes.remove(&id);
            self.removed_backdrop_nodes.push(id);
        }
        for (id, upd) in staged.updated_backdrop_nodes {
            self.updated_backdrop_nodes.insert(id, upd);
        }
        let effective = if self.resize.is_some()
            || !self.updated_backdrop_nodes.is_empty()
            || !self.removed_backdrop_nodes.is_empty()
        {
            PresentKind::FullBackdrop
        } else {
            present
        };
        self.merge_present(staged.overlay, effective);
    }

    pub fn take_batch(&mut self) -> WorkBatch<S> {
        WorkBatch {
            clear_color: self.clear_color.take(),
            effect_quality: self.effect_quality.take(),
            scale_factor: self.scale_factor.take(),
            resize: self.resize.take(),
            removed_backdrop_nodes: std::mem::take(&mut self.removed_backdrop_nodes),
            updated_backdrop_nodes: std::mem::take(&mut self.updated_backdrop_nodes),
            pending_frame: self.pending_frame.take(),
        }
    }
}

/// Inserts `incoming` into `rects`, collapsing any overlapping rects via union so semi-transparent
/// overlays are never double-blended.
pub fn merge_damage_rect(rects: &mut Vec<Rect>, mut incoming: Rect) {
    if incoming.width <= 0.0 || incoming.height <= 0.0 {
        return;
    }
    let mut i = 0;
    while i < rects.len() {
        if rects[i].intersect(incoming).is_some() {
            incoming = rects[i].union(incoming);
            rects.swap_remove(i);
        } else {
            i += 1;
        }
    }
    rects.push(incoming);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailbox_never_downgrades_full_backdrop_and_collapses_overlaps() {
        let mut mb: Mailbox<u8> = Mailbox::default();
        let r1 = Rect::new(0.0, 40.0, 1440.0, 2.0);
        let r2 = Rect::new(100.0, 40.0, 400.0, 2.0);
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1]));
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r2]));
        match mb.take_batch().pending_frame.map(|f| f.present) {
            Some(PresentKind::OverlayPartial(rects)) => assert_eq!(rects, vec![r1]),
            _ => panic!("expected collapsed OverlayPartial"),
        }

        mb.merge_present(None, PresentKind::FullBackdrop);
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1]));
        assert!(matches!(
            mb.take_batch().pending_frame.map(|f| f.present),
            Some(PresentKind::FullBackdrop)
        ));
    }

    #[test]
    fn layer_lifecycle_computes_grow_shrink_and_reclaim() {
        let lc = LayerLifecycle::default();
        assert_eq!(lc.target_size(1440, 900), (1536, 1024));
        assert_eq!(lc.grown_size((1536, 1024), (2000, 1100)), (2048, 1536));
        assert_eq!(lc.time_until_reclaim(false, false, None), None);
        assert_eq!(lc.time_until_reclaim(true, true, None), None);
        assert_eq!(
            lc.time_until_reclaim(true, false, None),
            Some(Duration::ZERO)
        );
    }
}
