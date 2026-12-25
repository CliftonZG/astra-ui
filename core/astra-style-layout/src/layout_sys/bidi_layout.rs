//! Direction-aware logical edges and horizontal RTL rect mirroring.

use crate::layout::LayoutRect;
use crate::tokens::Edges;
use serde::{Deserialize, Serialize};

/// Padding/margin specified in logical flow coordinates (`start` / `end`) rather than physical
/// `left` / `right`, resolving automatically for LTR and RTL layouts.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LogicalEdges {
    pub start: f32,
    pub end: f32,
    pub top: f32,
    pub bottom: f32,
}

impl LogicalEdges {
    #[must_use]
    pub const fn new(start: f32, top: f32, end: f32, bottom: f32) -> Self {
        Self {
            start,
            end,
            top,
            bottom,
        }
    }

    #[must_use]
    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self {
            start: horizontal,
            end: horizontal,
            top: vertical,
            bottom: vertical,
        }
    }

    /// Resolves logical edges into physical [`Edges`] for the given direction.
    #[must_use]
    pub const fn resolve(self, is_rtl: bool) -> Edges {
        if is_rtl {
            Edges {
                left: self.end,
                right: self.start,
                top: self.top,
                bottom: self.bottom,
            }
        } else {
            Edges {
                left: self.start,
                right: self.end,
                top: self.top,
                bottom: self.bottom,
            }
        }
    }
}

/// Mirrors `rect` horizontally inside a parent container spanning `[0, container_width]`.
#[must_use]
pub fn mirror_rect_x(rect: LayoutRect, container_width: f32) -> LayoutRect {
    LayoutRect {
        x: container_width - rect.x - rect.width,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_edges_swap_start_and_end_in_rtl() {
        let logical = LogicalEdges::new(16.0, 4.0, 8.0, 12.0);
        let ltr = logical.resolve(false);
        assert_eq!(
            (ltr.left, ltr.right, ltr.top, ltr.bottom),
            (16.0, 8.0, 4.0, 12.0)
        );

        let rtl = logical.resolve(true);
        assert_eq!(
            (rtl.left, rtl.right, rtl.top, rtl.bottom),
            (8.0, 16.0, 4.0, 12.0)
        );
    }

    #[test]
    fn mirror_rect_x_flips_within_container() {
        let r = LayoutRect {
            x: 20.0,
            y: 10.0,
            width: 80.0,
            height: 30.0,
        };
        let m = mirror_rect_x(r, 400.0);
        assert_eq!(
            m,
            LayoutRect {
                x: 300.0,
                y: 10.0,
                width: 80.0,
                height: 30.0
            }
        );
    }
}
