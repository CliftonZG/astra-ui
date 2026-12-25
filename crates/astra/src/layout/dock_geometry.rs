//! Pure geometry for the `"Dock"` node: pane placement, tab-bar/content split, and divider
//! handle rects derived from the decoded [`DockSpec`]. Mirrors `split.rs` + `collect_split_rects`.
//!
//! All model rects in a [`DockSpec`] are dock-local (origin `0,0`); the collector offsets them by
//! the dock node's rendered origin so panes and dividers land in screen space.

use crate::runtime::rect_map::RectMap;
use astra_render::Rect;
use astra_style_layout::LayoutTree;
use astra_widgets::{BoundaryAxis, DockBoundary, DockSpec, PaneRect, ScrollState2D, ViewNode};
use std::collections::BTreeMap;

/// Splits a pane rect into its top tab-bar strip and the remaining content rect.
#[must_use]
pub(crate) fn split_pane_rect(pane: Rect, tab_bar_height: f32) -> (Rect, Rect) {
    let bar_h = tab_bar_height.clamp(0.0, pane.height);
    let tab_bar = Rect::new(pane.x, pane.y, pane.width, bar_h);
    let content = Rect::new(
        pane.x,
        pane.y + bar_h,
        pane.width,
        (pane.height - bar_h).max(0.0),
    );
    (tab_bar, content)
}

/// The oversized handle rect for a boundary, centered on the dividing line.
#[must_use]
pub(crate) fn divider_handle_rect(
    boundary: &DockBoundary,
    origin: (f32, f32),
    thickness: f32,
    handle: f32,
) -> Rect {
    let c: PaneRect = boundary.combined;
    let handle_w = handle.max(thickness).max(0.0);
    match boundary.axis {
        BoundaryAxis::Vertical => {
            let boundary_x = origin.0 + c.x + c.width * boundary.ratio;
            Rect::new(
                boundary_x - handle_w * 0.5,
                origin.1 + c.y,
                handle_w,
                c.height,
            )
        }
        BoundaryAxis::Horizontal => {
            let boundary_y = origin.1 + c.y + c.height * boundary.ratio;
            Rect::new(
                origin.0 + c.x,
                boundary_y - handle_w * 0.5,
                c.width,
                handle_w,
            )
        }
    }
}

