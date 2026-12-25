//! Loading placeholders inspired by Freya's `skeleton`.

use crate::view::{View, ViewId, ViewModifier, ViewNode};

/// Skeleton animation style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkeletonAnimation {
    /// Whole block breathes between dim and full opacity.
    #[default]
    Pulse,
    /// A highlight band sweeps left to right.
    Shimmer,
}

impl SkeletonAnimation {
    const fn name(self) -> &'static str {
        match self {
            Self::Pulse => "pulse",
            Self::Shimmer => "shimmer",
        }
    }
}

/// Fixed-size placeholder block shown while content loads.
#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub animation: SkeletonAnimation,
    pub modifiers: ViewModifier,
}

impl Skeleton {
    #[must_use]
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width: width.max(1.0),
            height: height.max(1.0),
            radius: 6.0,
            animation: SkeletonAnimation::default(),
            modifiers: ViewModifier {
                width: Some(width.max(1.0)),
                height: Some(height.max(1.0)),
                ..ViewModifier::default()
            },
        }
    }

    #[must_use]
    pub fn animation(mut self, animation: SkeletonAnimation) -> Self {
        self.animation = animation;
        self
    }

    /// Pulse opacity at `t_secs` for a cycle of `period_secs`, ranging `0.4..=1.0`.
    #[must_use]
    pub fn pulse_alpha(t_secs: f32, period_secs: f32) -> f32 {
        let phase = (t_secs / period_secs.max(0.05)) * std::f32::consts::TAU;
        0.7 + 0.3 * phase.cos()
    }

    /// Shimmer band position at `t_secs` as a `0.0..1.0` fraction of the block width.
    #[must_use]
    pub fn shimmer_offset(t_secs: f32, period_secs: f32) -> f32 {
        (t_secs / period_secs.max(0.05)).rem_euclid(1.0)
    }
}

impl View for Skeleton {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "Skeleton".into(),
            label: Some(self.animation.name().into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skeleton_node_and_animation_phases() {
        let mut id = 1;
        let node = Skeleton::new(120.0, 16.0)
            .animation(SkeletonAnimation::Shimmer)
            .into_node(&mut id);
        assert_eq!(
            (node.kind.as_str(), node.label.as_deref()),
            ("Skeleton", Some("shimmer"))
        );
        assert_eq!(
            (node.modifiers.width, node.modifiers.height),
            (Some(120.0), Some(16.0))
        );

        assert!((Skeleton::pulse_alpha(0.0, 2.0) - 1.0).abs() < 1e-5);
        assert!((Skeleton::pulse_alpha(1.0, 2.0) - 0.4).abs() < 1e-5);
        assert!((Skeleton::shimmer_offset(2.5, 2.0) - 0.25).abs() < 1e-5);
    }
}
