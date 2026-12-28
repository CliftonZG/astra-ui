use astra_render::Rect;
use astra_style_layout::Constraints;
use astra_widgets::{View, ViewId, ViewModifier, ViewNode};
use std::f32::consts::{FRAC_PI_2, TAU};

pub trait CustomLayout {
    /// Computes the container's ideal `(width, height)` for `subview_sizes` within `proposal`.
    fn size_that_fits(&self, proposal: Constraints, subview_sizes: &[(f32, f32)]) -> (f32, f32);

    /// Computes top-left `(x, y)` coordinates within `bounds` for each subview in `subview_sizes`.
    fn place_subviews(&self, bounds: Rect, subview_sizes: &[(f32, f32)]) -> Vec<(f32, f32)>;
}

/// Built-in [`CustomLayout`] that arranges subviews evenly around a circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialLayout {
    /// Explicit orbit radius in logical pixels; when `None`, derived automatically from bounds.
    pub radius: Option<f32>,
    /// Starting angle in radians (defaults to `-FRAC_PI_2`, i.e. 12 o'clock).
    pub start_angle_rad: f32,
}

impl Default for RadialLayout {
    fn default() -> Self {
        Self {
            radius: None,
            start_angle_rad: -FRAC_PI_2,
        }
    }
}

impl CustomLayout for RadialLayout {
    fn size_that_fits(&self, proposal: Constraints, subview_sizes: &[(f32, f32)]) -> (f32, f32) {
        if subview_sizes.is_empty() {
            return (0.0, 0.0);
        }
        let max_w = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(w, _)| acc.max(w.max(0.0)));
        let max_h = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(_, h)| acc.max(h.max(0.0)));
        let avail_w = proposal.max_width.max(0.0);
        let avail_h = proposal.max_height.max(0.0);

        if let Some(r) = self.radius {
            let r = r.max(0.0);
            let w = (2.0 * r + max_w).min(avail_w);
            let h = (2.0 * r + max_h).min(avail_h);
            (w, h)
        } else {
            let side = avail_w.min(avail_h);
            (side, side)
        }
    }

    fn place_subviews(&self, bounds: Rect, subview_sizes: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let count = subview_sizes.len();
        if count == 0 {
            return Vec::new();
        }
        let cx = bounds.x + bounds.width * 0.5;
        let cy = bounds.y + bounds.height * 0.5;
        let max_half_w = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(w, _)| acc.max(w.max(0.0) * 0.5));
        let max_half_h = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(_, h)| acc.max(h.max(0.0) * 0.5));

        let radius = self.radius.map_or_else(
            || {
                (bounds.width * 0.5 - max_half_w)
                    .min(bounds.height * 0.5 - max_half_h)
                    .max(0.0)
            },
            |r| r.max(0.0),
        );

        let step = TAU / (count as f32);
        subview_sizes
            .iter()
            .enumerate()
            .map(|(i, &(w, h))| {
                let angle = self.start_angle_rad + (i as f32) * step;
                let item_cx = cx + radius * angle.cos();
                let item_cy = cy + radius * angle.sin();
                (item_cx - w.max(0.0) * 0.5, item_cy - h.max(0.0) * 0.5)
            })
            .collect()
    }
}

/// Built-in [`CustomLayout`] that packs variable-height subviews into the shortest column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasonryLayout {
    /// Number of vertical columns (clamped to at least `1`).
    pub columns: usize,
    /// Horizontal and vertical gap between tiles in logical pixels.
    pub spacing: f32,
}

impl Default for MasonryLayout {
    fn default() -> Self {
        Self {
            columns: 2,
            spacing: 8.0,
        }
    }
}

impl MasonryLayout {
    fn compute_layout(
        &self,
        origin_x: f32,
        origin_y: f32,
        avail_width: f32,
        subview_sizes: &[(f32, f32)],
    ) -> (Vec<(f32, f32)>, f32) {
        if subview_sizes.is_empty() {
            return (Vec::new(), 0.0);
        }
        let cols = self.columns.max(1);
        let gap = self.spacing.max(0.0);
        let col_w = ((avail_width.max(0.0) - gap * ((cols - 1) as f32)) / (cols as f32)).max(0.0);

        let mut col_heights = vec![0.0_f32; cols];
        let mut col_counts = vec![0_usize; cols];
        let mut positions = Vec::with_capacity(subview_sizes.len());

        for &(_, raw_h) in subview_sizes {
            let h = raw_h.max(0.0);
            let mut best_col = 0;
            let mut best_h = col_heights[0];
            for (c, &ch) in col_heights.iter().enumerate().skip(1) {
                if ch < best_h {
                    best_h = ch;
                    best_col = c;
                }
            }
            let y_offset = if col_counts[best_col] == 0 {
                0.0
            } else {
                col_heights[best_col] + gap
            };
            let x = origin_x + (best_col as f32) * (col_w + gap);
            let y = origin_y + y_offset;
            positions.push((x, y));

            col_heights[best_col] = y_offset + h;
            col_counts[best_col] += 1;
        }

        let total_height = col_heights.into_iter().fold(0.0_f32, f32::max);
        (positions, total_height)
    }
}

impl CustomLayout for MasonryLayout {
    fn size_that_fits(&self, proposal: Constraints, subview_sizes: &[(f32, f32)]) -> (f32, f32) {
        if subview_sizes.is_empty() {
            return (0.0, 0.0);
        }
        let avail_w = proposal.max_width.max(0.0);
        let (_, total_h) = self.compute_layout(0.0, 0.0, avail_w, subview_sizes);
        (avail_w, total_h)
    }

    fn place_subviews(&self, bounds: Rect, subview_sizes: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let (positions, _) =
            self.compute_layout(bounds.x, bounds.y, bounds.width, subview_sizes);
        positions
    }
}

// ---------------------------------------------------------------------------
// 5. container_relative_frame
// ---------------------------------------------------------------------------

struct RelativeFrameView {
    child: ViewNode,
    width: Option<f32>,
    height: Option<f32>,
}

fn renumber_node(node: &mut ViewNode, next_id: &mut u64) {
    node.id = ViewId(*next_id);
    *next_id += 1;
    for child in &mut node.children {
        renumber_node(child, next_id);
    }
}

impl View for RelativeFrameView {
    fn into_node(mut self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        renumber_node(&mut self.child, next_id);
        ViewNode {
            id,
            kind: "Container".into(),
            label: None,
            spacing: 0.0,
            modifiers: ViewModifier {
                width: self.width,
                height: self.height,
                ..ViewModifier::default()
            },
            children: vec![self.child],
        }
    }
}

/// SwiftUI `.containerRelativeFrame`: sizes `child` to optional fractions of `container_size`
/// `(width, height)`. Negative dimensions or fractions are clamped to `0.0`.
#[must_use]
pub fn container_relative_frame(
    container_size: (f32, f32),
    width_fraction: Option<f32>,
    height_fraction: Option<f32>,
    child: impl View + 'static,
) -> impl View {
    let mut temp_id = 1;
    let child_node = child.into_node(&mut temp_id);
    let width = width_fraction.map(|f| container_size.0.max(0.0) * f.max(0.0));
    let height = height_fraction.map(|f| container_size.1.max(0.0) * f.max(0.0));
    RelativeFrameView {
        child: child_node,
        width,
        height,
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

