//! Snap-carousel and bottom-sheet paging detent solver with velocity projection.

/// Selects the nearest snap detent given the current offset, release velocity,
/// and deceleration rate (higher decelerates faster).
#[must_use]
pub fn resolve_snap_detent(
    offset: f32,
    velocity: f32,
    detents: &[f32],
    deceleration: f32,
) -> Option<f32> {
    if detents.is_empty() {
        return None;
    }
    let decel = deceleration.max(0.001);
    let projected = offset + velocity * (1.0 / (decel * 1000.0)).min(0.45);
    detents
        .iter()
        .copied()
        .min_by(|a, b| (a - projected).abs().total_cmp(&(b - projected).abs()))
}

/// Computes evenly spaced page snap offsets for `page_count` pages of size `page_extent`.
#[must_use]
pub fn page_detents(page_count: usize, page_extent: f32) -> Vec<f32> {
    let step = page_extent.max(0.0);
    (0..page_count).map(|i| i as f32 * step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flick_velocity_advances_to_next_page_detent() {
        let detents = page_detents(4, 300.0);
        assert_eq!(resolve_snap_detent(120.0, 0.0, &detents, 0.003), Some(0.0));
        assert_eq!(
            resolve_snap_detent(120.0, 600.0, &detents, 0.003),
            Some(300.0)
        );
    }
}