/// Overrides the `"DockPane"` and `"SplitDivider"` children of a `"Dock"` node with rects derived
/// from the decoded [`DockSpec`], and splits each pane into tab-bar + content. Mirrors
/// `collect_split_rects`.
pub(crate) fn collect_dock_rects(
    node: &ViewNode,
    layout: &LayoutTree,
    states: &BTreeMap<u64, ScrollState2D>,
    offset: (f32, f32),
    out: &mut RectMap,
    mut extents: Option<&mut BTreeMap<u64, astra_widgets::ExtentCache>>,
) {
    let Some(spec) = node.label.as_deref().and_then(DockSpec::decode) else {
        for child in &node.children {
            super::scroll_geometry::collect_rects(
                child,
                layout,
                states,
                offset,
                out,
                extents.as_deref_mut(),
            );
        }
        return;
    };
    let Some(dock_rect) = layout
        .rect(node.id.0)
        .map(|r| Rect::new(r.x - offset.0, r.y - offset.1, r.width, r.height))
    else {
        return;
    };
    let origin = (dock_rect.x, dock_rect.y);
    let boundaries = spec.boundaries();

    for child in &node.children {
        match child.kind.as_str() {
            "DockPane" => place_pane(
                child,
                &spec,
                origin,
                layout,
                states,
                offset,
                out,
                extents.as_deref_mut(),
            ),
            "SplitDivider" => {
                if let Some(rect) = divider_rect_for(child, &boundaries, &spec, origin) {
                    out.insert(child.id.0, rect);
                }
            }
            _ => super::scroll_geometry::collect_rects(
                child,
                layout,
                states,
                offset,
                out,
                extents.as_deref_mut(),
            ),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place_pane(
    pane: &ViewNode,
    spec: &DockSpec,
    origin: (f32, f32),
    layout: &LayoutTree,
    states: &BTreeMap<u64, ScrollState2D>,
    offset: (f32, f32),
    out: &mut RectMap,
    mut extents: Option<&mut BTreeMap<u64, astra_widgets::ExtentCache>>,
) {
    let Some(pane_id) = pane_id_of(pane) else {
        return;
    };
    let Some(model) = spec.pane_rect(pane_id) else {
        return;
    };
    let pane_rect = Rect::new(
        origin.0 + model.x,
        origin.1 + model.y,
        model.width,
        model.height,
    );
    out.insert(pane.id.0, pane_rect);
    let (tab_bar_rect, content_rect) = split_pane_rect(pane_rect, spec.tab_bar_height);

    // Children: [DockTabBar, content]. Shift each subtree so it lands on its assigned rect.
    for (child, rect) in pane.children.iter().zip([tab_bar_rect, content_rect]) {
        let placed = layout.rect(child.id.0);
        let (dx, dy) = placed.map_or((0.0, 0.0), |p| {
            ((p.x - offset.0) - rect.x, (p.y - offset.1) - rect.y)
        });
        super::scroll_geometry::collect_rects(
            child,
            layout,
            states,
            (offset.0 + dx, offset.1 + dy),
            out,
            extents.as_deref_mut(),
        );
        out.insert(child.id.0, rect);
    }
}

/// The pane id encoded in a `"DockPane"` node's `key` modifier (`"pane:{id}"`).
fn pane_id_of(pane: &ViewNode) -> Option<astra_widgets::PaneId> {
    let key = pane.modifiers.key.as_deref()?;
    let id = key.strip_prefix("pane:")?.parse().ok()?;
    Some(astra_widgets::PaneId(id))
}

/// Resolves a divider child's handle rect by matching its `key` to a boundary key.
fn divider_rect_for(
    divider: &ViewNode,
    boundaries: &[DockBoundary],
    spec: &DockSpec,
    origin: (f32, f32),
) -> Option<Rect> {
    let key = divider.modifiers.key.as_deref()?;
    let boundary = boundaries.iter().find(|b| b.key() == key)?;
    Some(divider_handle_rect(
        boundary,
        origin,
        spec.thickness,
        spec.handle,
    ))
}

/// Resolved intent of a tab drag released over the dock, in model terms (no snap policy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DropIntent {
    /// Move (or reorder) the tab into `pane` at `index`.
    Move {
        pane: astra_widgets::PaneId,
        index: usize,
    },
    /// Split the tab out onto an edge of `pane` along `axis`.
    Split {
        pane: astra_widgets::PaneId,
        axis: astra_widgets::SplitAxis,
    },
}

/// Fraction of each pane dimension treated as an edge band for edge-dock (outer `EDGE_BAND`).
const EDGE_BAND: f32 = 0.25;

/// Classifies a pointer drop over the dock into a [`DropIntent`].
///
/// - Over a pane's outer edge band → split out on that edge (left/right → `Horizontal`,
///   top/bottom → `Vertical`).
/// - Over the tab-bar strip → reorder/insert at the index nearest the pointer.
/// - Over the pane center → move (append) to that pane.
#[must_use]
pub(crate) fn classify_drop(
    spec: &DockSpec,
    origin: (f32, f32),
    tab_count_per_pane: impl Fn(astra_widgets::PaneId) -> usize,
    x: f32,
    y: f32,
) -> Option<DropIntent> {
    use astra_widgets::SplitAxis;
    for p in &spec.panes {
        let px = origin.0 + p.rect.x;
        let py = origin.1 + p.rect.y;
        let (w, h) = (p.rect.width, p.rect.height);
        if x < px || x > px + w || y < py || y > py + h {
            continue;
        }
        // Over the tab-bar strip: reorder within the pane by horizontal position. The strip wins
        // over edge bands so dropping on a pane's own tab bar reorders rather than splitting.
        if (y - py) <= spec.tab_bar_height.max(1.0) {
            let lx = (x - px) / w.max(1.0);
            let count = tab_count_per_pane(p.id);
            let index = ((lx * count as f32).round() as usize).min(count);
            return Some(DropIntent::Move { pane: p.id, index });
        }
        let lx = (x - px) / w.max(1.0);
        let ly = (y - py) / h.max(1.0);
        // Edge bands: pick the nearest edge if within the band.
        let left = lx <= EDGE_BAND;
        let right = lx >= 1.0 - EDGE_BAND;
        let top = ly <= EDGE_BAND;
        let bottom = ly >= 1.0 - EDGE_BAND;
        // Prefer the horizontal edges (left/right) over vertical when both apply near a corner.
        if left || right {
            return Some(DropIntent::Split {
                pane: p.id,
                axis: SplitAxis::Horizontal,
            });
        }
        if top || bottom {
            return Some(DropIntent::Split {
                pane: p.id,
                axis: SplitAxis::Vertical,
            });
        }
        // Center: move/append.
        let count = tab_count_per_pane(p.id);
        return Some(DropIntent::Move {
            pane: p.id,
            index: count,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_widgets::{DockPaneRect, PaneId, SplitAxis};

    fn two_pane_spec() -> DockSpec {
        DockSpec {
            panes: vec![
                DockPaneRect {
                    id: PaneId(1),
                    rect: PaneRect {
                        x: 0.0,
                        y: 0.0,
                        width: 200.0,
                        height: 200.0,
                    },
                },
                DockPaneRect {
                    id: PaneId(2),
                    rect: PaneRect {
                        x: 200.0,
                        y: 0.0,
                        width: 200.0,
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
    fn drop_on_tab_bar_is_a_reorder() {
        let spec = two_pane_spec();
        let intent = classify_drop(&spec, (0.0, 0.0), |_| 3, 10.0, 10.0);
        assert!(matches!(
            intent,
            Some(DropIntent::Move {
                pane: PaneId(1),
                ..
            })
        ));
    }

    #[test]
    fn drop_on_right_edge_splits_horizontal() {
        let spec = two_pane_spec();
        // Far-right of pane 2, below the tab bar.
        let intent = classify_drop(&spec, (0.0, 0.0), |_| 1, 395.0, 120.0);
        assert_eq!(
            intent,
            Some(DropIntent::Split {
                pane: PaneId(2),
                axis: SplitAxis::Horizontal,
            })
        );
    }

    #[test]
    fn drop_on_center_moves_to_pane() {
        let spec = two_pane_spec();
        let intent = classify_drop(&spec, (0.0, 0.0), |_| 2, 100.0, 100.0);
        assert_eq!(
            intent,
            Some(DropIntent::Move {
                pane: PaneId(1),
                index: 2
            })
        );
    }

    #[test]
    fn pane_rect_splits_into_tab_bar_and_content() {
        let (bar, content) = split_pane_rect(Rect::new(10.0, 20.0, 100.0, 200.0), 28.0);
        assert_eq!(bar, Rect::new(10.0, 20.0, 100.0, 28.0));
        assert_eq!(content, Rect::new(10.0, 48.0, 100.0, 172.0));
    }

    #[test]
    fn vertical_boundary_handle_centers_on_the_line() {
        let boundary = DockBoundary {
            first: astra_widgets::PaneId(1),
            second: astra_widgets::PaneId(2),
            axis: BoundaryAxis::Vertical,
            ratio: 0.5,
            combined: PaneRect {
                x: 0.0,
                y: 0.0,
                width: 200.0,
                height: 100.0,
            },
        };
        let r = divider_handle_rect(&boundary, (0.0, 0.0), 1.0, 8.0);
        let center = r.x + r.width * 0.5;
        assert!((center - 100.0).abs() < 1e-3);
        assert_eq!(r.height, 100.0);
    }
}
