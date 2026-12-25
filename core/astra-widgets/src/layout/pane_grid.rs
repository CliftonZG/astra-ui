//! Recursive binary-tree tiling pane grid model inspired by `iced`'s `pane_grid`.
//!
//! Supports split, close (sibling absorbs space), swap, ratio resize, and maximize/restore,
//! with a pure `layout()` that resolves every pane to a logical rectangle.

use serde::{Deserialize, Serialize};

/// Stable identifier of a pane inside a [`PaneGrid`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PaneId(pub u64);

/// Split direction: `Horizontal` places panes side by side, `Vertical` stacks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

/// Plain logical rectangle (kept local so the model has zero cross-crate coupling).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PaneRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Node {
    Pane(PaneId),
    Split {
        axis: SplitAxis,
        ratio: f32,
        a: Box<Node>,
        b: Box<Node>,
    },
}

fn is_leaf(node: &Node, target: PaneId) -> bool {
    matches!(node, Node::Pane(id) if *id == target)
}

fn contains(node: &Node, target: PaneId) -> bool {
    match node {
        Node::Pane(id) => *id == target,
        Node::Split { a, b, .. } => contains(a, target) || contains(b, target),
    }
}

fn split_leaf(node: &mut Node, target: PaneId, new_id: PaneId, axis: SplitAxis) -> bool {
    match node {
        Node::Pane(id) if *id == target => {
            *node = Node::Split {
                axis,
                ratio: 0.5,
                a: Box::new(Node::Pane(target)),
                b: Box::new(Node::Pane(new_id)),
            };
            true
        }
        Node::Pane(_) => false,
        Node::Split { a, b, .. } => {
            split_leaf(a, target, new_id, axis) || split_leaf(b, target, new_id, axis)
        }
    }
}

fn close_in(node: &mut Node, target: PaneId) -> bool {
    let replacement = match node {
        Node::Pane(_) => return false,
        Node::Split { a, b, .. } => {
            if is_leaf(a, target) {
                Some(std::mem::replace(&mut **b, Node::Pane(PaneId(0))))
            } else if is_leaf(b, target) {
                Some(std::mem::replace(&mut **a, Node::Pane(PaneId(0))))
            } else {
                return close_in(a, target) || close_in(b, target);
            }
        }
    };
    match replacement {
        Some(r) => {
            *node = r;
            true
        }
        None => false,
    }
}

fn swap_ids(node: &mut Node, x: PaneId, y: PaneId) {
    match node {
        Node::Pane(id) => {
            if *id == x {
                *id = y;
            } else if *id == y {
                *id = x;
            }
        }
        Node::Split { a, b, .. } => {
            swap_ids(a, x, y);
            swap_ids(b, x, y);
        }
    }
}

fn set_ratio_in(node: &mut Node, target: PaneId, new_ratio: f32) -> bool {
    match node {
        Node::Pane(_) => false,
        Node::Split { ratio, a, b, .. } => {
            if is_leaf(a, target) || is_leaf(b, target) {
                *ratio = new_ratio.clamp(0.1, 0.9);
                true
            } else {
                set_ratio_in(a, target, new_ratio) || set_ratio_in(b, target, new_ratio)
            }
        }
    }
}

fn layout_node(node: &Node, r: PaneRect, out: &mut Vec<(PaneId, PaneRect)>) {
    match node {
        Node::Pane(id) => out.push((*id, r)),
        Node::Split { axis, ratio, a, b } => match axis {
            SplitAxis::Horizontal => {
                let aw = r.width * ratio;
                layout_node(a, PaneRect { width: aw, ..r }, out);
                layout_node(
                    b,
                    PaneRect {
                        x: r.x + aw,
                        width: r.width - aw,
                        ..r
                    },
                    out,
                );
            }
            SplitAxis::Vertical => {
                let ah = r.height * ratio;
                layout_node(a, PaneRect { height: ah, ..r }, out);
                layout_node(
                    b,
                    PaneRect {
                        y: r.y + ah,
                        height: r.height - ah,
                        ..r
                    },
                    out,
                );
            }
        },
    }
}

