//! Browser-use-style semantic snapshot model, compact text formatter, and structural UI audit.
//!
//! Lets AI agents inspect available elements, states, bounds, and valid actions directly as
//! ~1 KB of structured text with stable `[eN]` refs — reserving PNG screenshots for visual QA.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Rich semantic element exposed in [`crate::AutomationResponse::Snapshot`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotElement {
    /// Short stable handle scoped to the current snapshot (e.g. `"e1"`, `"e2"`).
    pub ref_id: String,
    /// Underlying Astra node identifier.
    pub id: u64,
    /// Accessible role (e.g. `"button"`, `"textbox"`, `"checkbox"`, `"heading"`).
    pub role: String,
    /// Visible or accessible label.
    pub label: String,
    /// Logical screen bounds `[x, y, width, height]`.
    pub bounds: [f32; 4],
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub checked: Option<bool>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub hovered: bool,
    #[serde(default)]
    pub clipped: bool,
    /// Actions supported directly on this element (e.g. `"click"`, `"hover"`, `"type"`, `"scroll"`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<String>,
}

/// Severity of an issue reported by [`audit_elements`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Error,
    Warn,
}

/// One structural or accessibility defect found without requiring a screenshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditIssue {
    pub severity: AuditSeverity,
    pub code: String,
    pub ref_id: String,
    pub id: u64,
    pub message: String,
    pub bounds: [f32; 4],
}

/// Formats `elements` as a compact ARIA-like text snapshot ideal for agent context windows.
#[must_use]
pub fn format_snapshot_text(
    title: &str,
    viewport: (f32, f32),
    elements: &[SnapshotElement],
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "window {:.0}x{:.0} \"{}\" ({} elements)",
        viewport.0,
        viewport.1,
        title,
        elements.len()
    );
    for el in elements {
        let _ = write!(out, "[{}] {}", el.ref_id, el.role);
        if !el.label.is_empty() {
            let trimmed = el.label.replace('\n', " ");
            let _ = write!(out, " \"{trimmed}\"");
        }
        let mut flags = Vec::new();
        if el.focused {
            flags.push("focused");
        }
        if el.selected {
            flags.push("selected");
        }
        if let Some(chk) = el.checked {
            flags.push(if chk { "checked" } else { "unchecked" });
        }
        if el.disabled {
            flags.push("disabled");
        }
        if el.hovered {
            flags.push("hovered");
        }
        if el.clipped {
            flags.push("clipped");
        }
        if !flags.is_empty() {
            let _ = write!(out, " [{}]", flags.join(", "));
        }
        let [x, y, w, h] = el.bounds;
        let _ = write!(out, " ({x:.0},{y:.0} {w:.0}x{h:.0})");
        if !el.actions.is_empty() {
            let _ = write!(out, " actions=[{}]", el.actions.join(","));
        }
        out.push('\n');
    }
    out
}

