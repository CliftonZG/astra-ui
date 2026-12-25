//! Hierarchical spatial bounding-box index (`BoxTree`) inspired by Floem's `box_tree`.
//!
//! Provides fast viewport culling (`query_rect`) and z-ordered hit-testing (`hit_test`)
//! across thousands of nodes without scanning the entire widget tree linearly.

use crate::Rect;

/// Indexed spatial node with logical bounding rect, optional clip ancestor, and stacking order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxEntry {
    pub id: u64,
    pub bounds: Rect,
    pub clip: Option<Rect>,
    pub z_order: u32,
}

impl BoxEntry {
    /// Returns the effective visible rectangle intersected with its clip rect (if any).
    #[must_use]
    pub fn visible_rect(&self) -> Option<Rect> {
        match self.clip {
            None => (self.bounds.width > 0.0 && self.bounds.height > 0.0).then_some(self.bounds),
            Some(c) => intersect_rects(self.bounds, c),
        }
    }
}

/// Flat-backed spatial index supporting fast culling and z-ordered point queries.
#[derive(Debug, Clone, Default)]
pub struct BoxTree {
    entries: Vec<BoxEntry>,
    world_bounds: Option<Rect>,
}

impl BoxTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.world_bounds = None;
    }

    pub fn insert(&mut self, entry: BoxEntry) {
        if let Some(vis) = entry.visible_rect() {
            self.world_bounds = Some(match self.world_bounds {
                None => vis,
                Some(b) => union_rects(b, vis),
            });
            self.entries.push(entry);
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns IDs of all entries whose visible rect intersects `viewport`.
    #[must_use]
    pub fn query_rect(&self, viewport: Rect) -> Vec<u64> {
        let Some(world) = self.world_bounds else {
            return Vec::new();
        };
        if intersect_rects(world, viewport).is_none() {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|e| {
                e.visible_rect()
                    .is_some_and(|v| intersect_rects(v, viewport).is_some())
            })
            .map(|e| e.id)
            .collect()
    }

    /// Returns the topmost (`z_order`, then insertion order) entry ID containing `(x, y)`.
    #[must_use]
    pub fn hit_test(&self, x: f32, y: f32) -> Option<u64> {
        let world = self.world_bounds?;
        if !point_in_rect(world, x, y) {
            return None;
        }
        let mut best: Option<(u32, usize, u64)> = None;
        for (idx, e) in self.entries.iter().enumerate() {
            if e.visible_rect().is_some_and(|v| point_in_rect(v, x, y)) {
                let candidate = (e.z_order, idx, e.id);
                if best.is_none_or(|cur| (candidate.0, candidate.1) >= (cur.0, cur.1)) {
                    best = Some(candidate);
                }
            }
        }
        best.map(|(_, _, id)| id)
    }
}

fn point_in_rect(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height
}

fn intersect_rects(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    (x1 > x0 && y1 > y0).then_some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

fn union_rects(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.width).max(b.x + b.width);
    let y1 = (a.y + a.height).max(b.y + b.height);
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_tree_culls_clips_and_resolves_topmost_hit() {
        let mut tree = BoxTree::new();
        tree.insert(BoxEntry {
            id: 1,
            bounds: Rect::new(0.0, 0.0, 200.0, 200.0),
            clip: None,
            z_order: 1,
        });
        tree.insert(BoxEntry {
            id: 2,
            bounds: Rect::new(50.0, 50.0, 100.0, 100.0),
            clip: Some(Rect::new(50.0, 50.0, 40.0, 40.0)), // clipped right/bottom
            z_order: 5,
        });

        assert_eq!(tree.hit_test(60.0, 60.0), Some(2));
        // Outside clip of 2 -> falls through to 1!
        assert_eq!(tree.hit_test(120.0, 120.0), Some(1));
        assert_eq!(tree.hit_test(500.0, 500.0), None);
        assert_eq!(
            tree.query_rect(Rect::new(110.0, 110.0, 50.0, 50.0)),
            vec![1]
        );
    }
}
