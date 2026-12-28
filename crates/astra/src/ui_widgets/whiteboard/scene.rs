//! Infinite whiteboard scene graph (`BoardScene`) supporting Excalidraw & Apple
//! Freeform elements: rough/crisp shapes, sticky notes, presentation frames,
//! pressure-sensitive freehand ink, anchored connectors (straight/orthogonal/curved),
//! grouping, z-order, locking, undo/redo snapshots, and standalone SVG export.

use super::ink::{InkSample, InkStyle};
use super::rough::RoughStyle;
use astra_render::Rect;
use astra_style_layout::Color;
use std::collections::BTreeMap;

/// Unique identifier for an element on a [`BoardScene`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElementId(pub u64);

/// Unique identifier for a grouped set of elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u64);

/// Edge attachment side for bound connectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnchorSide {
    #[default]
    Auto,
    Top,
    Right,
    Bottom,
    Left,
    Center,
}

/// Endpoint of a connector: either a free world coordinate or bound to a shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConnectorEndpoint {
    Free(f32, f32),
    Bound { target: ElementId, side: AnchorSide },
}

/// Connector path routing style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectorRouting {
    #[default]
    Straight,
    Orthogonal,
    Curved,
}

/// Arrowhead cap drawn at a connector endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArrowHead {
    None,
    #[default]
    Arrow,
    Dot,
    Diamond,
}

/// Element geometry & semantic kind.
#[derive(Debug, Clone, PartialEq)]
pub enum BoardShape {
    Rect { radius: f32 },
    Diamond,
    Ellipse,
    StickyNote,
    Frame { title: String },
    Text { font_size: f32 },
    Freehand { samples: Vec<InkSample>, ink: InkStyle },
    Connector {
        start: ConnectorEndpoint,
        end: ConnectorEndpoint,
        routing: ConnectorRouting,
        start_head: ArrowHead,
        end_head: ArrowHead,
    },
}

/// One visual item placed on an infinite whiteboard.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardElement {
    pub id: ElementId,
    pub rect: Rect,
    pub label: String,
    pub stroke_color: Color,
    pub fill_color: Color,
    pub stroke_width: f32,
    pub rough: RoughStyle,
    pub shape: BoardShape,
    pub group: Option<GroupId>,
    pub locked: bool,
    pub z_index: i32,
}

impl BoardElement {
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        (
            self.rect.x + self.rect.width * 0.5,
            self.rect.y + self.rect.height * 0.5,
        )
    }

    /// Computes an anchor point on this element's boundary facing `(toward_x, toward_y)`.
    #[must_use]
    pub fn anchor_point(&self, side: AnchorSide, toward_x: f32, toward_y: f32) -> (f32, f32) {
        let (cx, cy) = self.center();
        let effective = match side {
            AnchorSide::Auto => {
                let dx = toward_x - cx;
                let dy = toward_y - cy;
                if dx.abs() * self.rect.height.max(1.0) >= dy.abs() * self.rect.width.max(1.0) {
                    if dx >= 0.0 {
                        AnchorSide::Right
                    } else {
                        AnchorSide::Left
                    }
                } else if dy >= 0.0 {
                    AnchorSide::Bottom
                } else {
                    AnchorSide::Top
                }
            }
            other => other,
        };
        match effective {
            AnchorSide::Top => (cx, self.rect.y),
            AnchorSide::Right => (self.rect.x + self.rect.width, cy),
            AnchorSide::Bottom => (cx, self.rect.y + self.rect.height),
            AnchorSide::Left => (self.rect.x, cy),
            AnchorSide::Center | AnchorSide::Auto => (cx, cy),
        }
    }
}

/// Complete infinite whiteboard document with undo/redo, grouping, and SVG export.
#[derive(Debug, Clone)]
pub struct BoardScene {
    elements: BTreeMap<ElementId, BoardElement>,
    next_id: u64,
    next_group: u64,
    undo_stack: Vec<BTreeMap<ElementId, BoardElement>>,
    redo_stack: Vec<BTreeMap<ElementId, BoardElement>>,
    max_history: usize,
}

impl Default for BoardScene {
    fn default() -> Self {
        Self {
            elements: BTreeMap::new(),
            next_id: 1,
            next_group: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: 64,
        }
    }
}

