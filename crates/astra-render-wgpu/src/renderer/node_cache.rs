//! Retained per-node backdrop vertex cache aware of `astra-text` glyph-atlas recycling.
//!
//! When continuous zoom fills the 1024×1024 atlas, `TextEngine` clears the atlas and increments
//! `atlas_epoch`. Cached vertex UVs from earlier epochs become invalid immediately, so this cache
//! retains each node's last [`DisplayList`] and transparently re-tessellates any stale nodes.

use astra_render::{DisplayList, EffectQuality};
use astra_text::{FontStyle, TextEngine};
use std::collections::BTreeMap;

use crate::tessellator::{tessellate_display_list_with_effects, DrawBatch};

struct CachedNode {
    list: DisplayList,
    logical_w: f32,
    logical_h: f32,
    style: FontStyle,
    batches: Vec<DrawBatch>,
    atlas_epoch: u64,
    scale_factor: f32,
}

#[derive(Default)]
pub(crate) struct BackdropNodeCache {
    nodes: BTreeMap<u64, CachedNode>,
}

/// Surface and styling context for updating a cached backdrop node.
#[derive(Clone, Copy)]
pub(crate) struct NodeUpdateCtx {
    pub logical_w: f32,
    pub logical_h: f32,
    pub scale_factor: f32,
    pub style: FontStyle,
    pub effect_quality: EffectQuality,
}