/// Tiling pane grid state model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneGrid {
    root: Node,
    next_id: u64,
    maximized: Option<PaneId>,
}

impl PaneGrid {
    /// Creates a grid with one pane and returns it with that pane's ID.
    #[must_use]
    pub fn new() -> (Self, PaneId) {
        let first = PaneId(1);
        (
            Self {
                root: Node::Pane(first),
                next_id: 2,
                maximized: None,
            },
            first,
        )
    }

    /// Splits `pane` along `axis`, returning the new pane (placed second).
    pub fn split(&mut self, pane: PaneId, axis: SplitAxis) -> Option<PaneId> {
        let new_id = PaneId(self.next_id);
        if split_leaf(&mut self.root, pane, new_id, axis) {
            self.next_id += 1;
            Some(new_id)
        } else {
            None
        }
    }

    /// Closes `pane`; its sibling absorbs the space. The last pane cannot be closed.
    pub fn close(&mut self, pane: PaneId) -> bool {
        let closed = close_in(&mut self.root, pane);
        if closed && self.maximized == Some(pane) {
            self.maximized = None;
        }
        closed
    }

    /// Swaps the positions of two panes.
    pub fn swap(&mut self, x: PaneId, y: PaneId) -> bool {
        if x == y || !contains(&self.root, x) || !contains(&self.root, y) {
            return false;
        }
        swap_ids(&mut self.root, x, y);
        true
    }

    /// Sets the divider ratio of the split directly containing `pane` (clamped to `0.1..=0.9`).
    pub fn resize(&mut self, pane: PaneId, ratio: f32) -> bool {
        set_ratio_in(&mut self.root, pane, ratio)
    }

    pub fn maximize(&mut self, pane: PaneId) {
        if contains(&self.root, pane) {
            self.maximized = Some(pane);
        }
    }

    pub fn restore(&mut self) {
        self.maximized = None;
    }

    #[must_use]
    pub fn maximized(&self) -> Option<PaneId> {
        self.maximized
    }

    /// Resolves every visible pane to a rectangle inside `bounds`.
    #[must_use]
    pub fn layout(&self, bounds: PaneRect) -> Vec<(PaneId, PaneRect)> {
        if let Some(id) = self.maximized {
            return vec![(id, bounds)];
        }
        let mut out = Vec::new();
        layout_node(&self.root, bounds, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: PaneRect = PaneRect {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 100.0,
    };

    #[test]
    fn pane_grid_splits_resizes_swaps_maximizes_and_closes() {
        let (mut grid, p1) = PaneGrid::new();
        let p2 = grid.split(p1, SplitAxis::Horizontal).expect("split");
        let p3 = grid.split(p2, SplitAxis::Vertical).expect("split");
        let l = grid.layout(B);
        assert_eq!(l.len(), 3);
        assert_eq!(
            l[0],
            (
                p1,
                PaneRect {
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 100.0
                }
            )
        );
        assert_eq!(
            l[2],
            (
                p3,
                PaneRect {
                    x: 100.0,
                    y: 50.0,
                    width: 100.0,
                    height: 50.0
                }
            )
        );

        assert!(grid.resize(p1, 0.25));
        assert!((grid.layout(B)[0].1.width - 50.0).abs() < 1e-4);

        assert!(grid.swap(p1, p3));
        assert_eq!(grid.layout(B)[0].0, p3);

        grid.maximize(p2);
        assert_eq!(grid.layout(B), vec![(p2, B)]);
        grid.restore();

        assert!(grid.close(p2));
        assert_eq!(grid.layout(B).len(), 2);
        assert!(grid.close(p3));
        assert!(!grid.close(p1), "last pane must stay");
    }
}