/// Runs automated structural layout and accessibility checks against `elements`.
#[must_use]
pub fn audit_elements(viewport: (f32, f32), elements: &[SnapshotElement]) -> Vec<AuditIssue> {
    let mut issues = Vec::new();
    let (vw, vh) = viewport;

    for el in elements {
        let [x, y, w, h] = el.bounds;
        if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() {
            issues.push(AuditIssue {
                severity: AuditSeverity::Error,
                code: "non_finite_bounds".into(),
                ref_id: el.ref_id.clone(),
                id: el.id,
                message: format!("{} has non-finite bounds", el.role),
                bounds: el.bounds,
            });
            continue;
        }
        let interactive = !el.actions.is_empty();
        if interactive && (w <= 0.0 || h <= 0.0) {
            issues.push(AuditIssue {
                severity: AuditSeverity::Error,
                code: "zero_size_interactive".into(),
                ref_id: el.ref_id.clone(),
                id: el.id,
                message: format!("interactive {} \"{}\" has zero area", el.role, el.label),
                bounds: el.bounds,
            });
        }
        if interactive && el.label.trim().is_empty() {
            issues.push(AuditIssue {
                severity: AuditSeverity::Warn,
                code: "unlabeled_interactive".into(),
                ref_id: el.ref_id.clone(),
                id: el.id,
                message: format!("interactive {} has no label or accessible name", el.role),
                bounds: el.bounds,
            });
        }
        if interactive && (x + w <= 0.0 || y + h <= 0.0 || x >= vw || y >= vh) {
            issues.push(AuditIssue {
                severity: AuditSeverity::Warn,
                code: "offscreen_interactive".into(),
                ref_id: el.ref_id.clone(),
                id: el.id,
                message: format!(
                    "interactive {} \"{}\" lies completely outside {vw:.0}x{vh:.0}",
                    el.role, el.label
                ),
                bounds: el.bounds,
            });
        } else if interactive && (x + w > vw + 1.0 || y + h > vh + 1.0) {
            issues.push(AuditIssue {
                severity: AuditSeverity::Warn,
                code: "clipped_by_viewport".into(),
                ref_id: el.ref_id.clone(),
                id: el.id,
                message: format!(
                    "interactive {} \"{}\" overflows {vw:.0}x{vh:.0} viewport",
                    el.role, el.label
                ),
                bounds: el.bounds,
            });
        }
    }

    // Detect overlapping interactive leaf controls (ignore huge container overlaps).
    let leaves: Vec<&SnapshotElement> = elements
        .iter()
        .filter(|e| {
            !e.actions.is_empty()
                && !matches!(e.role.as_str(), "scroll" | "group" | "region" | "window")
                && e.bounds[2] > 0.0
                && e.bounds[3] > 0.0
        })
        .collect();
    for i in 0..leaves.len() {
        for j in (i + 1)..leaves.len() {
            let (a, b) = (leaves[i], leaves[j]);
            if a.id == b.id {
                continue;
            }
            if rects_overlap_meaningfully(a.bounds, b.bounds) {
                issues.push(AuditIssue {
                    severity: AuditSeverity::Warn,
                    code: "overlapping_interactive".into(),
                    ref_id: a.ref_id.clone(),
                    id: a.id,
                    message: format!(
                        "{} \"{}\" overlaps {} \"{}\" ({})",
                        a.role, a.label, b.role, b.label, b.ref_id
                    ),
                    bounds: a.bounds,
                });
            }
        }
    }
    issues
}

fn rects_overlap_meaningfully(a: [f32; 4], b: [f32; 4]) -> bool {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    let ow = (x1 - x0).max(0.0);
    let oh = (y1 - y0).max(0.0);
    ow > 2.0 && oh > 2.0
}

/// One behavioral diff entry produced by comparing snapshots before and after an action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotChange {
    pub kind: String,
    pub role: String,
    pub detail: String,
}

/// Compact summary of what changed in the UI after executing an action.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SnapshotDiff {
    pub changed: bool,
    /// True when rendered draw commands changed even if no semantic node/label changed (e.g. canvas redraw).
    #[serde(default)]
    pub display_list_changed: bool,
    pub entries: Vec<SnapshotChange>,
}

