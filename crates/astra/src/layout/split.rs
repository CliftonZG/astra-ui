//! Pure two-pane split geometry: given a parent rect and a decoded [`SplitSpec`], compute the
//! leading/trailing pane rects, the drawn divider strip, and the oversized drag handle.
//!
//! The divider overlaps the boundary and the two panes sum to the full split extent, so the
//! overlay consumes no layout space. Horizontal splits mirror under RTL.

use astra_render::Rect;
use astra_widgets::{SplitOrientation, SplitSpec};

/// The four rectangles produced for one `SplitPane` node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SplitRects {
    pub leading: Rect,
    pub trailing: Rect,
    pub divider: Rect,
    pub handle: Rect,
}

/// Computes the clamped boundary position (logical px from the split's start edge) for `extent`.
///
/// Honors `[min_ratio, max_ratio]` and the per-pane minimum extents. When the two minima cannot
/// both fit, biases to an even split (constraints win over ratio).
#[must_use]
pub(crate) fn boundary_px(spec: &SplitSpec, extent: f32) -> f32 {
    let extent = extent.max(0.0);
    let ratio = spec.clamp_ratio(spec.ratio);
    let mut lo = spec.leading_min.clamp(0.0, extent);
    let mut hi = (extent - spec.trailing_min).clamp(0.0, extent);
    if lo > hi {
        // Both minima cannot fit: bias to an even split.
        let mid = extent * 0.5;
        lo = mid;
        hi = mid;
    }
    (ratio * extent).clamp(lo, hi)
}

/// Computes pane, divider, and handle rects for `parent` using `spec`.
///
/// `is_rtl` mirrors the boundary for `Horizontal` splits only; vertical splits ignore direction.
#[must_use]
pub(crate) fn split_rects(parent: Rect, spec: &SplitSpec, is_rtl: bool) -> SplitRects {
    let thickness = spec.thickness.max(0.0);
    let handle_w = spec.handle.max(thickness);
    match spec.orientation {
        SplitOrientation::Horizontal => {
            let extent = parent.width.max(0.0);
            let leading_px = boundary_px(spec, extent);
            let trailing_px = extent - leading_px;
            // The boundary pixel measured from the parent's left edge. In RTL the leading
            // (logical-start) pane sits on the right, so the boundary mirrors.
            let boundary_x = if is_rtl {
                parent.x + trailing_px
            } else {
                parent.x + leading_px
            };
            let (leading, trailing) = if is_rtl {
                (
                    Rect::new(boundary_x, parent.y, leading_px, parent.height),
                    Rect::new(parent.x, parent.y, trailing_px, parent.height),
                )
            } else {
                (
                    Rect::new(parent.x, parent.y, leading_px, parent.height),
                    Rect::new(boundary_x, parent.y, trailing_px, parent.height),
                )
            };
            let divider = Rect::new(
                boundary_x - thickness * 0.5,
                parent.y,
                thickness,
                parent.height,
            );
            let handle = Rect::new(
                boundary_x - handle_w * 0.5,
                parent.y,
                handle_w,
                parent.height,
            );
            SplitRects {
                leading,
                trailing,
                divider,
                handle,
            }
        }
        SplitOrientation::Vertical => {
            let extent = parent.height.max(0.0);
            let leading_px = boundary_px(spec, extent);
            let boundary_y = parent.y + leading_px;
            let leading = Rect::new(parent.x, parent.y, parent.width, leading_px);
            let trailing = Rect::new(parent.x, boundary_y, parent.width, extent - leading_px);
            let divider = Rect::new(
                parent.x,
                boundary_y - thickness * 0.5,
                parent.width,
                thickness,
            );
            let handle = Rect::new(
                parent.x,
                boundary_y - handle_w * 0.5,
                parent.width,
                handle_w,
            );
            SplitRects {
                leading,
                trailing,
                divider,
                handle,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(orientation: SplitOrientation, ratio: f32) -> SplitSpec {
        SplitSpec {
            orientation,
            ratio,
            min_ratio: 0.0,
            max_ratio: 1.0,
            collapsed: false,
            thickness: 1.0,
            handle: 8.0,
            leading_min: 0.0,
            trailing_min: 0.0,
            keyboard_step: 0.02,
        }
    }

    #[test]
    fn panes_sum_to_full_extent_horizontal() {
        let parent = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let r = split_rects(parent, &spec(SplitOrientation::Horizontal, 0.3), false);
        assert!((r.leading.width + r.trailing.width - 1000.0).abs() < 1e-3);
        assert!((r.leading.width - 300.0).abs() < 1e-3);
        assert_eq!(r.leading.height, 600.0);
    }

    #[test]
    fn handle_is_wider_than_divider_and_overlaps_boundary() {
        let parent = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let r = split_rects(parent, &spec(SplitOrientation::Horizontal, 0.5), false);
        assert!(r.handle.width > r.divider.width);
        // Both centered on the same boundary.
        let hc = r.handle.x + r.handle.width * 0.5;
        let dc = r.divider.x + r.divider.width * 0.5;
        assert!((hc - dc).abs() < 1e-3);
        assert!((dc - 500.0).abs() < 1e-3);
    }

    #[test]
    fn rtl_mirrors_horizontal_boundary() {
        let parent = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let r = split_rects(parent, &spec(SplitOrientation::Horizontal, 0.3), true);
        // Leading pane (logical start) is on the right under RTL.
        assert!((r.leading.x - 700.0).abs() < 1e-3);
        assert!((r.leading.width - 300.0).abs() < 1e-3);
        assert!((r.trailing.x - 0.0).abs() < 1e-3);
        assert!((r.trailing.width - 700.0).abs() < 1e-3);
    }

    #[test]
    fn min_extents_clamp_boundary() {
        let parent = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let mut s = spec(SplitOrientation::Horizontal, 0.05);
        s.leading_min = 200.0;
        s.trailing_min = 100.0;
        let r = split_rects(parent, &s, false);
        assert!(
            (r.leading.width - 200.0).abs() < 1e-3,
            "clamped up to leading_min"
        );

        s.ratio = 0.99;
        let r = split_rects(parent, &s, false);
        assert!(
            (r.leading.width - 900.0).abs() < 1e-3,
            "clamped down to extent - trailing_min"
        );
    }

    #[test]
    fn impossible_minima_bias_to_even_split() {
        let parent = Rect::new(0.0, 0.0, 400.0, 600.0);
        let mut s = spec(SplitOrientation::Horizontal, 0.2);
        s.leading_min = 300.0;
        s.trailing_min = 300.0;
        let r = split_rects(parent, &s, false);
        assert!((r.leading.width - 200.0).abs() < 1e-3);
    }

    #[test]
    fn vertical_split_ignores_rtl() {
        let parent = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let ltr = split_rects(parent, &spec(SplitOrientation::Vertical, 0.25), false);
        let rtl = split_rects(parent, &spec(SplitOrientation::Vertical, 0.25), true);
        assert_eq!(ltr, rtl);
        assert!((ltr.leading.height - 200.0).abs() < 1e-3);
    }
}
