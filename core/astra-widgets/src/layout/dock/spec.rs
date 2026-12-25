//! Compact, byte-stable geometry carried on a `"Dock"` node's `label`.
//!
//! Mirrors [`crate::SplitSpec`]: all floats use fixed precision so an unchanged frame serializes
//! to an identical string, preserving the zero-work repeat-frame invariant. The `astra` crate
//! decodes this to position each `"DockPane"` child and to enumerate the internal boundaries that
//! carry a `"SplitDivider"`.

use crate::pane_grid::{PaneId, PaneRect};

/// One pane's id and resolved rectangle inside the dock bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockPaneRect {
    pub id: PaneId,
    pub rect: PaneRect,
}

/// Decoded geometry inputs for a `"Dock"` node.
#[derive(Debug, Clone, PartialEq)]
pub struct DockSpec {
    /// Pane id + rect pairs, in `DockLayout::layout` order.
    pub panes: Vec<DockPaneRect>,
    /// Divider drawn hairline width in logical px.
    pub thickness: f32,
    /// Divider pointer hit-target width in logical px.
    pub handle: f32,
    /// Tab-bar height in logical px (top strip of each pane).
    pub tab_bar_height: f32,
    /// Keyboard resize step as a fraction of the boundary extent.
    pub keyboard_step: f32,
}

impl DockSpec {
    /// Serializes this spec into a compact, byte-stable string for a node's `label`.
    ///
    /// Shape: `D;<thickness>;<handle>;<tab_bar_height>;<keyboard_step>;<id:x:y:w:h>|<id:...>`.
    #[must_use]
    pub fn encode(&self) -> String {
        let mut out = format!(
            "D;{:.1};{:.1};{:.1};{:.4};",
            self.thickness, self.handle, self.tab_bar_height, self.keyboard_step,
        );
        for (i, p) in self.panes.iter().enumerate() {
            if i > 0 {
                out.push('|');
            }
            out.push_str(&format!(
                "{}:{:.2}:{:.2}:{:.2}:{:.2}",
                p.id.0, p.rect.x, p.rect.y, p.rect.width, p.rect.height,
            ));
        }
        out
    }

    /// Parses a serialized [`DockSpec`] from a node's `label`.
    #[must_use]
    pub fn decode(raw: &str) -> Option<Self> {
        let mut head = raw.split(';');
        if head.next()? != "D" {
            return None;
        }
        let thickness = head.next()?.parse().ok()?;
        let handle = head.next()?.parse().ok()?;
        let tab_bar_height = head.next()?.parse().ok()?;
        let keyboard_step = head.next()?.parse().ok()?;
        let panes_raw = head.next().unwrap_or("");
        let mut panes = Vec::new();
        if !panes_raw.is_empty() {
            for entry in panes_raw.split('|') {
                let mut f = entry.split(':');
                let id = PaneId(f.next()?.parse().ok()?);
                let x = f.next()?.parse().ok()?;
                let y = f.next()?.parse().ok()?;
                let width = f.next()?.parse().ok()?;
                let height = f.next()?.parse().ok()?;
                panes.push(DockPaneRect {
                    id,
                    rect: PaneRect {
                        x,
                        y,
                        width,
                        height,
                    },
                });
            }
        }
        Some(Self {
            panes,
            thickness,
            handle,
            tab_bar_height,
            keyboard_step,
        })
    }

    /// The rect of a pane by id, if present.
    #[must_use]
    pub fn pane_rect(&self, id: PaneId) -> Option<PaneRect> {
        self.panes.iter().find(|p| p.id == id).map(|p| p.rect)
    }

    /// Enumerates the internal boundaries between adjacent panes.
    ///
    /// Two panes share a vertical boundary when they touch along an x edge and overlap in y
    /// (and symmetrically for a horizontal boundary). Robust for the binary-tree layouts
    /// [`crate::PaneGrid`] produces (every internal node bisects one rect along one axis), so each
    /// boundary separates exactly two adjacent leaves. See the module docs for the limitation.
    #[must_use]
    pub fn boundaries(&self) -> Vec<DockBoundary> {
        let mut raw = Vec::new();
        for (i, a) in self.panes.iter().enumerate() {
            for b in self.panes.iter().skip(i + 1) {
                if let Some(boundary) = boundary_between(a, b) {
                    raw.push(boundary);
                }
            }
        }
        merge_collinear(raw)
    }
}