/// Computes a concise behavioral diff between `before` and `after` snapshots.
#[must_use]
pub fn diff_snapshots(before: &[SnapshotElement], after: &[SnapshotElement]) -> SnapshotDiff {
    use std::collections::BTreeMap;
    let b_map: BTreeMap<u64, &SnapshotElement> = before.iter().map(|e| (e.id, e)).collect();
    let a_map: BTreeMap<u64, &SnapshotElement> = after.iter().map(|e| (e.id, e)).collect();
    let mut entries = Vec::new();

    for (&id, a) in &a_map {
        match b_map.get(&id) {
            None => entries.push(SnapshotChange {
                kind: "added".into(),
                role: a.role.clone(),
                detail: format!("[{}] {} \"{}\"", a.ref_id, a.role, a.label),
            }),
            Some(b) => {
                let mut diffs = Vec::new();
                if b.label != a.label {
                    diffs.push(format!("label: \"{}\" -> \"{}\"", b.label, a.label));
                }
                if b.focused != a.focused {
                    diffs.push(format!("focused: {} -> {}", b.focused, a.focused));
                }
                if b.selected != a.selected {
                    diffs.push(format!("selected: {} -> {}", b.selected, a.selected));
                }
                if b.checked != a.checked {
                    diffs.push(format!("checked: {:?} -> {:?}", b.checked, a.checked));
                }
                if b.disabled != a.disabled {
                    diffs.push(format!("disabled: {} -> {}", b.disabled, a.disabled));
                }
                if !diffs.is_empty() {
                    entries.push(SnapshotChange {
                        kind: "updated".into(),
                        role: a.role.clone(),
                        detail: format!("[{}] {} {}", a.ref_id, a.role, diffs.join(", ")),
                    });
                }
            }
        }
    }
    for (&id, b) in &b_map {
        if !a_map.contains_key(&id) {
            entries.push(SnapshotChange {
                kind: "removed".into(),
                role: b.role.clone(),
                detail: format!("{} \"{}\"", b.role, b.label),
            });
        }
    }
    SnapshotDiff {
        changed: !entries.is_empty(),
        display_list_changed: false,
        entries,
    }
}

/// Formats a [`SnapshotDiff`] into a crisp 1-line-per-change summary for agent responses.
#[must_use]
pub fn format_diff_text(diff: &SnapshotDiff) -> String {
    if !diff.changed {
        if diff.display_list_changed {
            return "diff: CANVAS_ONLY (display list changed, no semantic diff)".to_owned();
        }
        return "diff: NO_OP (no semantic state, label, or display list changes)".to_owned();
    }
    let mut out = format!("diff: {} change(s)\n", diff.entries.len());
    for entry in &diff.entries {
        let _ = writeln!(out, "  {} {}", entry.kind, entry.detail);
    }
    out
}

/// Recent behavioral event recorded by the live automation bridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceEntry {
    pub action: String,
    pub target: String,
    pub fired_action_id: Option<String>,
    pub change_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elem(ref_id: &str, id: u64, role: &str, label: &str, bounds: [f32; 4], actions: &[&str]) -> SnapshotElement {
        SnapshotElement {
            ref_id: ref_id.into(),
            id,
            role: role.into(),
            label: label.into(),
            bounds,
            focused: false,
            selected: false,
            checked: None,
            disabled: false,
            hovered: false,
            clipped: false,
            actions: actions.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn format_and_audit_flag_overflow_unlabeled_and_overlap() {
        let elems = vec![
            elem("e1", 1, "button", "Save", [10.0, 10.0, 80.0, 32.0], &["click"]),
            elem("e2", 2, "button", "", [50.0, 20.0, 80.0, 32.0], &["click"]),
            elem("e3", 3, "button", "Off", [900.0, 10.0, 80.0, 32.0], &["click"]),
        ];
        let text = format_snapshot_text("Demo", (800.0, 600.0), &elems);
        assert!(text.contains("[e1] button \"Save\""));
        assert!(text.contains("actions=[click]"));

        let issues = audit_elements((800.0, 600.0), &elems);
        let codes: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"unlabeled_interactive"));
        assert!(codes.contains(&"offscreen_interactive"));
        assert!(codes.contains(&"overlapping_interactive"));
    }

    #[test]
    fn diff_snapshots_detects_added_removed_updated_and_noop() {
        let before = vec![
            elem("e1", 1, "text", "Count: 0", [0.0, 0.0, 80.0, 20.0], &[]),
            elem("e2", 2, "button", "Old", [0.0, 30.0, 60.0, 30.0], &["click"]),
        ];
        assert!(!diff_snapshots(&before, &before).changed);
        let after = vec![
            elem("e1", 1, "text", "Count: 1", [0.0, 0.0, 80.0, 20.0], &[]),
            elem("e3", 3, "text", "Saved", [0.0, 70.0, 60.0, 20.0], &[]),
        ];
        let diff = diff_snapshots(&before, &after);
        assert!(diff.changed);
        let text = format_diff_text(&diff);
        assert!(text.contains("updated"));
        assert!(text.contains("added"));
        assert!(text.contains("removed"));
    }
}
