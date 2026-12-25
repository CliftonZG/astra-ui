//! Retained render tree with multi-layer incremental paint invalidation and damage planning.

use super::dense_map::DenseIdMap;
use crate::damage::{DamageRegion, FramePlan, LayerId};
use crate::display_list::{DisplayList, DrawCommand, PaintNode, Rect};
use crate::transform::Transform2D;
use std::collections::{HashMap, HashSet};

/// Statistics emitted by [`RenderTree::rebuild_dirty_only`] and [`RenderTree::plan_and_rebuild`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PaintStats {
    pub repainted: usize,
    pub reused: usize,
    pub culled: usize,
    pub damage_rect: Option<Rect>,
}

/// Retained-mode render tree that repaints only invalidated nodes and plans partial GPU frames.
#[derive(Debug, Default)]
pub struct RenderTree {
    pub(super) nodes: DenseIdMap<PaintNode>,
    pub(super) order: Vec<u64>,
    culled_nodes: Vec<u64>,
    pub(super) removed: Vec<(u64, LayerId, Rect)>,
    pub(super) dirty_paint_ids: Vec<u64>,
}

impl RenderTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all render nodes while keeping backing allocations warm for full remounts.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.order.clear();
        self.culled_nodes.clear();
        self.removed.clear();
        self.dirty_paint_ids.clear();
    }

    /// Inserts or replaces a node on [`LayerId::BACKDROP`], marking it dirty for the next frame.
    pub fn insert(&mut self, id: u64, bounds: Rect, cached_layer_id: Option<u64>) {
        self.insert_on_layer(id, LayerId::BACKDROP, bounds, cached_layer_id);
    }

    /// Inserts or replaces a node on an explicit compositing [`LayerId`].
    pub fn insert_on_layer(
        &mut self,
        id: u64,
        layer: LayerId,
        bounds: Rect,
        cached_layer_id: Option<u64>,
    ) {
        if !self.nodes.contains_key(&id) {
            self.order.push(id);
        }
        let was_dirty = self.nodes.get(&id).is_some_and(|n| n.dirty_paint);
        let prev_bounds = self.nodes.get(&id).map_or(bounds, |n| n.bounds);
        self.nodes.insert(
            id,
            PaintNode {
                id,
                layer,
                bounds,
                prev_bounds,
                parent: None,
                clip_children: false,
                opacity: 1.0,
                transform: Transform2D::default(),
                clip_rect: None,
                prev_visible_bounds: None,
                backdrop_sample_radius: 0.0,
                dirty_paint: true,
                cached_layer_id,
                display_list: DisplayList::new(),
            },
        );
        if !was_dirty {
            self.dirty_paint_ids.push(id);
        }
    }

    /// Declares the backdrop sampling halo radius (blur + refraction) for an overlay node.
    pub fn set_backdrop_sample_radius(&mut self, id: u64, radius: f32) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.backdrop_sample_radius = radius.max(0.0);
        }
    }

    /// Sets or clears the parent node ID for hierarchical subtree composition.
    pub fn set_parent(&mut self, id: u64, parent: Option<u64>) {
        if parent == Some(id) {
            return;
        }
        if let Some(node) = self.nodes.get_mut(&id) {
            node.parent = parent;
        }
    }

    /// Controls whether descendant nodes are clipped to `id`'s bounds during composition.
    pub fn set_clip_children(&mut self, id: u64, clip_children: bool) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.clip_children = clip_children;
        }
    }

    /// Sets the local opacity (`0.0..=1.0`) for `id`, multiplied down its subtree during composition.
    pub fn set_opacity(&mut self, id: u64, opacity: f32) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.opacity = opacity.clamp(0.0, 1.0);
        }
    }

    /// Sets the local [`Transform2D`] for `id`, accumulated down its subtree during composition.
    pub fn set_transform(&mut self, id: u64, transform: Transform2D) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.transform = transform;
        }
    }

    /// Sets an optional clip boundary for `id` (enforced during culling, damage clamping, and composition).
    pub fn set_clip_rect(&mut self, id: u64, clip_rect: Option<Rect>) {
        if let Some(node) = self.nodes.get_mut(&id) {
            if node.clip_rect != clip_rect {
                node.clip_rect = clip_rect;
                let cur_in_clip = match clip_rect {
                    Some(c) => node.bounds.intersect(c).is_some(),
                    None => !node.bounds.is_empty(),
                };
                if (node.prev_visible_bounds.is_some() || cur_in_clip) && !node.dirty_paint {
                    node.dirty_paint = true;
                    self.dirty_paint_ids.push(id);
                }
            }
        }
    }

    /// Returns the clipped screen-space bounds of `id` within `viewport`, or `None` if culled.
    #[must_use]
    pub fn visible_bounds(&self, id: u64, viewport: Rect) -> Option<Rect> {
        let node = self.nodes.get(&id)?;
        compute_visible_bounds(node.bounds, node.clip_rect, viewport)
    }

    /// Returns `true` if `id` intersects both its optional clip rect and `viewport`.
    #[must_use]
    pub fn is_node_visible(&self, id: u64, viewport: Rect) -> bool {
        self.visible_bounds(id, viewport).is_some()
    }

    /// Updates a node's bounds while preserving `prev_bounds` so both old & new regions enter damage.
    /// Moving an already-invisible node completely outside its clip rect does not dirty it.
    pub fn update_bounds(&mut self, id: u64, new_bounds: Rect) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.prev_bounds = node.bounds;
            node.bounds = new_bounds;
            let cur_in_clip = match node.clip_rect {
                Some(c) => new_bounds.intersect(c).is_some(),
                None => !new_bounds.is_empty(),
            };
            if (node.prev_visible_bounds.is_some() || cur_in_clip) && !node.dirty_paint {
                node.dirty_paint = true;
                self.dirty_paint_ids.push(id);
            }
        }
    }

    /// Marks a single node's cached display list as dirty.
    pub fn mark_paint_dirty(&mut self, id: u64) {
        if let Some(node) = self.nodes.get_mut(&id) {
            if !node.dirty_paint {
                node.dirty_paint = true;
                self.dirty_paint_ids.push(id);
            }
        }
    }

    /// Rebuilds display lists only for dirty nodes in O(dirty) using `painter`.
    pub fn rebuild_dirty_only(
        &mut self,
        mut painter: impl FnMut(u64, Rect) -> DisplayList,
    ) -> PaintStats {
        let mut stats = PaintStats::default();
        for (_, _, bounds) in self.removed.drain(..) {
            stats.damage_rect = Some(stats.damage_rect.map_or(bounds, |old| old.union(bounds)));
        }
        if self.dirty_paint_ids.is_empty() {
            stats.reused = self.nodes.len();
            return stats;
        }
        let mut dirty = std::mem::take(&mut self.dirty_paint_ids);
        for &id in &dirty {
            let Some(node) = self.nodes.get_mut(&id) else {
                continue;
            };
            if node.dirty_paint {
                node.display_list = painter(id, node.bounds);
                node.prev_bounds = node.bounds;
                node.dirty_paint = false;
                stats.repainted += 1;
                stats.damage_rect = Some(match stats.damage_rect {
                    Some(prev) => prev.union(node.bounds),
                    None => node.bounds,
                });
            }
        }
        dirty.clear();
        self.dirty_paint_ids = dirty;
        stats.reused = self.nodes.len().saturating_sub(stats.repainted);
        stats
    }

    /// Node IDs that transitioned from visible to culled during the latest [`Self::plan_and_rebuild`].
    #[must_use]
    pub fn culled_nodes(&self) -> &[u64] {
        &self.culled_nodes
    }

    /// Rebuilds only dirty nodes and returns the minimal GPU [`FramePlan`] for this frame.
    pub fn plan_and_rebuild(
        &mut self,
        viewport: Rect,
        mut painter: impl FnMut(u64, Rect) -> DisplayList,
    ) -> (FramePlan, PaintStats) {
        let mut stats = PaintStats::default();
        let mut damage = DamageRegion::new();
        let mut backdrop_dirty = false;
        let mut overlay_dirty = false;
        self.culled_nodes.clear();
        for (id, layer, bounds) in self.removed.drain(..) {
            self.culled_nodes.push(id);
            if let Some(visible) = bounds.intersect(viewport) {
                damage.add(visible);
                if layer == LayerId::BACKDROP {
                    backdrop_dirty = true;
                } else {
                    overlay_dirty = true;
                }
            }
        }

        for &id in &self.order {
            let Some(node) = self.nodes.get_mut(&id) else {
                continue;
            };
            if node.dirty_paint {
                let cur_visible = compute_visible_bounds(node.bounds, node.clip_rect, viewport);
                match (node.prev_visible_bounds, cur_visible) {
                    (None, None) => {
                        // Already invisible and still invisible: zero painter call, zero damage.
                        node.display_list.clear();
                        node.prev_bounds = node.bounds;
                        node.dirty_paint = false;
                        stats.culled += 1;
                    }
                    (Some(old), None) => {
                        // Transitioned visible -> invisible: emit a single erase damage rect for old pixels
                        // and record the ID so retained GPU caches can drop stale batches.
                        damage.add(old);
                        node.display_list.clear();
                        node.prev_visible_bounds = None;
                        node.prev_bounds = node.bounds;
                        node.dirty_paint = false;
                        stats.culled += 1;
                        self.culled_nodes.push(id);
                        if node.layer == LayerId::BACKDROP {
                            backdrop_dirty = true;
                        } else {
                            overlay_dirty = true;
                        }
                    }
                    (prev, Some(cur)) => {
                        if let Some(old) = prev {
                            damage.add(old);
                        }
                        damage.add(cur);
                        node.display_list = painter(id, node.bounds);
                        node.prev_visible_bounds = Some(cur);
                        node.prev_bounds = node.bounds;
                        node.dirty_paint = false;
                        stats.repainted += 1;
                        if node.layer == LayerId::BACKDROP {
                            backdrop_dirty = true;
                        } else {
                            overlay_dirty = true;
                        }
                    }
                }
            } else {
                stats.reused += 1;
            }
        }

        // Expand damage to any visible glass overlay whose backdrop sampling halo overlaps backdrop edits.
        if backdrop_dirty {
            if let Some(bd_dmg) = damage.union_bounds() {
                for &id in &self.order {
                    let Some(node) = self.nodes.get(&id) else {
                        continue;
                    };
                    if node.layer == LayerId::OVERLAY && node.backdrop_sample_radius > 0.0 {
                        if let Some(vis) = node.prev_visible_bounds {
                            if vis.inflate(node.backdrop_sample_radius).intersects(bd_dmg) {
                                damage.add(vis);
                                overlay_dirty = true;
                            }
                        }
                    }
                }
            }
        }

        stats.damage_rect = damage.union_bounds();
        let viewport_area = (viewport.width * viewport.height).max(1.0);
        let damage_ratio = (damage.total_area() / viewport_area).clamp(0.0, 1.0);

        let plan = if !backdrop_dirty && !overlay_dirty {
            FramePlan::NoOp
        } else if !backdrop_dirty && damage_ratio <= 0.40 && !damage.is_empty() {
            FramePlan::OverlayPartial {
                damage_rects: damage.rects().to_vec(),
                damage_ratio,
            }
        } else {
            FramePlan::FullBackdrop {
                damage_rects: damage.rects().to_vec(),
            }
        };

        (plan, stats)
    }

    /// Composes all retained node display lists intersecting `viewport` into a single frame list.
    ///
    /// When parent links exist, traverses parent -> children in insertion order, emitting
    /// [`DrawCommand::PushClip`] / [`DrawCommand::PopClip`] around clipping parents' children,
    /// multiplying command alpha by inherited `opacity`, and offsetting by inherited
    /// `transform.translate`.
    #[must_use]
    pub fn compose(&self, viewport: Rect) -> DisplayList {
        self.compose_filtered(None, viewport)
    }

    /// Composes only nodes belonging to a specific compositing [`LayerId`].
    #[must_use]
    pub fn compose_layer(&self, layer: LayerId, viewport: Rect) -> DisplayList {
        self.compose_filtered(Some(layer), viewport)
    }

    fn compose_filtered(&self, layer_filter: Option<LayerId>, viewport: Rect) -> DisplayList {
        if self.nodes.overflow_is_empty() {
            return self.compose_filtered_dense(layer_filter, viewport);
        }
        let mut children_map: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut roots = Vec::new();
        for &id in &self.order {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            match node.parent {
                Some(parent_id) if parent_id != id && self.nodes.contains_key(&parent_id) => {
                    children_map.entry(parent_id).or_default().push(id);
                }
                _ => roots.push(id),
            }
        }

        let mut frame = DisplayList::new();
        let mut ctx = ComposeContext {
            viewport,
            layer_filter,
            children_map,
            visited: HashSet::with_capacity(self.order.len()),
            frame: &mut frame,
        };
        let initial = SubtreeState {
            opacity: 1.0,
            tx: 0.0,
            ty: 0.0,
        };
        for root_id in roots {
            self.compose_subtree(root_id, initial, &mut ctx);
        }
        frame
    }

    /// Allocation-minimal CSR (Compressed Sparse Row) composer for dense `u64` node IDs:
    /// builds all parent-to-child adjacency in a single flat `Vec<u64>` instead of thousands
    /// of per-parent `Vec` allocations and `HashMap`/`HashSet` probes.
    fn compose_filtered_dense(&self, layer_filter: Option<LayerId>, viewport: Rect) -> DisplayList {
        let cap = self.nodes.dense_len();
        if cap == 0 {
            return DisplayList::new();
        }
        let mut counts = vec![0u32; cap];
        let mut roots = Vec::new();
        for &id in &self.order {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            match node.parent {
                Some(pid) if pid != id && (pid as usize) < cap && self.nodes.contains_key(&pid) => {
                    counts[pid as usize] += 1;
                }
                _ => roots.push(id),
            }
        }

        let mut offsets = vec![0usize; cap + 1];
        for i in 0..cap {
            offsets[i + 1] = offsets[i] + counts[i] as usize;
        }
        let mut children = vec![0u64; offsets[cap]];
        let mut cursor = offsets[..cap].to_vec();
        for &id in &self.order {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            if let Some(pid) = node.parent {
                if pid != id && (pid as usize) < cap && self.nodes.contains_key(&pid) {
                    let pos = cursor[pid as usize];
                    children[pos] = id;
                    cursor[pid as usize] = pos + 1;
                }
            }
        }

        let mut frame = DisplayList::new();
        let mut visited = vec![false; cap];
        let initial = SubtreeState {
            opacity: 1.0,
            tx: 0.0,
            ty: 0.0,
        };
        let mut ctx = DenseComposeCtx {
            viewport,
            layer_filter,
            offsets: &offsets,
            children: &children,
            visited: &mut visited,
            frame: &mut frame,
        };
        for root_id in roots {
            self.compose_subtree_dense(root_id, initial, &mut ctx);
        }
        frame
    }

    fn compose_subtree_dense(
        &self,
        id: u64,
        inherited: SubtreeState,
        ctx: &mut DenseComposeCtx<'_>,
    ) {
        let idx = id as usize;
        if idx >= ctx.visited.len() || ctx.visited[idx] {
            return;
        }
        ctx.visited[idx] = true;
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        let state = SubtreeState {
            opacity: (inherited.opacity * node.opacity).clamp(0.0, 1.0),
            tx: inherited.tx + node.transform.translate.0,
            ty: inherited.ty + node.transform.translate.1,
        };
        let translated_bounds = node.bounds.translate(state.tx, state.ty);
        let translated_clip = node.clip_rect.map(|c| c.translate(state.tx, state.ty));
        let layer_matches = ctx.layer_filter.is_none_or(|layer| node.layer == layer);
        if layer_matches
            && compute_visible_bounds(translated_bounds, translated_clip, ctx.viewport).is_some()
        {
            append_node(ctx.frame, node, translated_clip, state);
        }
        let start = ctx.offsets[idx];
        let end = ctx.offsets[idx + 1];
        if start == end {
            return;
        }
        if node.clip_children {
            let clip_idx = ctx.frame.commands.len();
            ctx.frame.push(DrawCommand::PushClip {
                rect: translated_bounds,
            });
            for i in start..end {
                let child_id = ctx.children[i];
                self.compose_subtree_dense(child_id, state, ctx);
            }
            if ctx.frame.commands.len() > clip_idx + 1 {
                ctx.frame.push(DrawCommand::PopClip);
            } else {
                ctx.frame.commands.pop();
            }
        } else {
            for i in start..end {
                let child_id = ctx.children[i];
                self.compose_subtree_dense(child_id, state, ctx);
            }
        }
    }

    fn compose_subtree(&self, id: u64, inherited: SubtreeState, ctx: &mut ComposeContext<'_>) {
        if !ctx.visited.insert(id) {
            return;
        }
        let Some(node) = self.nodes.get(&id) else {
            return;
        };

        let state = SubtreeState {
            opacity: (inherited.opacity * node.opacity).clamp(0.0, 1.0),
            tx: inherited.tx + node.transform.translate.0,
            ty: inherited.ty + node.transform.translate.1,
        };
        let translated_bounds = node.bounds.translate(state.tx, state.ty);
        let translated_clip = node.clip_rect.map(|c| c.translate(state.tx, state.ty));

        let layer_matches = ctx.layer_filter.is_none_or(|layer| node.layer == layer);
        if layer_matches
            && compute_visible_bounds(translated_bounds, translated_clip, ctx.viewport).is_some()
        {
            append_node(ctx.frame, node, translated_clip, state);
        }

        let Some(children) = ctx.children_map.get(&id) else {
            return;
        };
        if children.is_empty() {
            return;
        }
        let child_len = children.len();

        if node.clip_children {
            let clip_idx = ctx.frame.commands.len();
            ctx.frame.push(DrawCommand::PushClip {
                rect: translated_bounds,
            });
            for i in 0..child_len {
                let child_id = ctx.children_map[&id][i];
                self.compose_subtree(child_id, state, ctx);
            }
            if ctx.frame.commands.len() > clip_idx + 1 {
                ctx.frame.push(DrawCommand::PopClip);
            } else {
                ctx.frame.commands.pop();
            }
        } else {
            for i in 0..child_len {
                let child_id = ctx.children_map[&id][i];
                self.compose_subtree(child_id, state, ctx);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct SubtreeState {
    opacity: f32,
    tx: f32,
    ty: f32,
}

struct DenseComposeCtx<'a> {
    viewport: Rect,
    layer_filter: Option<LayerId>,
    offsets: &'a [usize],
    children: &'a [u64],
    visited: &'a mut [bool],
    frame: &'a mut DisplayList,
}

struct ComposeContext<'a> {
    viewport: Rect,
    layer_filter: Option<LayerId>,
    children_map: HashMap<u64, Vec<u64>>,
    visited: HashSet<u64>,
    frame: &'a mut DisplayList,
}

fn compute_visible_bounds(bounds: Rect, clip_rect: Option<Rect>, viewport: Rect) -> Option<Rect> {
    if bounds.is_empty() {
        return None;
    }
    let clipped = match clip_rect {
        Some(clip) => bounds.intersect(clip)?,
        None => bounds,
    };
    clipped.intersect(viewport)
}

fn append_node(
    frame: &mut DisplayList,
    node: &PaintNode,
    translated_clip: Option<Rect>,
    state: SubtreeState,
) {
    if let Some(clip) = translated_clip {
        frame.push(DrawCommand::PushClip { rect: clip });
    }
    if let Some(layer_id) = node.cached_layer_id {
        frame.push(DrawCommand::PushLayer {
            layer_id,
            opacity: 1.0,
        });
    }
    for cmd in &node.display_list.commands {
        let transformed = cmd
            .translate(state.tx, state.ty)
            .scale_opacity(state.opacity);
        frame.push(transformed);
    }
    if node.cached_layer_id.is_some() {
        frame.push(DrawCommand::PopLayer);
    }
    if translated_clip.is_some() {
        frame.push(DrawCommand::PopClip);
    }
}