/// Merges boundaries that lie on the same physical dividing line into one divider.
///
/// When a leaf pane borders a subtree (e.g. pane 1 is left of a right-hand vertical stack of
/// panes 2 and 3), the naive pairwise scan produces `(1,2)` and `(1,3)` for the same outer line.
/// Both resolve to the same containing split (resize pane = the leaf, same ratio), so they are
/// one boundary. Grouping by the left/top (`first`) pane and axis is unambiguous: a leaf has
/// exactly one parent split, hence one dividing line. The merged `combined` rect spans every pane
/// on both sides so the handle covers the full line.
fn merge_collinear(raw: Vec<DockBoundary>) -> Vec<DockBoundary> {
    let mut out: Vec<DockBoundary> = Vec::new();
    for b in raw {
        if let Some(existing) = out
            .iter_mut()
            .find(|e| e.first == b.first && e.axis == b.axis)
        {
            existing.combined = union_rect(existing.combined, b.combined);
            // Keep the smaller `second` id so the key stays deterministic across frames.
            if b.second.0 < existing.second.0 {
                existing.second = b.second;
            }
        } else {
            out.push(b);
        }
    }
    out
}

/// Orientation of a dock boundary: `Vertical` is a vertical line (panes side by side);
/// `Horizontal` is a horizontal line (panes stacked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryAxis {
    /// A vertical dividing line; the two panes are left/right of it.
    Vertical,
    /// A horizontal dividing line; the two panes are top/bottom of it.
    Horizontal,
}

/// An internal boundary between two adjacent panes, carrying a stable key and current ratio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockBoundary {
    /// The left/top pane of the adjacent pair; also the pane passed to `DockLayout::resize`.
    pub first: PaneId,
    /// The right/bottom pane of the adjacent pair.
    pub second: PaneId,
    /// Orientation of the dividing line.
    pub axis: BoundaryAxis,
    /// Ratio of the first (left/top) pane's extent over the combined extent of the pair.
    pub ratio: f32,
    /// The combined rectangle the two panes occupy (used for divider geometry).
    pub combined: PaneRect,
}

impl DockBoundary {
    /// Stable key derived from the sorted pane-id pair (`"b:{lo}:{hi}"`), independent of which
    /// pane is first, so the key stays stable as ratios change.
    #[must_use]
    pub fn key(&self) -> String {
        let (lo, hi) = if self.first.0 <= self.second.0 {
            (self.first.0, self.second.0)
        } else {
            (self.second.0, self.first.0)
        };
        format!("b:{lo}:{hi}")
    }

    /// The pane id to pass to `DockLayout::resize` to move this boundary. Both adjacent panes
    /// resolve to the same containing split, so the left/top (`first`) pane is used, which maps
    /// the ratio directly.
    #[must_use]
    pub fn resize_pane(&self) -> PaneId {
        self.first
    }
}

const EDGE_EPS: f32 = 0.5;

fn ranges_overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> bool {
    a0 < b1 - EDGE_EPS && b0 < a1 - EDGE_EPS
}

fn boundary_between(a: &DockPaneRect, b: &DockPaneRect) -> Option<DockBoundary> {
    let (ra, rb) = (a.rect, b.rect);
    // Vertical boundary: a's right edge touches b's left edge (or vice versa) and they overlap in y.
    if (ra.x + ra.width - rb.x).abs() < EDGE_EPS
        && ranges_overlap(ra.y, ra.y + ra.height, rb.y, rb.y + rb.height)
    {
        return Some(make_boundary(
            a,
            b,
            BoundaryAxis::Vertical,
            ra.width,
            ra.width + rb.width,
        ));
    }
    if (rb.x + rb.width - ra.x).abs() < EDGE_EPS
        && ranges_overlap(ra.y, ra.y + ra.height, rb.y, rb.y + rb.height)
    {
        return Some(make_boundary(
            b,
            a,
            BoundaryAxis::Vertical,
            rb.width,
            ra.width + rb.width,
        ));
    }
    // Horizontal boundary: a's bottom edge touches b's top edge (or vice versa) and overlap in x.
    if (ra.y + ra.height - rb.y).abs() < EDGE_EPS
        && ranges_overlap(ra.x, ra.x + ra.width, rb.x, rb.x + rb.width)
    {
        return Some(make_boundary(
            a,
            b,
            BoundaryAxis::Horizontal,
            ra.height,
            ra.height + rb.height,
        ));
    }
    if (rb.y + rb.height - ra.y).abs() < EDGE_EPS
        && ranges_overlap(ra.x, ra.x + ra.width, rb.x, rb.x + rb.width)
    {
        return Some(make_boundary(
            b,
            a,
            BoundaryAxis::Horizontal,
            rb.height,
            ra.height + rb.height,
        ));
    }
    None
}

