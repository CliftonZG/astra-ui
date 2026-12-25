//! Scene tree snapshot and hit-test inspection utilities.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Axis-aligned rectangle in logical viewport coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct InspectorRect {
    /// Left edge X coordinate.
    pub x: f32,
    /// Top edge Y coordinate.
    pub y: f32,
    /// Width in logical pixels.
    pub width: f32,
    /// Height in logical pixels.
    pub height: f32,
}

impl InspectorRect {
    /// Creates a new rectangle from origin and dimensions.
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Returns the right edge X coordinate.
    #[must_use]
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    /// Returns the bottom edge Y coordinate.
    #[must_use]
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// Returns `true` when the rectangle has zero or negative width or height.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// Returns `true` when the point `(px, py)` lies within this rectangle.
    ///
    /// Uses half-open bounds `[x, right)` and `[y, bottom)`.
    #[must_use]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        !self.is_empty() && px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// Returns the intersection of two rectangles, or `None` if they do not overlap.
    #[must_use]
    pub fn intersect(&self, other: &Self) -> Option<Self> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right > left && bottom > top {
            Some(Self::new(left, top, right - left, bottom - top))
        } else {
            None
        }
    }
}

/// Snapshot metadata for a single renderable node in the inspected tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InspectedNode {
    /// Stable identifier of the node.
    pub node_id: u64,
    /// Optional parent node identifier (`None` for root nodes).
    pub parent_id: Option<u64>,
    /// Human-readable widget or node label.
    pub label: String,
    /// Layout bounds in logical viewport coordinates.
    pub bounds: InspectorRect,
    /// Optional clip rectangle applied to this node and its descendants.
    pub clip: Option<InspectorRect>,
    /// Compositing/stacking layer index (higher layers render on top).
    pub layer: u32,
    /// Optional material descriptor (for example, `"glass"`, `"opaque"`).
    pub material_label: Option<String>,
    /// Whether this node was marked dirty for repaint or layout this frame.
    pub dirty: bool,
    /// Whether this node was culled out of the frame.
    pub culled: bool,
    /// Ordered child node identifiers (back-to-front paint order).
    pub children: Vec<u64>,
}

impl InspectedNode {
    /// Constructs a new non-dirty, non-culled node on layer `0`.
    #[must_use]
    pub fn new(node_id: u64, label: impl Into<String>, bounds: InspectorRect) -> Self {
        Self {
            node_id,
            parent_id: None,
            label: label.into(),
            bounds,
            clip: None,
            layer: 0,
            material_label: None,
            dirty: false,
            culled: false,
            children: Vec::new(),
        }
    }

    /// Sets the parent node identifier.
    #[must_use]
    pub fn with_parent(mut self, parent_id: u64) -> Self {
        self.parent_id = Some(parent_id);
        self
    }

    /// Sets an explicit clip rectangle.
    #[must_use]
    pub fn with_clip(mut self, clip: InspectorRect) -> Self {
        self.clip = Some(clip);
        self
    }

    /// Sets the stacking layer index.
    #[must_use]
    pub fn with_layer(mut self, layer: u32) -> Self {
        self.layer = layer;
        self
    }

    /// Sets the material label.
    #[must_use]
    pub fn with_material(mut self, material: impl Into<String>) -> Self {
        self.material_label = Some(material.into());
        self
    }

    /// Marks whether the node is dirty.
    #[must_use]
    pub fn with_dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    /// Marks whether the node is culled.
    #[must_use]
    pub fn with_culled(mut self, culled: bool) -> Self {
        self.culled = culled;
        self
    }

    /// Sets the ordered list of child node identifiers.
    #[must_use]
    pub fn with_children(mut self, children: Vec<u64>) -> Self {
        self.children = children;
        self
    }

    /// Returns the bounds intersected with `clip`, if a clip rect is present.
    #[must_use]
    pub fn effective_bounds(&self) -> Option<InspectorRect> {
        match self.clip {
            Some(clip) => self.bounds.intersect(&clip),
            None if !self.bounds.is_empty() => Some(self.bounds),
            None => None,
        }
    }

