//! In-place declarative [`ViewNode`] reconciliation for [`crate::AstraApp`].
//!
//! Compares a newly produced view tree against the retained nodes so state updates
//! (e.g., slider drags, switch toggles, counter increments) patch only changed nodes
//! instead of tearing down and remounting the entire tree.

use astra_platform::SemanticsRole;
use astra_style_layout::{AlignItems, Edges, FlexWrap, JustifyContent, LayoutNode, Length, Style};
use astra_widgets::{View, ViewNode};
use std::collections::BTreeMap;

/// Thin adapter allowing an already-lowered [`ViewNode`] to be mounted into [`astra_widgets::WidgetTree`].
pub(crate) struct PrebuiltView(pub(crate) ViewNode);

impl View for PrebuiltView {
    fn into_node(self, _next_id: &mut u64) -> ViewNode {
        self.0
    }
}

pub(crate) fn build_style(node: &ViewNode) -> Style {
    let mut style = Style::new();
    if let Some(p) = node.modifiers.padding {
        style = style.padding(p);
    }
    if let Some(fs) = node.modifiers.font_size {
        style = style.font_size(fs);
    }
    if node.modifiers.width_fill {
        style = style.width(astra_style_layout::Length::Fill);
    }
    if let Some(cr) = node.modifiers.corner_radius {
        style = style.corner_radius(cr);
    }
    style
}

pub(crate) fn node_padding(node: &ViewNode) -> Edges {
    if let Some([t, r, b, l]) = node.modifiers.padding_edges {
        Edges { top: t.max(0.0), right: r.max(0.0), bottom: b.max(0.0), left: l.max(0.0) }
    } else if let Some(p) = node.modifiers.padding {
        Edges::all(p.max(0.0))
    } else {
        Edges::default()
    }
}

pub(crate) fn apply_layout_modifiers(node: &ViewNode, mut ln: LayoutNode) -> LayoutNode {
    let edges = node_padding(node);
    if edges.top > 0.0 || edges.right > 0.0 || edges.bottom > 0.0 || edges.left > 0.0 {
        ln.padding = edges;
    }
    if node.modifiers.width_fill {
        ln.width = Length::Fill;
    } else if let Some(w) = node.modifiers.width {
        ln.width = Length::Px(w.max(0.0));
    }
    if node.modifiers.height_fill {
        ln.height = Length::Fill;
    } else if let Some(h) = node.modifiers.height {
        ln.height = Length::Px(h.max(0.0));
    }
    if let Some([min_w, min_h]) = node.modifiers.min_size {
        ln.min_width = Some(min_w.max(0.0));
        ln.min_height = Some(min_h.max(0.0));
    }
    if let Some([max_w, max_h]) = node.modifiers.max_size {
        ln.max_width = Some(max_w.max(0.0));
        ln.max_height = Some(max_h.max(0.0));
    }
    if let Some(grow) = node.modifiers.flex_grow {
        ln.flex_grow = grow.max(0.0);
    }
    if let Some(shrink) = node.modifiers.flex_shrink {
        ln.flex_shrink = shrink.max(0.0);
    }
    if let Some(basis) = node.modifiers.flex_basis {
        ln.flex_basis = Some(basis.max(0.0));
    }
    if node.modifiers.flex_wrap {
        ln.flex_wrap = FlexWrap::Wrap;
    }
    if let Some([t, r, b, l]) = node.modifiers.margin {
        ln.margin = Edges {
            top: t.max(0.0),
            right: r.max(0.0),
            bottom: b.max(0.0),
            left: l.max(0.0),
        };
    }
    if let Some(ar) = node.modifiers.aspect_ratio {
        if ar > 0.0 {
            ln.aspect_ratio = Some(ar);
        }
    }
    if let Some(ref align) = node.modifiers.align_items {
        ln.align_items = match align.to_ascii_lowercase().as_str() {
            "center" => AlignItems::Center,
            "end" => AlignItems::End,
            "stretch" => AlignItems::Stretch,
            _ => AlignItems::Start,
        };
    }
    if let Some(ref justify) = node.modifiers.justify_content {
        ln.justify_content = match justify.to_ascii_lowercase().as_str() {
            "center" => JustifyContent::Center,
            "end" => JustifyContent::End,
            "space-between" | "spacebetween" => JustifyContent::SpaceBetween,
            "space-around" | "spacearound" => JustifyContent::SpaceAround,
            _ => JustifyContent::Start,
        };
    }
    ln
}