/// Builds a boundary where `first` is the left/top pane. The combined rect spans both panes.
fn make_boundary(
    first: &DockPaneRect,
    second: &DockPaneRect,
    axis: BoundaryAxis,
    first_extent: f32,
    total_extent: f32,
) -> DockBoundary {
    let ratio = if total_extent > f32::EPSILON {
        first_extent / total_extent
    } else {
        0.5
    };
    DockBoundary {
        first: first.id,
        second: second.id,
        axis,
        ratio,
        combined: union_rect(first.rect, second.rect),
    }
}

fn union_rect(a: PaneRect, b: PaneRect) -> PaneRect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let r = (a.x + a.width).max(b.x + b.width);
    let btm = (a.y + a.height).max(b.y + b.height);
    PaneRect {
        x,
        y,
        width: r - x,
        height: btm - y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> DockSpec {
        DockSpec {
            panes: vec![
                DockPaneRect {
                    id: PaneId(1),
                    rect: PaneRect {
                        x: 0.0,
                        y: 0.0,
                        width: 100.0,
                        height: 200.0,
                    },
                },
                DockPaneRect {
                    id: PaneId(2),
                    rect: PaneRect {
                        x: 100.0,
                        y: 0.0,
                        width: 100.0,
                        height: 200.0,
                    },
                },
            ],
            thickness: 1.0,
            handle: 8.0,
            tab_bar_height: 28.0,
            keyboard_step: 0.02,
        }
    }

    #[test]
    fn dock_spec_round_trips_and_is_byte_stable() {
        let s = spec();
        let encoded = s.encode();
        assert_eq!(encoded, s.encode(), "encoding is deterministic");
        let decoded = DockSpec::decode(&encoded).expect("decode");
        assert_eq!(decoded.encode(), encoded, "round-trip is byte-stable");
        assert_eq!(decoded.panes.len(), 2);
        assert_eq!(decoded.pane_rect(PaneId(2)).unwrap().x, 100.0);
        assert_eq!(decoded.tab_bar_height, 28.0);
    }

    #[test]
    fn dock_spec_rejects_foreign_labels() {
        assert!(DockSpec::decode("H,0.5,0.1,0.9,0,1.0,8.0,0.0,0.0,0.02").is_none());
    }

    #[test]
    fn enumerates_a_single_vertical_boundary_with_ratio() {
        let b = spec().boundaries();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].axis, BoundaryAxis::Vertical);
        assert_eq!(b[0].first, PaneId(1));
        assert_eq!(b[0].second, PaneId(2));
        assert!((b[0].ratio - 0.5).abs() < 1e-4);
        assert_eq!(b[0].key(), "b:1:2");
        assert_eq!(b[0].resize_pane(), PaneId(1));
    }

    #[test]
    fn nested_layout_yields_distinct_boundary_keys() {
        // Outer split: pane 1 (left) | right subtree. Right subtree split vertically into 2 / 3.
        let s = DockSpec {
            panes: vec![
                DockPaneRect {
                    id: PaneId(1),
                    rect: PaneRect {
                        x: 0.0,
                        y: 0.0,
                        width: 100.0,
                        height: 200.0,
                    },
                },
                DockPaneRect {
                    id: PaneId(2),
                    rect: PaneRect {
                        x: 100.0,
                        y: 0.0,
                        width: 100.0,
                        height: 80.0,
                    },
                },
                DockPaneRect {
                    id: PaneId(3),
                    rect: PaneRect {
                        x: 100.0,
                        y: 80.0,
                        width: 100.0,
                        height: 120.0,
                    },
                },
            ],
            thickness: 1.0,
            handle: 8.0,
            tab_bar_height: 28.0,
            keyboard_step: 0.02,
        };
        let keys: Vec<String> = s.boundaries().iter().map(DockBoundary::key).collect();
        assert!(keys.contains(&"b:1:2".to_string()) || keys.contains(&"b:1:3".to_string()));
        assert!(keys.contains(&"b:2:3".to_string()));
        // The inner (2|3) boundary is horizontal; the outer boundary is vertical.
        let inner = s
            .boundaries()
            .into_iter()
            .find(|b| b.key() == "b:2:3")
            .unwrap();
        assert_eq!(inner.axis, BoundaryAxis::Horizontal);
    }
}
