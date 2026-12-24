//! Scroll geometry collection and variable-extent measurement logic for `AstraApp`.

use crate::lazy::LazyMeta;
use crate::scroll::{is_scroll_kind, ScrollSpec};
use astra_render::Rect;
use astra_style_layout::LayoutTree;
use astra_widgets::{ScrollState2D, ViewNode};
use std::collections::BTreeMap;

pub(crate) fn collect_rects(
    node: &ViewNode,
    layout: &LayoutTree,
    states: &BTreeMap<u64, ScrollState2D>,
    offset: (f32, f32),
    out: &mut BTreeMap<u64, Rect>,
    mut extents: Option<&mut BTreeMap<u64, astra_widgets::ExtentCache>>,
) {
    if let Some(rect) = layout.rect(node.id.0) {
        out.insert(
            node.id.0,
            Rect::new(
                rect.x - offset.0,
                rect.y - offset.1,
                rect.width,
                rect.height,
            ),
        );
    }

    if matches!(node.kind.as_str(), "LazyColumn" | "LazyRow") {
        let state = states.get(&node.id.0).copied().unwrap_or_default();
        let spec = node.label.as_deref().and_then(ScrollSpec::decode);
        let meta = node
            .label
            .as_deref()
            .map(LazyMeta::decode)
            .unwrap_or_default();
        let is_row = node.kind == "LazyRow";
        let fallback_extent = spec.map_or(1.0, |s| s.item_extent.max(1.0));
        let stride = fallback_extent + node.spacing.max(0.0);
        let is_rtl = layout.effective_rtl(node.id.0);
        let cache_snapshot = extents.as_deref().and_then(|map| map.get(&node.id.0).cloned());
        for (pos, child) in node.children.iter().enumerate() {
            let idx = meta.indices.get(pos).copied().unwrap_or(pos);
            let slot_offset = cache_snapshot
                .as_ref()
                .map(|c| c.start_offset(idx))
                .unwrap_or(idx as f32 * stride);
            let child_offset = if is_row {
                if is_rtl {
                    (offset.0 + state.offset_x + slot_offset, offset.1)
                } else {
                    (offset.0 + state.offset_x - slot_offset, offset.1)
                }
            } else {
                (offset.0, offset.1 + state.offset_y - slot_offset)
            };
            collect_rects(child, layout, states, child_offset, out, None);
            if let (Some(map), Some(key)) = (extents.as_deref_mut(), child.modifiers.key.as_deref()) {
                if let Some(child_rect) = layout.rect(child.id.0) {
                    let measured = if is_row {
                        child_rect.width
                    } else {
                        child_rect.height
                    };
                    let cache = map.entry(node.id.0).or_insert_with(|| {
                        astra_widgets::ExtentCache::new(fallback_extent, node.spacing.max(0.0))
                    });
                    cache.update_defaults(fallback_extent, node.spacing.max(0.0));
                    cache.record_measured(key, child.modifiers.content_type.as_deref(), measured);
                }
            }
        }
        return;
    }

    let scroll = states
        .get(&node.id.0)
        .filter(|_| is_scroll_kind(&node.kind));
    let child_offset = scroll.map_or(offset, |s| (offset.0 + s.offset_x, offset.1 + s.offset_y));
    for child in &node.children {
        collect_rects(child, layout, states, child_offset, out, extents.as_deref_mut());
    }
}