    /// Returns `true` if the node is not culled and `(px, py)` falls inside its bounds and clip.
    #[must_use]
    pub fn hit_test(&self, px: f32, py: f32) -> bool {
        if self.culled || !self.bounds.contains(px, py) {
            return false;
        }
        self.clip.is_none_or(|clip| clip.contains(px, py))
    }
}

/// Captured snapshot of an inspected node tree for a single frame.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InspectorSnapshot {
    /// Frame number at which this snapshot was taken.
    pub frame_index: u64,
    /// Ordered root node identifiers.
    pub root_ids: Vec<u64>,
    nodes: BTreeMap<u64, InspectedNode>,
}

impl InspectorSnapshot {
    /// Creates an empty snapshot for `frame_index`.
    #[must_use]
    pub fn new(frame_index: u64) -> Self {
        Self {
            frame_index,
            root_ids: Vec::new(),
            nodes: BTreeMap::new(),
        }
    }

    /// Inserts or replaces a node in the snapshot.
    ///
    /// Nodes without a `parent_id` are automatically added to `root_ids`.
    pub fn insert_node(&mut self, node: InspectedNode) {
        let id = node.node_id;
        let is_root = node.parent_id.is_none();
        self.nodes.insert(id, node);
        if is_root && !self.root_ids.contains(&id) {
            self.root_ids.push(id);
        }
    }

    /// Looks up a node by its identifier.
    #[must_use]
    pub fn node(&self, node_id: u64) -> Option<&InspectedNode> {
        self.nodes.get(&node_id)
    }

    /// Iterates over all nodes in identifier order.
    pub fn nodes(&self) -> impl Iterator<Item = &InspectedNode> {
        self.nodes.values()
    }

    /// Returns the number of nodes in the snapshot.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns `true` when the snapshot contains no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Returns all nodes currently marked dirty.
    #[must_use]
    pub fn dirty_nodes(&self) -> Vec<&InspectedNode> {
        self.nodes.values().filter(|n| n.dirty).collect()
    }

    /// Returns all nodes currently marked culled.
    #[must_use]
    pub fn culled_nodes(&self) -> Vec<&InspectedNode> {
        self.nodes.values().filter(|n| n.culled).collect()
    }

    /// Returns all nodes assigned to `layer`.
    #[must_use]
    pub fn nodes_on_layer(&self, layer: u32) -> Vec<&InspectedNode> {
        self.nodes.values().filter(|n| n.layer == layer).collect()
    }

    /// Performs front-to-back hit-testing across the tree at `(px, py)`.
    ///
    /// Culled nodes and subtrees clipped out by an ancestor clip rectangle are skipped.
    /// Results are ordered from topmost hit to deepest hit (higher `layer` first, then
    /// later paint order).
    #[must_use]
    pub fn hit_test(&self, px: f32, py: f32) -> Vec<u64> {
        let mut hits: Vec<(u32, usize, u64)> = Vec::new();
        let mut visit_order = 0usize;
        for &root_id in &self.root_ids {
            self.collect_hits(root_id, px, py, &mut visit_order, &mut hits);
        }
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        hits.into_iter().map(|(_, _, id)| id).collect()
    }

    /// Returns the single topmost node under `(px, py)`, if any.
    #[must_use]
    pub fn topmost_hit(&self, px: f32, py: f32) -> Option<&InspectedNode> {
        self.hit_test(px, py)
            .into_iter()
            .next()
            .and_then(|id| self.node(id))
    }

