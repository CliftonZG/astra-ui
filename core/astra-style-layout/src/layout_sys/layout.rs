//! Incremental Flexbox, Grid, and Constraint layout tree.

pub use crate::layout_node::{
    AlignItems, Constraints, DisplayMode, FlexDirection, FlexWrap, JustifyContent, LayoutNode,
    LayoutRect, LayoutStats,
};
use astra_collections::DenseIdMap;
use crate::tokens::{Edges, Length};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default)]
pub(crate) struct ChildFlexMeta {
    pub grow: f32,
    pub shrink: f32,
    pub basis: Option<f32>,
    pub margin: Edges,
    pub min_main: f32,
    pub max_main: Option<f32>,
}

/// Retained layout tree supporting subtree-only dirty invalidation and relayout boundaries.
#[derive(Debug, Clone, Default)]
pub struct LayoutTree {
    pub(super) nodes: DenseIdMap<LayoutNode>,
    pub(super) dirty_boundaries: BTreeSet<u64>,
    pub(super) is_rtl: bool,
}

impl LayoutTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all layout nodes while keeping backing allocations warm for full remounts.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.dirty_boundaries.clear();
    }

    pub fn insert(&mut self, node: LayoutNode) {
        self.nodes.insert(node.id, node);
    }

    pub fn attach_child(&mut self, parent_id: u64, child_id: u64) {
        if let Some(parent) = self.nodes.get_mut(&parent_id) {
            if !parent.children.contains(&child_id) {
                parent.children.push(child_id);
            }
            parent.dirty = true;
        }
        if let Some(child) = self.nodes.get_mut(&child_id) {
            child.parent = Some(parent_id);
            child.dirty = true;
        }
        self.bubble_dirty(parent_id);
    }

    /// O(1) child attachment for freshly lowered trees where `child_id` is guaranteed unique
    /// and not yet present in `parent_id`'s children list (avoids O(N²) `Vec::contains` scans).
    pub fn attach_child_unique(&mut self, parent_id: u64, child_id: u64) {
        let parent_already_dirty = if let Some(parent) = self.nodes.get_mut(&parent_id) {
            debug_assert!(!parent.children.contains(&child_id));
            let was_dirty = parent.dirty;
            parent.children.push(child_id);
            parent.dirty = true;
            was_dirty
        } else {
            false
        };
        if let Some(child) = self.nodes.get_mut(&child_id) {
            child.parent = Some(parent_id);
            child.dirty = true;
        }
        if !parent_already_dirty {
            self.bubble_dirty(parent_id);
        }
    }

    /// Marks `node_id` and its ancestors dirty without disturbing sibling subtrees.
    pub fn mark_dirty(&mut self, node_id: u64) {
        self.bubble_dirty(node_id);
    }

    /// Updates a leaf's intrinsic size and invalidates only its ancestor chain.
    pub fn set_intrinsic_size(&mut self, node_id: u64, width: f32, height: f32) {
        if let Some(node) = self.nodes.get_mut(&node_id) {
            node.intrinsic_size = (width, height);
        }
        self.bubble_dirty(node_id);
    }

    /// Computes geometry incrementally from `root_id`, reusing clean subtrees and
    /// isolating relayout boundaries when root constraints are unchanged.
    pub fn compute_layout(&mut self, root_id: u64, constraints: Constraints) -> LayoutStats {
        let constraints = Constraints {
            max_width: if constraints.max_width.is_finite() {
                constraints.max_width.max(0.0)
            } else {
                0.0
            },
            max_height: if constraints.max_height.is_finite() {
                constraints.max_height.max(0.0)
            } else {
                0.0
            },
        };
        let mut stats = LayoutStats::default();
        let can_use_boundaries = !self.dirty_boundaries.is_empty()
            && self
                .nodes
                .get(&root_id)
                .is_some_and(|root| !root.dirty && root.cached_constraints == Some(constraints));

        if can_use_boundaries {
            let pending = std::mem::take(&mut self.dirty_boundaries);
            let mut size_escaped = false;
            for bid in pending {
                if let Some((ox, oy, ow, oh, bc, brtl)) = self.nodes.get(&bid).and_then(|n| {
                    n.cached_constraints
                        .map(|c| (n.rect.x, n.rect.y, n.rect.width, n.rect.height, c, n.cached_rtl))
                }) {
                    let (nw, nh) = self.layout_node(bid, ox, oy, bc, brtl, &mut stats);
                    if (nw - ow).abs() > f32::EPSILON || (nh - oh).abs() > f32::EPSILON {
                        if let Some(parent) = self.nodes.get(&bid).and_then(|n| n.parent) {
                            // Boundary changed size: escalate once so parent & siblings match a fresh mount.
                            let mut cur = Some(parent);
                            while let Some(pid) = cur {
                                let Some(pn) = self.nodes.get_mut(&pid) else {
                                    break;
                                };
                                pn.dirty = true;
                                cur = pn.parent;
                            }
                            size_escaped = true;
                        }
                    }
                }
            }
            if !size_escaped {
                return stats;
            }
            self.dirty_boundaries.clear();
        }

        if !self.dirty_boundaries.is_empty() {
            // Resize/root-dirty bypassed the isolated boundary fast path; propagate every pending
            // dirty boundary up to root so fixed-size intermediate ancestors cannot skip it.
            let pending = std::mem::take(&mut self.dirty_boundaries);
            for bid in pending {
                let mut cur = self.nodes.get(&bid).and_then(|n| n.parent);
                while let Some(pid) = cur {
                    let Some(pn) = self.nodes.get_mut(&pid) else {
                        break;
                    };
                    pn.dirty = true;
                    cur = pn.parent;
                }
            }
        }
        self.layout_node(root_id, 0.0, 0.0, constraints, self.is_rtl, &mut stats);
        stats
    }

    #[must_use]
    pub fn rect(&self, node_id: u64) -> Option<LayoutRect> {
        self.nodes.get(&node_id).map(|n| n.rect)
    }

    pub(super) fn bubble_dirty(&mut self, start_id: u64) {
        let mut current = Some(start_id);
        while let Some(id) = current {
            let Some(node) = self.nodes.get_mut(&id) else {
                break;
            };
            node.dirty = true;
            if node.is_boundary() && node.cached_constraints.is_some() {
                self.dirty_boundaries.insert(id);
                break;
            }
            current = node.parent;
        }
    }

    fn layout_node(
        &mut self,
        id: u64,
        origin_x: f32,
        origin_y: f32,
        constraints: Constraints,
        parent_rtl: bool,
        stats: &mut LayoutStats,
    ) -> (f32, f32) {
        let Some(snapshot) = self.nodes.get(&id).cloned() else {
            return (0.0, 0.0);
        };
        let effective_rtl = snapshot.dir_override.unwrap_or(parent_rtl);
        let padding = snapshot.resolved_padding(effective_rtl);

        if !snapshot.dirty
            && snapshot.cached_constraints == Some(constraints)
            && snapshot.cached_rtl == parent_rtl
        {
            // Placement may change while sizing stays cached (e.g. a preceding
            // sibling grew). Move the branch without remeasuring its descendants.
            let dx = origin_x - snapshot.rect.x;
            let dy = origin_y - snapshot.rect.y;
            if dx != 0.0 || dy != 0.0 {
                self.translate_subtree(id, dx, dy);
            }
            stats.cached += 1;
            return (snapshot.rect.width, snapshot.rect.height);
        }

        stats.recomputed += 1;
        if snapshot.display == DisplayMode::None {
            if let Some(n) = self.nodes.get_mut(&id) {
                n.rect = LayoutRect::default();
                n.dirty = false;
                n.cached_constraints = Some(constraints);
                n.cached_rtl = parent_rtl;
            }
            return (0.0, 0.0);
        }

        let avail_w = bound_available(snapshot.width, constraints.max_width, snapshot.max_width);
        let avail_h = bound_available(snapshot.height, constraints.max_height, snapshot.max_height);
        let inner_max_w = (avail_w - padding.left - padding.right).max(0.0);
        let inner_max_h = (avail_h - padding.top - padding.bottom).max(0.0);

        let (content_w, content_h) = if snapshot.children.is_empty() {
            snapshot.intrinsic_size
        } else {
            let ctx = crate::flex_layout::FlexContext {
                origin_x,
                origin_y,
                inner_max_w,
                inner_max_h,
                is_rtl: effective_rtl,
            };
            match snapshot.display {
                DisplayMode::Flex | DisplayMode::Block | DisplayMode::None => {
                    crate::flex_layout::solve_flex(self, &snapshot, ctx, stats)
                }
                DisplayMode::Grid => self.layout_grid(&snapshot, ctx, padding, stats),
                DisplayMode::Stack => self.layout_stack(&snapshot, ctx, padding, stats),
            }
        };

        let resolved_w = clamp_opt(
            resolve_length(
                snapshot.width,
                constraints.max_width,
                content_w + padding.left + padding.right,
            ),
            snapshot.min_width,
            snapshot.max_width,
        );
        let resolved_h = clamp_opt(
            resolve_length(
                snapshot.height,
                constraints.max_height,
                content_h + padding.top + padding.bottom,
            ),
            snapshot.min_height,
            snapshot.max_height,
        );
        let (resolved_w, resolved_h) = apply_aspect_ratio(&snapshot, resolved_w, resolved_h);

        if let Some(node) = self.nodes.get_mut(&id) {
            node.rect = LayoutRect {
                x: origin_x,
                y: origin_y,
                width: resolved_w,
                height: resolved_h,
            };
            node.dirty = false;
            node.cached_constraints = Some(constraints);
            node.cached_rtl = parent_rtl;
        }
        (resolved_w, resolved_h)
    }

    pub(crate) fn layout_node_at(
        &mut self,
        id: u64,
        origin_x: f32,
        origin_y: f32,
        constraints: Constraints,
        parent_rtl: bool,
        stats: &mut LayoutStats,
    ) -> (f32, f32) {
        self.layout_node(id, origin_x, origin_y, constraints, parent_rtl, stats)
    }

    pub(crate) fn is_fill_width(&self, id: u64) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| matches!(n.width, Length::Fill))
    }

    pub(crate) fn child_flex_meta(&self, id: u64, is_row: bool) -> ChildFlexMeta {
        let Some(n) = self.nodes.get(&id) else {
            return ChildFlexMeta::default();
        };
        let (min_main, max_main) = if is_row {
            (n.min_width.unwrap_or(0.0).max(0.0), n.max_width)
        } else {
            (n.min_height.unwrap_or(0.0).max(0.0), n.max_height)
        };
        ChildFlexMeta {
            grow: n.flex_grow.max(0.0),
            shrink: n.flex_shrink.max(0.0),
            basis: n.flex_basis,
            margin: n.margin,
            min_main,
            max_main,
        }
    }

    pub(crate) fn force_child_main_extent(
        &mut self,
        id: u64,
        is_row: bool,
        extent: f32,
        constraints: Constraints,
        stats: &mut LayoutStats,
    ) {
        let clamped_extent = self.nodes.get(&id).map_or(extent, |n| {
            if is_row {
                clamp_opt(extent, n.min_width, n.max_width)
            } else {
                clamp_opt(extent, n.min_height, n.max_height)
            }
        });
        if let Some(n) = self.nodes.get_mut(&id) {
            if n.children.is_empty() {
                let prev = if is_row { n.rect.width } else { n.rect.height };
                if is_row {
                    n.rect.width = clamped_extent;
                } else {
                    n.rect.height = clamped_extent;
                }
                // A flex-grown/shrunk/basis extent no longer matches this leaf's intrinsic size;
                // clear its cache so future parent flex passes re-measure its true base size.
                if (clamped_extent - prev).abs() > f32::EPSILON {
                    n.dirty = true;
                }
                return;
            }
            n.dirty = true;
        }
        let (x, y, parent_rtl) = self.nodes.get(&id).map_or((0.0, 0.0, self.is_rtl), |n| {
            (n.rect.x, n.rect.y, n.cached_rtl)
        });
        let (measured_w, measured_h) =
            self.layout_node(id, x, y, constraints, parent_rtl, stats);
        if let Some(n) = self.nodes.get_mut(&id) {
            let measured = if is_row { measured_w } else { measured_h };
            if is_row {
                n.rect.width = clamped_extent;
            } else {
                n.rect.height = clamped_extent;
            }
            if (clamped_extent - measured).abs() > f32::EPSILON {
                n.dirty = true;
            }
        }
    }

    pub(crate) fn set_child_cross_extent(&mut self, id: u64, is_row: bool, extent: f32) {
        if let Some(n) = self.nodes.get_mut(&id) {
            let prev = if is_row { n.rect.height } else { n.rect.width };
            if is_row {
                n.rect.height = extent;
            } else {
                n.rect.width = extent;
            }
            if (extent - prev).abs() > f32::EPSILON {
                n.dirty = true;
            }
        }
    }

    pub(crate) fn position_subtree(&mut self, id: u64, target_x: f32, target_y: f32) {
        let Some((cur_x, cur_y)) = self.nodes.get(&id).map(|n| (n.rect.x, n.rect.y)) else {
            return;
        };
        let dx = target_x - cur_x;
        let dy = target_y - cur_y;
        if dx.abs() <= f32::EPSILON && dy.abs() <= f32::EPSILON {
            return;
        }
        self.shift_subtree(id, dx, dy);
    }

    fn shift_subtree(&mut self, id: u64, dx: f32, dy: f32) {
        let children = if let Some(n) = self.nodes.get_mut(&id) {
            n.rect.x += dx;
            n.rect.y += dy;
            n.children.clone()
        } else {
            return;
        };
        for child in children {
            self.shift_subtree(child, dx, dy);
        }
    }

    fn layout_stack(
        &mut self,
        node: &LayoutNode,
        ctx: crate::flex_layout::FlexContext,
        padding: Edges,
        stats: &mut LayoutStats,
    ) -> (f32, f32) {
        let child_constraints = Constraints {
            max_width: ctx.inner_max_w,
            max_height: ctx.inner_max_h,
        };
        let cx = ctx.origin_x + padding.left;
        let cy = ctx.origin_y + padding.top;
        let mut max_w = 0.0_f32;
        let mut max_h = 0.0_f32;
        let mut measured = Vec::with_capacity(node.children.len());
        let mut fill_children = Vec::new();
        let has_non_fill_child = node.children.iter().any(|&cid| {
            self.nodes.get(&cid).is_some_and(|c| {
                !(matches!(c.width, Length::Fill) && matches!(c.height, Length::Fill))
            })
        });
        for &child_id in &node.children {
            let is_full_fill = has_non_fill_child
                && self.nodes.get(&child_id).is_some_and(|c| {
                    matches!(c.width, Length::Fill) && matches!(c.height, Length::Fill)
                });
            if is_full_fill {
                fill_children.push(child_id);
                continue;
            }
            let (cw, ch) = self.layout_node(child_id, cx, cy, child_constraints, ctx.is_rtl, stats);
            max_w = max_w.max(cw);
            max_h = max_h.max(ch);
            measured.push((child_id, cw, ch));
        }
        if !fill_children.is_empty() {
            let fill_constraints = Constraints {
                max_width: if matches!(node.width, Length::Fill | Length::Px(_)) {
                    ctx.inner_max_w
                } else {
                    max_w
                },
                max_height: if matches!(node.height, Length::Fill | Length::Px(_)) {
                    ctx.inner_max_h
                } else {
                    max_h
                },
            };
            for child_id in fill_children {
                let (cw, ch) =
                    self.layout_node(child_id, cx, cy, fill_constraints, ctx.is_rtl, stats);
                measured.push((child_id, cw, ch));
            }
        }
        if node.justify_content != JustifyContent::Start
            || node.align_items != AlignItems::Start
            || ctx.is_rtl
        {
            let outer_w = clamp_opt(
                resolve_length(
                    node.width,
                    ctx.inner_max_w + padding.left + padding.right,
                    max_w + padding.left + padding.right,
                ),
                node.min_width,
                node.max_width,
            );
            let outer_h = clamp_opt(
                resolve_length(
                    node.height,
                    ctx.inner_max_h + padding.top + padding.bottom,
                    max_h + padding.top + padding.bottom,
                ),
                node.min_height,
                node.max_height,
            );
            let box_w = (outer_w - padding.left - padding.right).max(max_w);
            let box_h = (outer_h - padding.top - padding.bottom).max(max_h);
            for (child_id, cw, ch) in measured {
                let dx = match node.justify_content {
                    JustifyContent::Center => (box_w - cw) * 0.5,
                    JustifyContent::End => {
                        if ctx.is_rtl {
                            0.0
                        } else {
                            box_w - cw
                        }
                    }
                    _ if ctx.is_rtl => box_w - cw,
                    _ => 0.0,
                };
                let dy = match node.align_items {
                    AlignItems::Center => (box_h - ch) * 0.5,
                    AlignItems::End => box_h - ch,
                    _ => 0.0,
                };
                if dx.abs() > f32::EPSILON || dy.abs() > f32::EPSILON {
                    self.position_subtree(child_id, cx + dx, cy + dy);
                }
            }
        }
        (max_w, max_h)
    }

    fn layout_grid(
        &mut self,
        node: &LayoutNode,
        ctx: crate::flex_layout::FlexContext,
        padding: Edges,
        stats: &mut LayoutStats,
    ) -> (f32, f32) {
        let cols = node.grid_columns.max(1);
        let total_gap = node.gap * (cols.saturating_sub(1) as f32);
        let cell_w = ((ctx.inner_max_w - total_gap) / cols as f32).max(0.0);
        let child_constraints = Constraints {
            max_width: cell_w,
            max_height: ctx.inner_max_h,
        };
        let mut row_y = ctx.origin_y + padding.top;
        let mut row_h = 0.0_f32;

        for (i, &child_id) in node.children.iter().enumerate() {
            let col = i % cols;
            if col == 0 && i > 0 {
                row_y += row_h + node.gap;
                row_h = 0.0;
            }
            let visual_col = if ctx.is_rtl { cols - 1 - col } else { col };
            let cx = ctx.origin_x + padding.left + visual_col as f32 * (cell_w + node.gap);
            let (_, ch) =
                self.layout_node(child_id, cx, row_y, child_constraints, ctx.is_rtl, stats);
            row_h = row_h.max(ch);
        }
        (
            ctx.inner_max_w,
            (row_y + row_h) - (ctx.origin_y + padding.top),
        )
    }
}

