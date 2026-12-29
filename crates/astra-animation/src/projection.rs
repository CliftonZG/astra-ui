//! Gesture-to-spring velocity projection (Apple/Flutter fluid-interface formula).

/// Projects a resting position from an initial release velocity using an exponential decay factor
/// (`deceleration_rate` ~ `0.998` for standard scrolling, `0.990` for snappy sheets).
#[must_use]
pub fn project_endpoint(initial_velocity: f32, deceleration_rate: f32) -> f32 {
    let rate = deceleration_rate.clamp(0.001, 0.9999);
    (initial_velocity / 1000.0) * rate / (1.0 - rate)
}

/// Picks the closest target offset using [`project_endpoint`], keeping gesture momentum natural.
#[must_use]
pub fn projected_nearest_target(
    current: f32,
    velocity: f32,
    targets: &[f32],
    deceleration_rate: f32,
) -> Option<f32> {
    if targets.is_empty() {
        return None;
    }
    let projected = current + project_endpoint(velocity, deceleration_rate);
    targets
        .iter()
        .copied()
        .min_by(|a, b| (a - projected).abs().total_cmp(&(b - projected).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_velocity_projects_further_than_low_velocity() {
        assert!(project_endpoint(1200.0, 0.99) > project_endpoint(200.0, 0.99));
        let targets = [0.0, 200.0, 400.0];
        assert_eq!(projected_nearest_target(40.0, 2500.0, &targets, 0.99), Some(200.0));
    }
}