    /// Serializes this snapshot to JSON.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    fn collect_hits(
        &self,
        node_id: u64,
        px: f32,
        py: f32,
        visit_order: &mut usize,
        hits: &mut Vec<(u32, usize, u64)>,
    ) {
        let Some(node) = self.nodes.get(&node_id) else {
            return;
        };
        if node.culled {
            return;
        }
        if let Some(clip) = node.clip {
            if !clip.contains(px, py) {
                return;
            }
        }
        let order = *visit_order;
        *visit_order += 1;
        if node.bounds.contains(px, py) {
            hits.push((node.layer, order, node.node_id));
        }
        for &child_id in &node.children {
            self.collect_hits(child_id, px, py, visit_order, hits);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tree() -> InspectorSnapshot {
        let mut snap = InspectorSnapshot::new(7);
        snap.insert_node(
            InspectedNode::new(1, "root", InspectorRect::new(0.0, 0.0, 400.0, 300.0))
                .with_layer(0)
                .with_children(vec![2, 3, 4]),
        );
        snap.insert_node(
            InspectedNode::new(2, "back_card", InspectorRect::new(20.0, 20.0, 120.0, 120.0))
                .with_parent(1)
                .with_layer(0)
                .with_material("opaque")
                .with_dirty(true),
        );
        snap.insert_node(
            InspectedNode::new(
                3,
                "front_glass",
                InspectorRect::new(50.0, 50.0, 120.0, 120.0),
            )
            .with_parent(1)
            .with_layer(1)
            .with_material("glass"),
        );
        snap.insert_node(
            InspectedNode::new(
                4,
                "culled_node",
                InspectorRect::new(50.0, 50.0, 100.0, 100.0),
            )
            .with_parent(1)
            .with_layer(5)
            .with_culled(true),
        );
        snap
    }

    #[test]
    fn rect_contains_and_intersect() {
        let a = InspectorRect::new(0.0, 0.0, 100.0, 100.0);
        let b = InspectorRect::new(50.0, 50.0, 100.0, 100.0);
        assert!(a.contains(0.0, 0.0));
        assert!(a.contains(99.9, 99.9));
        assert!(!a.contains(100.0, 50.0));
        assert_eq!(
            a.intersect(&b),
            Some(InspectorRect::new(50.0, 50.0, 50.0, 50.0))
        );
        assert_eq!(
            a.intersect(&InspectorRect::new(200.0, 0.0, 10.0, 10.0)),
            None
        );
    }

    #[test]
    fn hit_test_respects_layer_and_culling() {
        let snap = sample_tree();
        assert_eq!(snap.len(), 4);
        assert_eq!(snap.dirty_nodes().len(), 1);
        assert_eq!(snap.culled_nodes().len(), 1);
        assert_eq!(snap.nodes_on_layer(1).len(), 1);

        let hits = snap.hit_test(60.0, 60.0);
        assert_eq!(hits, vec![3, 2, 1]);
        assert_eq!(snap.topmost_hit(60.0, 60.0).map(|n| n.node_id), Some(3));
        assert_eq!(snap.topmost_hit(350.0, 250.0).map(|n| n.node_id), Some(1));
        assert!(snap.hit_test(500.0, 500.0).is_empty());
    }

    #[test]
    fn clip_excludes_descendants_outside_clip_rect() {
        let mut snap = InspectorSnapshot::new(1);
        snap.insert_node(
            InspectedNode::new(1, "clipper", InspectorRect::new(0.0, 0.0, 200.0, 200.0))
                .with_clip(InspectorRect::new(0.0, 0.0, 100.0, 100.0))
                .with_children(vec![2]),
        );
        snap.insert_node(
            InspectedNode::new(2, "child", InspectorRect::new(80.0, 80.0, 80.0, 80.0))
                .with_parent(1),
        );
        assert_eq!(snap.hit_test(90.0, 90.0), vec![2, 1]);
        assert!(snap.hit_test(120.0, 120.0).is_empty());
    }

    #[test]
    fn json_roundtrip_preserves_snapshot() {
        let snap = sample_tree();
        let json = snap.to_json().expect("serialize snapshot");
        let decoded: InspectorSnapshot = serde_json::from_str(&json).expect("deserialize snapshot");
        assert_eq!(snap, decoded);
    }
}
