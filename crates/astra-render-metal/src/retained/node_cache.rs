//! Retained per-node Metal `UnifiedFramePlan` cache aware of glyph-atlas recycling,
//! DPI scale changes, drawable resizes, and effect quality changes.

use crate::encoders::frame::{build_unified_frame_plan, OrderedDrawBatch, UnifiedFrameConfig, UnifiedFramePlan};
use astra_render::{DisplayList, EffectQuality};
use astra_text::{FontStyle, TextEngine};
use std::collections::BTreeMap;

struct CachedMetalNode {
    list: DisplayList,
    logical_w: f32,
    logical_h: f32,
    style: FontStyle,
    plan: UnifiedFramePlan,
    atlas_epoch: u64,
    scale_factor: f32,
    drawable_size: (u64, u64),
    effect_quality: EffectQuality,
}

/// Surface context for updating a cached backdrop node.
#[derive(Clone, Copy)]
pub(crate) struct MetalNodeCtx {
    pub logical_w: f32,
    pub logical_h: f32,
    pub scale_factor: f32,
    pub drawable_size: (u64, u64),
    pub style: FontStyle,
    pub effect_quality: EffectQuality,
}

#[derive(Default)]
pub(crate) struct MetalNodeCache {
    nodes: BTreeMap<u64, CachedMetalNode>,
    generation: u64,
}

impl MetalNodeCache {
    pub(crate) fn new() -> Self {
        Self {
            nodes: BTreeMap::new(),
            generation: 0,
        }
    }

    /// Monotonic counter bumped whenever any cached backdrop node changes or re-tessellates.
    #[must_use]
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn update_node(
        &mut self,
        node_id: u64,
        list: &DisplayList,
        ctx: MetalNodeCtx,
        text_engine: &mut TextEngine,
    ) {
        let cfg = UnifiedFrameConfig {
            viewport: (ctx.logical_w, ctx.logical_h),
            scale_factor: ctx.scale_factor,
            drawable_size: ctx.drawable_size,
            default_style: ctx.style,
            effect_quality: ctx.effect_quality,
        };
        let plan = build_unified_frame_plan(list, text_engine, &cfg);
        let atlas_epoch = text_engine.atlas_epoch();
        self.nodes.insert(
            node_id,
            CachedMetalNode {
                list: list.clone(),
                logical_w: ctx.logical_w,
                logical_h: ctx.logical_h,
                style: ctx.style,
                plan,
                atlas_epoch,
                scale_factor: ctx.scale_factor,
                drawable_size: ctx.drawable_size,
                effect_quality: ctx.effect_quality,
            },
        );
        self.generation = self.generation.wrapping_add(1);
    }

    pub(crate) fn remove_node(&mut self, node_id: u64) -> bool {
        let removed = self.nodes.remove(&node_id).is_some();
        if removed {
            self.generation = self.generation.wrapping_add(1);
        }
        removed
    }

    /// Re-tessellates any cached nodes invalidated by a glyph-atlas recycle, DPI change,
    /// drawable resize, or effect-quality change.
    pub(crate) fn refresh_stale(
        &mut self,
        scale_factor: f32,
        drawable_size: (u64, u64),
        effect_quality: EffectQuality,
        text_engine: &mut TextEngine,
    ) {
        let mut changed = false;
        for _ in 0..3 {
            let current_epoch = text_engine.atlas_epoch();
            let mut recycled = false;
            for node in self.nodes.values_mut() {
                if node.atlas_epoch != current_epoch
                    || node.scale_factor != scale_factor
                    || node.drawable_size != drawable_size
                    || node.effect_quality != effect_quality
                {
                    let cfg = UnifiedFrameConfig {
                        viewport: (node.logical_w, node.logical_h),
                        scale_factor,
                        drawable_size,
                        default_style: node.style,
                        effect_quality,
                    };
                    node.plan = build_unified_frame_plan(&node.list, text_engine, &cfg);
                    node.atlas_epoch = text_engine.atlas_epoch();
                    node.scale_factor = scale_factor;
                    node.drawable_size = drawable_size;
                    node.effect_quality = effect_quality;
                    changed = true;
                    if node.atlas_epoch != current_epoch {
                        recycled = true;
                        break;
                    }
                }
            }
            if !recycled {
                break;
            }
        }
        if changed {
            self.generation = self.generation.wrapping_add(1);
        }
    }

    /// Iterates all retained batches across every cached node in deterministic `node_id` order
    /// without cloning vertex vectors.
    pub(crate) fn iter_batches(&self) -> impl Iterator<Item = &OrderedDrawBatch> {
        self.nodes.values().flat_map(|n| n.plan.batches.iter())
    }
}