fn bound_available(len: Length, parent_max: f32, max_opt: Option<f32>) -> f32 {
    let mut avail = match len {
        Length::Px(px) => px.max(0.0),
        Length::Percent(pct) => (parent_max * (pct / 100.0)).max(0.0),
        Length::Fill | Length::Auto => parent_max.max(0.0),
    };
    if let Some(max_v) = max_opt {
        avail = avail.min(max_v.max(0.0));
    }
    avail
}

fn resolve_length(len: Length, max_available: f32, natural: f32) -> f32 {
    match len {
        Length::Px(px) => px.max(0.0),
        Length::Percent(pct) => (max_available * (pct / 100.0)).max(0.0),
        Length::Fill => max_available.max(0.0),
        Length::Auto => natural.max(0.0),
    }
}

pub(crate) fn clamp_opt(value: f32, min_opt: Option<f32>, max_opt: Option<f32>) -> f32 {
    let mut out = value;
    if let Some(min_v) = min_opt {
        out = out.max(min_v);
    }
    if let Some(max_v) = max_opt {
        out = out.min(max_v);
    }
    out.max(0.0)
}

fn apply_aspect_ratio(node: &LayoutNode, mut width: f32, mut height: f32) -> (f32, f32) {
    let Some(ratio) = node.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0) else {
        return (width, height);
    };
    let w_auto = matches!(node.width, Length::Auto);
    let h_auto = matches!(node.height, Length::Auto);

    if (!w_auto && h_auto) || (width > 0.0 && height <= 0.0) {
        height = clamp_opt(width / ratio, node.min_height, node.max_height);
    } else if (!h_auto && w_auto) || (height > 0.0 && width <= 0.0) {
        width = clamp_opt(height * ratio, node.min_width, node.max_width);
    }
    (width, height)
}