impl BackdropNodeCache {
    pub(crate) fn new() -> Self {
        Self {
            nodes: BTreeMap::new(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub(crate) fn update_node(
        &mut self,
        node_id: u64,
        list: &DisplayList,
        ctx: NodeUpdateCtx,
        text_engine: &mut TextEngine,
    ) {
        let (batches, atlas_epoch) = tessellate_epoch_safe(
            list,
            ctx.logical_w,
            ctx.logical_h,
            ctx.scale_factor,
            text_engine,
            ctx.style,
            ctx.effect_quality,
        );
        self.nodes.insert(
            node_id,
            CachedNode {
                list: list.clone(),
                logical_w: ctx.logical_w,
                logical_h: ctx.logical_h,
                style: ctx.style,
                batches,
                atlas_epoch,
                scale_factor: ctx.scale_factor,
            },
        );
    }

    /// Removes a cached backdrop node so culled panes stop contributing stale batches.
    pub(crate) fn remove_node(&mut self, node_id: u64) -> bool {
        self.nodes.remove(&node_id).is_some()
    }

    pub(crate) fn collect_fresh_batches(
        &mut self,
        scale_factor: f32,
        text_engine: &mut TextEngine,
        effect_quality: EffectQuality,
    ) -> Vec<DrawBatch> {
        for _ in 0..3 {
            let current_epoch = text_engine.atlas_epoch();
            let mut recycled = false;
            for node in self.nodes.values_mut() {
                if node.atlas_epoch != current_epoch || node.scale_factor != scale_factor {
                    let (batches, epoch) = tessellate_epoch_safe(
                        &node.list,
                        node.logical_w,
                        node.logical_h,
                        scale_factor,
                        text_engine,
                        node.style,
                        effect_quality,
                    );
                    node.batches = batches;
                    node.atlas_epoch = epoch;
                    node.scale_factor = scale_factor;
                    if epoch != current_epoch {
                        recycled = true;
                        break;
                    }
                }
            }
            if !recycled {
                break;
            }
        }
        let mut out = Vec::new();
        for node in self.nodes.values() {
            out.extend(node.batches.iter().cloned());
        }
        out
    }
}

/// Tessellates a display list, retrying once if the glyph atlas recycled mid-list so earlier
/// glyphs never keep stale UVs from the previous atlas epoch.
pub(crate) fn tessellate_epoch_safe(
    list: &DisplayList,
    logical_w: f32,
    logical_h: f32,
    scale_factor: f32,
    text_engine: &mut TextEngine,
    style: FontStyle,
    effect_quality: EffectQuality,
) -> (Vec<DrawBatch>, u64) {
    let before = text_engine.atlas_epoch();
    let mut layer = tessellate_display_list_with_effects(
        list,
        logical_w,
        logical_h,
        scale_factor,
        text_engine,
        style,
        effect_quality,
    );
    let after = text_engine.atlas_epoch();
    if after != before {
        layer = tessellate_display_list_with_effects(
            list,
            logical_w,
            logical_h,
            scale_factor,
            text_engine,
            style,
            effect_quality,
        );
    }
    let mut combined = layer.pre_glass;
    combined.extend(layer.post_glass);
    (combined, text_engine.atlas_epoch())
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{ColorRgba, DrawCommand};

    fn test_engine() -> TextEngine {
        let mut engine = TextEngine::empty();
        assert!(engine.register_font_bytes(FontStyle::Sans, astra_text::FALLBACK_SANS.to_vec()));
        engine
    }

    fn text_list(s: &str) -> DisplayList {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::TextRun {
            origin: (10.0, 20.0),
            text: s.to_string(),
            font_size: 13.0,
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        });
        dl
    }

    #[test]
    fn changing_density_refreshes_clean_backdrop_nodes() {
        let mut engine = test_engine();
        let mut cache = BackdropNodeCache::new();
        let ctx = NodeUpdateCtx {
            logical_w: 800.,
            logical_h: 600.,
            scale_factor: 1.,
            style: FontStyle::Sans,
            effect_quality: EffectQuality::Balanced,
        };
        cache.update_node(1, &text_list("Zoom"), ctx, &mut engine);
        let batches = cache.collect_fresh_batches(0.85, &mut engine, ctx.effect_quality);
        assert!(!batches.is_empty());
        assert_eq!(cache.nodes[&1].scale_factor, 0.85);
    }

    #[test]
    fn atlas_recycle_invalidates_and_retessellates_all_cached_nodes() {
        let mut engine = test_engine();
        let mut cache = BackdropNodeCache::new();
        let initial_epoch = engine.atlas_epoch();

        let ctx = NodeUpdateCtx {
            logical_w: 800.0,
            logical_h: 600.0,
            scale_factor: 2.0,
            style: FontStyle::Sans,
            effect_quality: EffectQuality::Balanced,
        };
        cache.update_node(1, &text_list("Toolbar"), ctx, &mut engine);
        cache.update_node(2, &text_list("Sidebar"), ctx, &mut engine);
        assert_eq!(cache.nodes[&1].atlas_epoch, initial_epoch);
        assert_eq!(cache.nodes[&2].atlas_epoch, initial_epoch);

        // Force continuous zoom steps until the atlas recycles at least once.
        let sample = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        for step in 0..160 {
            let size = 10.0 + (step % 45) as f32 * 1.5;
            let _ = engine.shape_line(sample, FontStyle::Sans, size, 2.0);
            if engine.atlas_epoch() > initial_epoch {
                break;
            }
        }
        let recycled_epoch = engine.atlas_epoch();
        assert!(recycled_epoch > initial_epoch, "expected atlas recycle");

        let batches = cache.collect_fresh_batches(2.0, &mut engine, EffectQuality::Balanced);
        assert!(!batches.is_empty());
        assert_eq!(cache.nodes[&1].atlas_epoch, engine.atlas_epoch());
        assert_eq!(cache.nodes[&2].atlas_epoch, engine.atlas_epoch());
        assert!(cache.nodes[&1].atlas_epoch >= recycled_epoch);
    }

    #[test]
    fn remove_node_evicts_cached_backdrop_batches() {
        let mut engine = test_engine();
        let mut cache = BackdropNodeCache::new();
        let ctx = NodeUpdateCtx {
            logical_w: 800.0,
            logical_h: 600.0,
            scale_factor: 2.0,
            style: FontStyle::Sans,
            effect_quality: EffectQuality::Balanced,
        };
        cache.update_node(1, &text_list("Editor"), ctx, &mut engine);
        cache.update_node(2, &text_list("RightPane"), ctx, &mut engine);

        let before = cache.collect_fresh_batches(2.0, &mut engine, EffectQuality::Balanced);
        let before_verts: usize = before.iter().map(|b| b.vertices.len()).sum();

        assert!(cache.remove_node(2));
        assert!(!cache.remove_node(2));

        let after = cache.collect_fresh_batches(2.0, &mut engine, EffectQuality::Balanced);
        let after_verts: usize = after.iter().map(|b| b.vertices.len()).sum();
        assert!(after_verts < before_verts);
        assert_eq!(cache.nodes.len(), 1);
        assert!(cache.nodes.contains_key(&1));
    }
}