pub(crate) fn collect_nodes<'a>(node: &'a ViewNode, out: &mut BTreeMap<u64, &'a ViewNode>) {
    out.insert(node.id.0, node);
    for child in &node.children {
        collect_nodes(child, out);
    }
}

pub(crate) fn semantics_role_for(kind: &str) -> SemanticsRole {
    match kind {
        "Text" => SemanticsRole::Text,
        "Button" => SemanticsRole::Button,
        "TextField" | "TextEditor" => SemanticsRole::TextField,
        "Checkbox" => SemanticsRole::Checkbox,
        "Switch" => SemanticsRole::Switch,
        "Slider" => SemanticsRole::Slider,
        _ => SemanticsRole::Group,
    }
}

/// Outcome of comparing an incoming [`ViewNode`] tree against the retained tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReconcileStats {
    /// Nodes whose `kind`, `label`, `spacing`, and `modifiers` were identical.
    pub unchanged: usize,
    /// Nodes patched in place without structural remounting.
    pub patched: usize,
    /// Whether the tree topology changed and required a full remount.
    pub remounted: bool,
}

/// Describes the minimal invalidation needed for a single patched node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodePatch {
    pub id: u64,
    pub style_changed: bool,
    pub layout_changed: bool,
    pub paint_changed: bool,
    pub semantics_changed: bool,
}

/// Checks whether `incoming` has the exact same node IDs, kinds, and child topology as `retained`.
/// When it does, collects minimal [`NodePatch`]es for nodes that actually changed.
#[must_use]
pub fn diff_same_topology(
    incoming: &ViewNode,
    retained: &BTreeMap<u64, ViewNode>,
    patches: &mut Vec<NodePatch>,
) -> Option<usize> {
    let prev = retained.get(&incoming.id.0)?;
    if prev.kind != incoming.kind || prev.children.len() != incoming.children.len() {
        return None;
    }

    let mut unchanged = 0usize;
    let label_changed = prev.label != incoming.label;
    let spacing_changed = (prev.spacing - incoming.spacing).abs() > f32::EPSILON;
    let style_changed = style_modifiers_changed(prev, incoming);
    let layout_changed = spacing_changed
        || prev.modifiers.padding != incoming.modifiers.padding
        || prev.modifiers.margin != incoming.modifiers.margin
        || prev.modifiers.aspect_ratio != incoming.modifiers.aspect_ratio
        || prev.modifiers.flex_shrink != incoming.modifiers.flex_shrink
        || prev.modifiers.flex_basis != incoming.modifiers.flex_basis
        || prev.modifiers.flex_wrap != incoming.modifiers.flex_wrap
        || prev.modifiers.font_size != incoming.modifiers.font_size
        || prev.modifiers.font_family != incoming.modifiers.font_family
        || prev.modifiers.line_height != incoming.modifiers.line_height
        || prev.modifiers.max_lines != incoming.modifiers.max_lines
        || prev.modifiers.wrap != incoming.modifiers.wrap
        || prev.modifiers.width_fill != incoming.modifiers.width_fill
        || (label_changed && prev.kind != "Slider" && prev.kind != "ProgressBar");
    let paint_changed = label_changed || prev.modifiers != incoming.modifiers;

    if paint_changed || style_changed || layout_changed {
        patches.push(NodePatch {
            id: incoming.id.0,
            style_changed,
            layout_changed,
            paint_changed,
            semantics_changed: label_changed,
        });
    } else {
        unchanged += 1;
    }

    for (in_child, prev_child) in incoming.children.iter().zip(&prev.children) {
        if in_child.id != prev_child.id {
            return None;
        }
        unchanged += diff_same_topology(in_child, retained, patches)?;
    }

    Some(unchanged)
}

fn style_modifiers_changed(prev: &ViewNode, next: &ViewNode) -> bool {
    prev.modifiers.padding != next.modifiers.padding
        || prev.modifiers.font_size != next.modifiers.font_size
        || prev.modifiers.width_fill != next.modifiers.width_fill
        || prev.modifiers.corner_radius != next.modifiers.corner_radius
        || prev.modifiers.style_class != next.modifiers.style_class
}
