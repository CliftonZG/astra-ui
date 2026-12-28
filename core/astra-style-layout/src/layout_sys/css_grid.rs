#![forbid(unsafe_code)]
//! CSS Grid track sizing (`px`, `fr`, `minmax`, `auto`) and `auto-fit` column calculation.

use serde::{Deserialize, Serialize};

/// A single CSS Grid track sizing definition.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GridTrack {
    /// Fixed track size in logical pixels.
    Px(f32),
    /// Flexible fraction of remaining space after fixed and clamped tracks.
    Fr(f32),
    /// Clamped track with a minimum and maximum size in logical pixels.
    MinMax(f32, f32),
    /// Automatic track that shares leftover space when no `Fr` tracks are present.
    Auto,
}

fn sanitize_non_neg(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Expands `MinMax` tracks evenly up to their upper bounds using available remaining space.
fn expand_minmax_tracks(sizes: &mut [f32], max_limits: &[Option<f32>], remaining: &mut f32) {
    while *remaining > 1e-6 {
        let growable = sizes
            .iter()
            .zip(max_limits.iter())
            .filter(|(&sz, limit)| limit.is_some_and(|hi| sz + 1e-6 < hi))
            .count();
        if growable == 0 {
            break;
        }
        let share = *remaining / growable as f32;
        let mut consumed = 0.0_f32;
        for (sz, limit) in sizes.iter_mut().zip(max_limits.iter()) {
            if let Some(hi) = *limit {
                if *sz + 1e-6 < hi {
                    let delta = share.min(hi - *sz);
                    *sz += delta;
                    consumed += delta;
                }
            }
        }
        if consumed <= 1e-6 {
            break;
        }
        *remaining = (*remaining - consumed).max(0.0);
    }
}

/// Resolves CSS Grid track sizes in logical pixels for a container of `available` extent.
///
/// Fixed `Px` tracks receive their exact non-negative size, `MinMax` tracks start at their
/// minimum and grow up to their maximum, and remaining free space is distributed proportionally
/// across `Fr` tracks (or evenly across `Auto` tracks when no positive `Fr` tracks exist).
#[must_use]
pub fn resolve_grid_tracks(available: f32, gap: f32, tracks: &[GridTrack]) -> Vec<f32> {
    if tracks.is_empty() {
        return Vec::new();
    }

    let avail = sanitize_non_neg(available);
    let gap = sanitize_non_neg(gap);
    let total_gap = gap * tracks.len().saturating_sub(1) as f32;
    let usable = (avail - total_gap).max(0.0);

    let mut sizes = vec![0.0_f32; tracks.len()];
    let mut max_limits = vec![None; tracks.len()];
    let mut total_fr = 0.0_f32;
    let mut auto_count = 0_usize;

    for (i, track) in tracks.iter().enumerate() {
        match *track {
            GridTrack::Px(px) => sizes[i] = sanitize_non_neg(px),
            GridTrack::MinMax(min, max) => {
                let lo = sanitize_non_neg(min);
                let hi = sanitize_non_neg(max).max(lo);
                sizes[i] = lo;
                max_limits[i] = Some(hi);
            }
            GridTrack::Fr(weight) => total_fr += sanitize_non_neg(weight),
            GridTrack::Auto => auto_count += 1,
        }
    }

    let base_sum: f32 = sizes.iter().sum();
    let mut remaining = (usable - base_sum).max(0.0);

    expand_minmax_tracks(&mut sizes, &max_limits, &mut remaining);

    if total_fr > 0.0 && remaining > 0.0 {
        for (i, track) in tracks.iter().enumerate() {
            if let GridTrack::Fr(weight) = *track {
                sizes[i] = remaining * (sanitize_non_neg(weight) / total_fr);
            }
        }
    } else if auto_count > 0 && remaining > 0.0 {
        let share = remaining / auto_count as f32;
        for (i, track) in tracks.iter().enumerate() {
            if matches!(track, GridTrack::Auto) {
                sizes[i] = share;
            }
        }
    }

    sizes
}

/// Computes the column count for CSS `repeat(auto-fit, minmax(min_col_width, 1fr))`.
///
/// Always returns at least `1` even for narrow, zero, or negative inputs.
#[must_use]
pub fn auto_fit_columns(available: f32, min_col_width: f32, gap: f32) -> usize {
    let avail = sanitize_non_neg(available);
    let min_w = sanitize_non_neg(min_col_width);
    let gap = sanitize_non_neg(gap);

    if min_w <= 0.0 || avail <= 0.0 {
        return 1;
    }

    let cols = ((avail + gap) / (min_w + gap)).floor();
    if !cols.is_finite() || cols < 1.0 {
        1
    } else {
        cols as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr_distribution_splits_remaining_space_proportionally() {
        let tracks = [GridTrack::Px(100.0), GridTrack::Fr(1.0), GridTrack::Fr(2.0)];
        // usable = 420 - 2 * 10 = 400; remaining after 100px = 300 -> 100, 200
        let resolved = resolve_grid_tracks(420.0, 10.0, &tracks);
        assert_eq!(resolved.len(), 3);
        assert!((resolved[0] - 100.0).abs() < 1e-4);
        assert!((resolved[1] - 100.0).abs() < 1e-4);
        assert!((resolved[2] - 200.0).abs() < 1e-4);
    }

    #[test]
    fn minmax_clamps_between_min_and_max() {
        let tracks = [GridTrack::MinMax(100.0, 200.0), GridTrack::MinMax(100.0, 200.0)];

        // Under-constrained: stays at min
        let tight = resolve_grid_tracks(150.0, 0.0, &tracks);
        assert_eq!(tight, vec![100.0, 100.0]);

        // Mid-constrained: expands evenly between min and max
        let mid = resolve_grid_tracks(300.0, 0.0, &tracks);
        assert!((mid[0] - 150.0).abs() < 1e-4);
        assert!((mid[1] - 150.0).abs() < 1e-4);

        // Over-constrained: caps at max, excess goes to Fr
        let mixed = [GridTrack::MinMax(100.0, 200.0), GridTrack::Fr(1.0)];
        let wide = resolve_grid_tracks(500.0, 0.0, &mixed);
        assert!((wide[0] - 200.0).abs() < 1e-4);
        assert!((wide[1] - 300.0).abs() < 1e-4);
    }

    #[test]
    fn zero_and_negative_inputs_are_safe() {
        assert!(resolve_grid_tracks(500.0, 10.0, &[]).is_empty());

        let tracks = [
            GridTrack::Px(-40.0),
            GridTrack::Fr(-2.0),
            GridTrack::MinMax(-10.0, -5.0),
            GridTrack::Fr(1.0),
        ];
        let resolved = resolve_grid_tracks(-200.0, -8.0, &tracks);
        assert_eq!(resolved, vec![0.0, 0.0, 0.0, 0.0]);

        let nan_resolved = resolve_grid_tracks(f32::NAN, f32::INFINITY, &tracks);
        assert!(nan_resolved.iter().all(|v| v.is_finite() && *v >= 0.0));
    }

    #[test]
    fn auto_fit_columns_computes_fitting_track_count() {
        assert_eq!(auto_fit_columns(640.0, 150.0, 12.0), 4);
        assert_eq!(auto_fit_columns(300.0, 100.0, 0.0), 3);
        assert_eq!(auto_fit_columns(50.0, 100.0, 10.0), 1);
        assert_eq!(auto_fit_columns(-100.0, 100.0, 10.0), 1);
        assert_eq!(auto_fit_columns(500.0, 0.0, 10.0), 1);
    }

    #[test]
    fn auto_tracks_share_leftover_space_without_fr() {
        let tracks = [GridTrack::Px(100.0), GridTrack::Auto, GridTrack::Auto];
        let resolved = resolve_grid_tracks(320.0, 10.0, &tracks);
        // usable = 320 - 20 = 300; remaining after 100 = 200 -> 100 each
        assert!((resolved[0] - 100.0).abs() < 1e-4);
        assert!((resolved[1] - 100.0).abs() < 1e-4);
        assert!((resolved[2] - 100.0).abs() < 1e-4);
    }
}
