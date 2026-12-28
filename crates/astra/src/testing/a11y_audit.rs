//! Automated WCAG 2.2 accessibility audit helpers for [`SceneSnapshot`].

use astra_platform::{SemanticsNode, SemanticsRole};

use super::SceneSnapshot;

/// Single accessibility issue detected on a rendered [`SceneSnapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct A11yViolation {
    pub node_id: u64,
    pub role: SemanticsRole,
    pub code: &'static str,
    pub message: String,
}

fn is_interactive(role: SemanticsRole) -> bool {
    matches!(
        role,
        SemanticsRole::Button
            | SemanticsRole::Checkbox
            | SemanticsRole::Switch
            | SemanticsRole::Slider
            | SemanticsRole::TextField
    )
}

fn audit_node(node: &SemanticsNode, min_target_px: f32, out: &mut Vec<A11yViolation>) {
    if is_interactive(node.role) {
        if node.label.trim().is_empty() {
            out.push(A11yViolation {
                node_id: node.id,
                role: node.role,
                code: "missing_label",
                message: format!("Interactive {:?} node {} has an empty accessible label", node.role, node.id),
            });
        }
        if let Some([_, _, bw, bh]) = node.bounds {
            let (w, h) = (bw as f32, bh as f32);
            if w > 0.0 && h > 0.0 && (w < min_target_px || h < min_target_px) {
            out.push(A11yViolation {
                node_id: node.id,
                role: node.role,
                code: "target_too_small",
                message: format!(
                    "Interactive {:?} node {} ({w:.1}x{h:.1}px) is below WCAG 2.2 minimum {min_target_px:.1}x{min_target_px:.1}px",
                    node.role, node.id
                ),
            });
            }
        }
    }
}

impl SceneSnapshot {
    /// Audits all semantic nodes for missing interactive labels and WCAG 2.2 SC 2.5.8
    /// minimum target size (`24.0 × 24.0` logical pixels).
    #[must_use]
    pub fn a11y_violations(&self) -> Vec<A11yViolation> {
        self.a11y_violations_with_min_target(24.0)
    }

    /// Audits semantic nodes using a custom minimum interactive target size.
    #[must_use]
    pub fn a11y_violations_with_min_target(&self, min_target_px: f32) -> Vec<A11yViolation> {
        let mut out = Vec::new();
        for node in &self.semantics {
            audit_node(node, min_target_px, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::testing::TestScene;

    #[test]
    fn a11y_audit_flags_missing_label_and_tiny_target() {
        let mut scene = TestScene::new(Constraints {
            max_width: 320.0,
            max_height: 120.0,
        });
        let snap = scene.render(
            VStack::new(8.0)
                .push(button("Save").size(80.0, 32.0))
                .push(button("").size(16.0, 16.0)),
        );
        let violations = snap.a11y_violations();
        assert!(
            violations.iter().any(|v| v.code == "missing_label"),
            "expected missing_label violation, got {violations:?}"
        );
        assert!(
            violations.iter().any(|v| v.code == "target_too_small"),
            "expected target_too_small violation, got {violations:?}"
        );
    }
}
