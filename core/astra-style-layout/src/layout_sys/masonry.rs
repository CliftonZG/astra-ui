//! Shortest-column masonry / waterfall grid layout solver.

/// Computed placement rectangle for a single masonry item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasonryRect {
    pub index: usize,
    pub column: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Solves a masonry layout placing each item into the currently shortest column.
#[must_use]
pub fn solve_masonry(
    item_heights: &[f32],
    container_width: f32,
    columns: usize,
    gutter: f32,
) -> (Vec<MasonryRect>, f32) {
    let cols = columns.max(1);
    let gap = gutter.max(0.0);
    let total_gap = gap * cols.saturating_sub(1) as f32;
    let col_width = ((container_width - total_gap) / cols as f32).max(0.0);
    let mut col_y = vec![0.0f32; cols];
    let mut out = Vec::with_capacity(item_heights.len());

    for (index, &raw_h) in item_heights.iter().enumerate() {
        let h = raw_h.max(0.0);
        let (col, &y) = col_y
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .unwrap_or((0, &0.0));
        let x = col as f32 * (col_width + gap);
        out.push(MasonryRect {
            index,
            column: col,
            x,
            y,
            width: col_width,
            height: h,
        });
        col_y[col] = y + h + gap;
    }

    let total_height = col_y
        .into_iter()
        .fold(0.0f32, f32::max)
        .sub_sat_zero(if item_heights.is_empty() { 0.0 } else { gap });
    (out, total_height)
}

trait SubSatZero {
    fn sub_sat_zero(self, rhs: f32) -> f32;
}

impl SubSatZero for f32 {
    fn sub_sat_zero(self, rhs: f32) -> f32 {
        (self - rhs).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_items_in_shortest_column_and_computes_height() {
        let (rects, total_h) = solve_masonry(&[100.0, 50.0, 60.0], 210.0, 2, 10.0);
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[0].column, 0);
        assert_eq!(rects[1].column, 1);
        assert_eq!(rects[2].column, 1);
        assert_eq!(rects[2].y, 60.0);
        assert_eq!(total_h, 120.0);
    }
}
