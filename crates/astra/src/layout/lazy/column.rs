//! Vertical virtualized list container (`LazyColumn`) with bounded materialization,
//! pinned rows, and top-key scroll anchoring.

use super::{build_keyed_nodes_typed, collect_indices, renumber_view_node, LazyMeta};
use crate::scroll::ScrollSpec;
use astra_widgets::ScrollAxis;
use astra_widgets::{
    ExtentCache, LazyListController, LazyMetrics, View, ViewId, ViewModifier, ViewNode,
};

/// O(1) virtualized vertical list container with keyed row materialization and scroll anchoring.
pub struct LazyColumn {
    pub viewport: (f32, f32),
    pub total_items: usize,
    pub item_height: f32,
    pub overscan: usize,
    spacing: f32,
    scroll_offset: f32,
    pending_offset: Option<f32>,
    stick_to_bottom: Option<bool>,
    extent_cache: Option<ExtentCache>,
    content_extent_override: Option<f32>,
    modifiers: ViewModifier,
    items: Vec<(usize, ViewNode)>,
}

impl LazyColumn {
    #[must_use]
    pub fn new(viewport_w: f32, viewport_h: f32, total_items: usize, item_height: f32) -> Self {
        Self {
            viewport: (viewport_w, viewport_h),
            total_items,
            item_height: item_height.max(1.0),
            overscan: 2,
            spacing: 0.0,
            scroll_offset: 0.0,
            pending_offset: None,
            stick_to_bottom: None,
            extent_cache: None,
            content_extent_override: None,
            modifiers: ViewModifier::default(),
            items: Vec::new(),
        }
    }

    #[must_use]
    pub fn extent_cache(mut self, cache: ExtentCache) -> Self {
        self.extent_cache = Some(cache);
        self
    }