impl BoardScene {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshots the current state onto the undo stack before a mutation.
    pub fn checkpoint(&mut self) {
        self.undo_stack.push(self.elements.clone());
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// Reverts to the previous checkpoint.
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.elements.clone());
            self.elements = prev;
            true
        } else {
            false
        }
    }

    /// Reapplies a reverted checkpoint.
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.elements.clone());
            self.elements = next;
            true
        } else {
            false
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.elements.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    #[must_use]
    pub fn get(&self, id: ElementId) -> Option<&BoardElement> {
        self.elements.get(&id)
    }

    pub fn get_mut(&mut self, id: ElementId) -> Option<&mut BoardElement> {
        self.elements.get_mut(&id)
    }

    /// Inserts a new element and returns its assigned [`ElementId`].
    pub fn add_element(
        &mut self,
        rect: Rect,
        shape: BoardShape,
        label: impl Into<String>,
        stroke_color: Color,
        fill_color: Color,
        rough: RoughStyle,
    ) -> ElementId {
        self.checkpoint();
        let id = ElementId(self.next_id);
        self.next_id += 1;
        let max_z = self.elements.values().map(|e| e.z_index).max().unwrap_or(0);
        let z_index = if matches!(shape, BoardShape::Frame { .. }) {
            self.elements.values().map(|e| e.z_index).min().unwrap_or(0) - 1
        } else {
            max_z + 1
        };
        let mut style = rough;
        if style.seed == 1 {
            style.seed = id.0.wrapping_mul(2654435761);
        }
        self.elements.insert(
            id,
            BoardElement {
                id,
                rect,
                label: label.into(),
                stroke_color,
                fill_color,
                stroke_width: 2.0,
                rough: style,
                shape,
                group: None,
                locked: false,
                z_index,
            },
        );
        id
    }

    /// Convenience helper to add a bound or free connector between two endpoints.
    pub fn add_connector(
        &mut self,
        start: ConnectorEndpoint,
        end: ConnectorEndpoint,
        routing: ConnectorRouting,
        stroke_color: Color,
        rough: RoughStyle,
    ) -> ElementId {
        self.add_element(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            BoardShape::Connector {
                start,
                end,
                routing,
                start_head: ArrowHead::None,
                end_head: ArrowHead::Arrow,
            },
            "",
            stroke_color,
            Color::rgba(0.0, 0.0, 0.0, 0.0),
            rough,
        )
    }

    /// Removes `id` if it exists and is unlocked.
    pub fn remove(&mut self, id: ElementId) -> bool {
        if self.elements.get(&id).is_some_and(|e| e.locked) {
            return false;
        }
        self.checkpoint();
        self.elements.remove(&id).is_some()
    }

    /// Returns all elements sorted back-to-front by `z_index` (then `ElementId`).
    #[must_use]
    pub fn elements_sorted(&self) -> Vec<&BoardElement> {
        let mut list: Vec<&BoardElement> = self.elements.values().collect();
        list.sort_by_key(|e| (e.z_index, e.id));
        list
    }

    /// Moves `id` to the top of the z-order stack.
    pub fn bring_to_front(&mut self, id: ElementId) {
        let max_z = self.elements.values().map(|e| e.z_index).max().unwrap_or(0);
        if let Some(e) = self.elements.get_mut(&id) {
            e.z_index = max_z + 1;
        }
    }

    /// Moves `id` to the bottom of the z-order stack.
    pub fn send_to_back(&mut self, id: ElementId) {
        let min_z = self.elements.values().map(|e| e.z_index).min().unwrap_or(0);
        if let Some(e) = self.elements.get_mut(&id) {
            e.z_index = min_z - 1;
        }
    }

    /// Groups `ids` under a new [`GroupId`].
    pub fn group(&mut self, ids: &[ElementId]) -> Option<GroupId> {
        if ids.len() < 2 {
            return None;
        }
        self.checkpoint();
        let gid = GroupId(self.next_group);
        self.next_group += 1;
        for id in ids {
            if let Some(e) = self.elements.get_mut(id) {
                e.group = Some(gid);
            }
        }
        Some(gid)
    }

    /// Clears `group` from all elements belonging to `gid`.
    pub fn ungroup(&mut self, gid: GroupId) {
        self.checkpoint();
        for e in self.elements.values_mut() {
            if e.group == Some(gid) {
                e.group = None;
            }
        }
    }

    /// Duplicates `ids` offset by `(dx, dy)` and returns the newly created IDs.
    pub fn duplicate(&mut self, ids: &[ElementId], dx: f32, dy: f32) -> Vec<ElementId> {
        let clones: Vec<BoardElement> = ids
            .iter()
            .filter_map(|id| self.elements.get(id).cloned())
            .collect();
        if clones.is_empty() {
            return Vec::new();
        }
        self.checkpoint();
        let mut created = Vec::with_capacity(clones.len());
        let mut max_z = self.elements.values().map(|e| e.z_index).max().unwrap_or(0);
        for mut item in clones {
            let new_id = ElementId(self.next_id);
            self.next_id += 1;
            max_z += 1;
            item.id = new_id;
            item.rect.x += dx;
            item.rect.y += dy;
            item.locked = false;
            item.group = None;
            item.z_index = max_z;
            self.elements.insert(new_id, item);
            created.push(new_id);
        }
        created
    }

    /// Resolves a connector's world-space polyline points, dynamically tracking bound shapes.
    #[must_use]
    pub fn resolve_connector_points(&self, elem: &BoardElement) -> Option<Vec<(f32, f32)>> {
        let BoardShape::Connector {
            start,
            end,
            routing,
            ..
        } = elem.shape
        else {
            return None;
        };

        let raw_start = match start {
            ConnectorEndpoint::Free(x, y) => (x, y),
            ConnectorEndpoint::Bound { target, .. } => self.elements.get(&target)?.center(),
        };
        let raw_end = match end {
            ConnectorEndpoint::Free(x, y) => (x, y),
            ConnectorEndpoint::Bound { target, .. } => self.elements.get(&target)?.center(),
        };

        let p0 = match start {
            ConnectorEndpoint::Free(x, y) => (x, y),
            ConnectorEndpoint::Bound { target, side } => {
                self.elements.get(&target)?.anchor_point(side, raw_end.0, raw_end.1)
            }
        };
        let p1 = match end {
            ConnectorEndpoint::Free(x, y) => (x, y),
            ConnectorEndpoint::Bound { target, side } => {
                self.elements.get(&target)?.anchor_point(side, raw_start.0, raw_start.1)
            }
        };

        let pts = match routing {
            ConnectorRouting::Straight => vec![p0, p1],
            ConnectorRouting::Orthogonal => {
                let mid_x = (p0.0 + p1.0) * 0.5;
                vec![p0, (mid_x, p0.1), (mid_x, p1.1), p1]
            }
            ConnectorRouting::Curved => {
                let mx = (p0.0 + p1.0) * 0.5;
                let my = (p0.1 + p1.1) * 0.5;
                let dx = p1.0 - p0.0;
                let dy = p1.1 - p0.1;
                let cx = mx - dy * 0.18;
                let cy = my + dx * 0.18;
                (0..=12)
                    .map(|i| {
                        let t = i as f32 / 12.0;
                        let u = 1.0 - t;
                        (
                            u * u * p0.0 + 2.0 * u * t * cx + t * t * p1.0,
                            u * u * p0.1 + 2.0 * u * t * cy + t * t * p1.1,
                        )
                    })
                    .collect()
            }
        };
        Some(pts)
    }

    /// Exports the whiteboard scene as a clean standalone SVG document.
    #[must_use]
    pub fn export_svg(&self) -> String {
        super::svg_export::export_board_svg(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bound_connector_tracks_shape_movement_and_undo_restores() {
        let mut scene = BoardScene::new();
        let a = scene.add_element(
            Rect::new(0.0, 0.0, 100.0, 60.0),
            BoardShape::Rect { radius: 8.0 },
            "Client",
            Color::rgba(0.9, 0.9, 0.9, 1.0),
            Color::rgba(0.2, 0.3, 0.5, 1.0),
            RoughStyle::sketchy(1),
        );
        let b = scene.add_element(
            Rect::new(220.0, 0.0, 100.0, 60.0),
            BoardShape::Diamond,
            "Gateway",
            Color::rgba(0.9, 0.9, 0.9, 1.0),
            Color::rgba(0.4, 0.2, 0.5, 1.0),
            RoughStyle::sketchy(2),
        );
        let arrow = scene.add_connector(
            ConnectorEndpoint::Bound {
                target: a,
                side: AnchorSide::Auto,
            },
            ConnectorEndpoint::Bound {
                target: b,
                side: AnchorSide::Auto,
            },
            ConnectorRouting::Orthogonal,
            Color::rgba(1.0, 0.8, 0.2, 1.0),
            RoughStyle::crisp(),
        );

        let pts = scene.resolve_connector_points(scene.get(arrow).unwrap()).unwrap();
        assert_eq!(pts.len(), 4);
        assert_eq!(pts[0], (100.0, 30.0)); // right edge of A
        assert_eq!(pts[3], (220.0, 30.0)); // left edge of B

        // Move B downward -> bound connector updates automatically
        scene.checkpoint();
        scene.get_mut(b).unwrap().rect.y = 140.0;
        let pts2 = scene.resolve_connector_points(scene.get(arrow).unwrap()).unwrap();
        assert_eq!(pts2[3], (270.0, 140.0)); // auto-anchors to top edge of B

        assert!(scene.undo());
        assert_eq!(scene.get(b).unwrap().rect.y, 0.0);
        assert!(scene.export_svg().contains("<svg "));
    }
}
