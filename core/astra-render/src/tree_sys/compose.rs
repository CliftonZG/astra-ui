//! Display-list composition for [`RenderTree`], including the allocation-minimal CSR path
//! for dense `u64` node IDs.

use super::tree::RenderTree;
use crate::damage::LayerId;
use crate::display_list::{DisplayList, DrawCommand, PaintNode, Rect};
use std::collections::{HashMap, HashSet};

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

pub(super) fn compute_visible_bounds(
    bounds: Rect,
    clip_rect: Option<Rect>,
    viewport: Rect,
) -> Option<Rect> {
    if bounds.is_empty() {
        return None;
    }
    let clipped = match clip_rect {
        Some(clip) => bounds.intersect(clip)?,
        None => bounds,
    };
    clipped.intersect(viewport)
}

impl RenderTree {
    pub(super) fn compose_filtered(
        &self,
        layer_filter: Option<LayerId>,
        viewport: Rect,
    ) -> DisplayList {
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
