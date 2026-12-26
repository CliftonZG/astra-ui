//! Scroll geometry collection and variable-extent measurement logic for `AstraApp`.

use crate::lazy::LazyMeta;
use crate::runtime::rect_map::RectMap;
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
    out: &mut RectMap,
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

    if node.typed_kind() == astra_widgets::WidgetKind::SplitPane {
        collect_split_rects(node, layout, states, offset, out, extents.as_deref_mut());
        return;
    }

    if node.typed_kind() == astra_widgets::WidgetKind::Dock {
        crate::dock_geometry::collect_dock_rects(
            node,
            layout,
            states,
            offset,
            out,
            extents.as_deref_mut(),
        );
        return;
    }

    if matches!(
        node.typed_kind(),
        astra_widgets::WidgetKind::LazyColumn | astra_widgets::WidgetKind::LazyRow
    ) {
        let state = states.get(&node.id.0).copied().unwrap_or_default();
        let (vis_x, vis_y) = state.visual_offset();
        let spec = node.label.as_deref().and_then(ScrollSpec::decode);
        let meta = node
            .label
            .as_deref()
            .map(LazyMeta::decode)
            .unwrap_or_default();
        let is_row = node.typed_kind() == astra_widgets::WidgetKind::LazyRow;
        let fallback_extent = spec.map_or(1.0, |s| s.item_extent.max(1.0));
        let stride = fallback_extent + node.spacing.max(0.0);
        let is_rtl = layout.effective_rtl(node.id.0);
        let cache_snapshot = extents
            .as_deref()
            .and_then(|map| map.get(&node.id.0).cloned());
        for (pos, child) in node.children.iter().enumerate() {
            let idx = meta.indices.get(pos).copied().unwrap_or(pos);
            let slot_offset = cache_snapshot
                .as_ref()
                .map(|c| c.start_offset(idx))
                .unwrap_or(idx as f32 * stride);
            let child_offset = if is_row {
                if is_rtl {
                    (offset.0 + vis_x + slot_offset, offset.1)
                } else {
                    (offset.0 + vis_x - slot_offset, offset.1)
                }
            } else {
                (offset.0, offset.1 + vis_y - slot_offset)
            };
            collect_rects(child, layout, states, child_offset, out, None);
            if let (Some(map), Some(key)) = (extents.as_deref_mut(), child.modifiers.key.as_deref())
            {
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
    let child_offset = scroll.map_or(offset, |s| {
        let (vx, vy) = s.visual_offset();
        (offset.0 + vx, offset.1 + vy)
    });
    for child in &node.children {
        collect_rects(
            child,
            layout,
            states,
            child_offset,
            out,
            extents.as_deref_mut(),
        );
    }
}

/// Overrides the three `SplitPane` children (leading pane, trailing pane, divider) with rects
/// derived from the decoded [`SplitSpec`] instead of the default stack placement.
///
/// The divider child receives the oversized **handle** rect so hit-testing targets the handle,
/// while paint still draws the thin divider centered on the same boundary. Panes sum to the full
/// split extent; the overlay consumes no layout space.
fn collect_split_rects(
    node: &ViewNode,
    layout: &LayoutTree,
    states: &BTreeMap<u64, ScrollState2D>,
    offset: (f32, f32),
    out: &mut RectMap,
    mut extents: Option<&mut BTreeMap<u64, astra_widgets::ExtentCache>>,
) {
    let spec = node
        .label
        .as_deref()
        .and_then(astra_widgets::SplitSpec::decode);
    let parent = layout
        .rect(node.id.0)
        .map(|r| Rect::new(r.x - offset.0, r.y - offset.1, r.width, r.height));
    if let (Some(spec), Some(parent)) = (spec, parent) {
        let is_rtl = layout.effective_rtl(node.id.0);
        let rects = crate::split::split_rects(parent, &spec, is_rtl);
        let assigned = [rects.leading, rects.trailing, rects.handle];
        for (child, rect) in node.children.iter().zip(assigned) {
            // Shift the whole child subtree so the child's own rect lands on the computed split
            // geometry. The layout tree places every stack child at the parent origin, so the
            // delta between the assigned position and that origin offsets all descendants.
            let placed = layout.rect(child.id.0);
            let (dx, dy) = placed.map_or((0.0, 0.0), |p| {
                ((p.x - offset.0) - rect.x, (p.y - offset.1) - rect.y)
            });
            collect_rects(
                child,
                layout,
                states,
                (offset.0 + dx, offset.1 + dy),
                out,
                extents.as_deref_mut(),
            );
            out.insert(child.id.0, rect);
        }
        return;
    }
    // Missing spec/geometry: fall back to default placement.
    for child in &node.children {
        collect_rects(child, layout, states, offset, out, extents.as_deref_mut());
    }
}