    #[must_use]
    pub fn overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
        self
    }

    #[must_use]
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing.max(0.0);
        self
    }

    #[must_use]
    pub fn scroll_id(mut self, id: impl Into<String>) -> Self {
        self.modifiers.scroll_id = Some(id.into());
        self
    }

    #[must_use]
    pub fn scroll_offset(mut self, offset_y: f32) -> Self {
        self.scroll_offset = offset_y.max(0.0);
        self
    }

    /// Enables tail-anchored auto-follow mode (ideal for streaming chat, build logs, and terminals).
    ///
    /// When paired with [`Self::items_keyed`] or [`Self::items_keyed_typed`], the controller stays
    /// pinned to the bottom as items append or grow, automatically disengages when the user scrolls
    /// upward, and re-engages once scrolled back to the bottom or via
    /// [`LazyListController::jump_to_bottom`].
    #[must_use]
    pub fn stick_to_bottom(mut self, enabled: bool) -> Self {
        self.stick_to_bottom = Some(enabled);
        self
    }

    #[must_use]
    fn metrics(&self) -> LazyMetrics {
        LazyMetrics::new(
            self.total_items,
            self.item_height,
            self.spacing,
            self.viewport.1,
        )
    }

    #[must_use]
    pub fn items_typed<V: View>(
        mut self,
        key_at: impl Fn(usize) -> String,
        content_type_at: impl Fn(usize) -> Option<String>,
        build_row: impl FnMut(usize, Option<&str>) -> V,
    ) -> Self {
        if let Some(mut cache) = self.extent_cache.take() {
            cache.update_defaults(self.item_height, self.spacing);
            cache.ensure_prefix_offsets_typed(self.total_items, &key_at, &content_type_at);
            let total_extent = cache.content_extent(self.total_items);
            self.content_extent_override = Some(total_extent);
            let viewport_extent = self.viewport.1.max(0.0);
            let max_scroll = (total_extent - viewport_extent).max(0.0);
            if self.stick_to_bottom == Some(true) && self.scroll_offset <= f32::EPSILON {
                self.scroll_offset = max_scroll;
                self.pending_offset = Some(max_scroll);
            }
            let clamped = self.scroll_offset.clamp(0.0, max_scroll);
            let first = cache.index_at_offset(clamped, self.total_items);
            let visible = ((viewport_extent / self.item_height.max(1.0)).ceil() as usize) + 1;
            let indices = collect_indices(first, visible, self.overscan, self.total_items);
            self.items = build_keyed_nodes_typed(&indices, key_at, content_type_at, build_row);
            return self;
        }
        let metrics = self.metrics();
        if self.stick_to_bottom == Some(true) && self.scroll_offset <= f32::EPSILON {
            let max_scroll = metrics.max_scroll();
            self.scroll_offset = max_scroll;
            self.pending_offset = Some(max_scroll);
        }
        let indices = collect_indices(
            (self.scroll_offset.clamp(0.0, metrics.max_scroll()) / metrics.stride()).floor()
                as usize,
            (self.viewport.1.max(0.0) / self.item_height.max(1.0)).ceil() as usize + 1,
            self.overscan,
            self.total_items,
        );
        self.items = build_keyed_nodes_typed(&indices, key_at, content_type_at, build_row);
        self
    }

    #[must_use]
    pub fn items<V: View>(
        self,
        key_at: impl Fn(usize) -> String,
        mut build_row: impl FnMut(usize) -> V,
    ) -> Self {
        self.items_typed(key_at, |_| None, move |idx, _| build_row(idx))
    }

    #[must_use]
    pub fn items_keyed_typed<V: View>(
        mut self,
        controller: &mut LazyListController,
        key_at: impl Fn(usize) -> String,
        find_key: impl Fn(&str) -> Option<usize>,
        content_type_at: impl Fn(usize) -> Option<String>,
        build_row: impl FnMut(usize, Option<&str>) -> V,
    ) -> Self {
        if let Some(stick) = self.stick_to_bottom {
            controller.set_stick_to_bottom(stick);
        }
        if let Some(mut cache) = self.extent_cache.take() {
            cache.update_defaults(self.item_height, self.spacing);
            cache.ensure_prefix_offsets_typed(self.total_items, &key_at, &content_type_at);
            let total_extent = cache.content_extent(self.total_items);
            self.content_extent_override = Some(total_extent);
            let max_scroll = (total_extent - self.viewport.1.max(0.0)).max(0.0);
            if self.modifiers.scroll_id.is_none() && !controller.scroll_id.is_empty() {
                self.modifiers.scroll_id = Some(controller.scroll_id.clone());
            }
            let cache_ref = &cache;
            controller.reconcile_anchor_with_max_scroll(
                self.total_items,
                max_scroll,
                &key_at,
                &find_key,
                |idx| cache_ref.start_offset(idx),
                |offset| cache_ref.index_at_offset(offset, self.total_items),
            );
            let prev_offset = controller.offset().clamp(0.0, max_scroll);
            let first = cache.index_at_offset(prev_offset, self.total_items);
            let visible =
                ((self.viewport.1.max(0.0) / self.item_height.max(1.0)).ceil() as usize) + 1;
            let mut indices = collect_indices(first, visible, self.overscan, self.total_items);
            for pinned in &controller.pinned_keys {
                if let Some(idx) = find_key(pinned) {
                    if !indices.contains(&idx) {
                        indices.push(idx);
                    }
                }
            }
            if let Some(focused_idx) = controller.focused_index {
                if focused_idx < self.total_items && !indices.contains(&focused_idx) {
                    indices.push(focused_idx);
                }
            }
            indices.sort_unstable();
            indices.dedup();
            self.scroll_offset = prev_offset;
            self.pending_offset = controller.take_pending_offset();
            self.items = build_keyed_nodes_typed(&indices, key_at, content_type_at, build_row);
            return self;
        }
        if self.modifiers.scroll_id.is_none() && !controller.scroll_id.is_empty() {
            self.modifiers.scroll_id = Some(controller.scroll_id.clone());
        }
        let metrics = self.metrics();
        controller.reconcile_anchor(metrics, &key_at, &find_key);
        let plan = controller.plan(metrics, self.overscan, &find_key);
        self.scroll_offset = controller.offset();
        self.pending_offset = controller.take_pending_offset();
        self.items = build_keyed_nodes_typed(
            &plan.materialized_indices,
            key_at,
            content_type_at,
            build_row,
        );
        self
    }

    #[must_use]
    pub fn items_keyed<V: View>(
        self,
        controller: &mut LazyListController,
        key_at: impl Fn(usize) -> String,
        find_key: impl Fn(&str) -> Option<usize>,
        mut build_row: impl FnMut(usize) -> V,
    ) -> Self {
        self.items_keyed_typed(
            controller,
            key_at,
            find_key,
            |_| None,
            move |idx, _| build_row(idx),
        )
    }
}

impl View for LazyColumn {
    fn into_node(mut self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let metrics = self.metrics();
        let content_extent = self
            .content_extent_override
            .unwrap_or_else(|| metrics.content_extent());
        let spec = ScrollSpec {
            axis: ScrollAxis::Vertical,
            viewport_w: self.viewport.0,
            viewport_h: self.viewport.1,
            content_extent,
            item_extent: self.item_height,
            total_items: self.total_items,
            overscan: self.overscan,
        };
        let mut indices = Vec::with_capacity(self.items.len());
        let mut children = Vec::with_capacity(self.items.len());
        for (idx, mut node) in self.items {
            renumber_view_node(&mut node, next_id);
            indices.push(idx);
            children.push(node);
        }
        self.modifiers.width = Some(self.viewport.0);
        self.modifiers.height = Some(self.viewport.1);
        self.modifiers.clip = true;
        self.modifiers.extent_cache = self.extent_cache.clone();
        ViewNode {
            id,
            kind: "LazyColumn".into(),
            label: Some(LazyMeta::encode(&spec, &indices, self.pending_offset).into()),
            spacing: self.spacing,
            modifiers: self.modifiers,
            children,
        }
    }
}

/// Creates a virtualized [`LazyColumn`].
#[must_use]
pub fn lazy_column(
    viewport_w: f32,
    viewport_h: f32,
    total_items: usize,
    item_height: f32,
) -> LazyColumn {
    LazyColumn::new(viewport_w, viewport_h, total_items, item_height)
}
