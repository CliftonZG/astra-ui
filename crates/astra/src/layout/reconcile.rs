//! In-place declarative [`ViewNode`] reconciliation for [`crate::AstraApp`].
//!
//! Compares a newly produced view tree against the retained nodes so state updates
//! (e.g., slider drags, switch toggles, counter increments) patch only changed nodes
//! instead of tearing down and remounting the entire tree.

use crate::resources::{resolve_semantics_label, ResourceEnv};
use astra_platform::{SemanticsNode, SemanticsRole};
use astra_style_layout::{
    AlignItems, Edges, FlexDirection, FlexWrap, JustifyContent, LayoutNode, Length, Style,
};
use astra_widgets::{CrossAlign, FlowDirection, MainJustify, SemanticsRoleTag, ViewNode};
use std::collections::BTreeMap;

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

pub(crate) fn parse_dir_override(raw: Option<FlowDirection>) -> Option<bool> {
    raw.map(|d| matches!(d, FlowDirection::Rtl))
}

pub(crate) fn node_padding(node: &ViewNode) -> Edges {
    node_padding_for_dir(node, false)
}

pub(crate) fn node_padding_for_dir(node: &ViewNode, is_rtl: bool) -> Edges {
    if let Some([start, top, end, bottom]) = node.modifiers.padding_logical {
        astra_style_layout::LogicalEdges::new(
            start.max(0.0),
            top.max(0.0),
            end.max(0.0),
            bottom.max(0.0),
        )
        .resolve(is_rtl)
    } else if let Some([t, r, b, l]) = node.modifiers.padding_edges {
        Edges {
            top: t.max(0.0),
            right: r.max(0.0),
            bottom: b.max(0.0),
            left: l.max(0.0),
        }
    } else if let Some(p) = node.modifiers.padding {
        Edges::all(p.max(0.0))
    } else {
        Edges::default()
    }
}

pub(crate) fn apply_layout_modifiers(node: &ViewNode, mut ln: LayoutNode) -> LayoutNode {
    if let Some([start, top, end, bottom]) = node.modifiers.padding_logical {
        ln.logical_padding = Some(astra_style_layout::LogicalEdges::new(
            start.max(0.0),
            top.max(0.0),
            end.max(0.0),
            bottom.max(0.0),
        ));
    } else {
        let edges = node_padding(node);
        if edges.top > 0.0 || edges.right > 0.0 || edges.bottom > 0.0 || edges.left > 0.0 {
            ln.padding = edges;
        }
    }
    ln.dir_override = parse_dir_override(node.modifiers.layout_direction);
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
    if let Some(align) = node.modifiers.align_items {
        ln.align_items = match align {
            CrossAlign::Start => AlignItems::Start,
            CrossAlign::Center => AlignItems::Center,
            CrossAlign::End => AlignItems::End,
            CrossAlign::Stretch => AlignItems::Stretch,
        };
    }
    if let Some(justify) = node.modifiers.justify_content {
        ln.justify_content = match justify {
            MainJustify::Start => JustifyContent::Start,
            MainJustify::Center => JustifyContent::Center,
            MainJustify::End => JustifyContent::End,
            MainJustify::SpaceBetween => JustifyContent::SpaceBetween,
            MainJustify::SpaceAround => JustifyContent::SpaceAround,
        };
    }
    ln
}

/// The same layout inputs are used for both a first mount and a retained edit.
pub(crate) fn build_layout(node: &ViewNode, intrinsic: (f32, f32)) -> LayoutNode {
    use astra_widgets::WidgetKind as K;
    let layout = match node.typed_kind() {
        K::ScrollView => {
            let direction = node
                .label
                .as_deref()
                .and_then(crate::scroll::ScrollSpec::decode)
                .map_or(FlexDirection::Column, |spec| {
                    if spec.axis == astra_widgets::ScrollAxis::Horizontal {
                        FlexDirection::Row
                    } else {
                        FlexDirection::Column
                    }
                });
            LayoutNode::flex(node.id.0, direction, node.spacing)
        }
        K::LazyColumn | K::LazyRow => LayoutNode::stack(node.id.0),
        K::VStack => LayoutNode::flex(node.id.0, FlexDirection::Column, node.spacing),
        K::HStack => LayoutNode::flex(node.id.0, FlexDirection::Row, node.spacing),
        K::Grid => {
            let columns = node
                .label
                .as_deref()
                .and_then(|s| s.trim().parse::<usize>().ok())
                .unwrap_or(1);
            LayoutNode::grid(node.id.0, columns, node.spacing)
        }
        K::ZStack | K::Container | K::Box | K::SplitPane | K::Dock | K::DockPane => {
            LayoutNode::stack(node.id.0)
        }
        // A tab bar lays its items in a row; each item is a row of [tab, close].
        K::DockTabBar | K::DockTabItem => {
            LayoutNode::flex(node.id.0, FlexDirection::Row, node.spacing)
        }
        K::Text | K::Math if node.modifiers.wrap != Some(false) || node.modifiers.ellipsis => {
            let mut leaf = LayoutNode::leaf(node.id.0, intrinsic.0, intrinsic.1);
            leaf.constrain_auto_width = true;
            if node.modifiers.max_lines.is_some()
                || node.modifiers.ellipsis
                || node.typed_kind() == K::Math
            {
                leaf.flex_shrink = 1.0;
            }
            leaf
        }
        _ => LayoutNode::leaf(node.id.0, intrinsic.0, intrinsic.1),
    };
    apply_layout_modifiers(node, layout)
}

pub(crate) fn collect_nodes<'a>(node: &'a ViewNode, out: &mut BTreeMap<u64, &'a ViewNode>) {
    out.insert(node.id.0, node);
    for child in &node.children {
        collect_nodes(child, out);
    }
}

/// Use the same name, role and control state for mounts, edits and locale changes.
/// A retained node also carries its focus, editing value and last computed bounds.
pub(crate) fn build_semantics(
    node: &ViewNode,
    env: &ResourceEnv,
    previous: Option<&SemanticsNode>,
) -> SemanticsNode {
    let mut state = previous.map(|n| n.state.clone()).unwrap_or_default();
    let label = node.label.as_deref().unwrap_or_default();
    match node.typed_kind() {
        astra_widgets::WidgetKind::Checkbox | astra_widgets::WidgetKind::Switch => {
            state.checked = crate::measure::split_bool_suffix(label).1;
        }
        astra_widgets::WidgetKind::Slider => state.value = Some(label.to_owned()),
        _ => {}
    }
    if node.typed_kind() == astra_widgets::WidgetKind::SplitDivider {
        if let Some(ratio) = node
            .label
            .as_deref()
            .and_then(|l| l.split(':').nth(2))
            .and_then(|r| r.parse::<f32>().ok())
        {
            state.value = Some(format!("{ratio:.4}"));
        }
    }
    state.disabled = node.modifiers.enabled == Some(false);
    state.selected = node.modifiers.selected;
    SemanticsNode {
        id: node.id.0,
        role: semantics_role_for_node(node),
        label: semantics_label_for_node(node, env),
        state,
        children: node.children.iter().map(|child| child.id.0).collect(),
        bounds: previous.and_then(|n| n.bounds),
    }
}

/// Maps a widgets-local [`SemanticsRoleTag`] onto the platform [`SemanticsRole`] (Decision D3).
pub(crate) fn map_role_tag(tag: SemanticsRoleTag) -> SemanticsRole {
    match tag {
        SemanticsRoleTag::Button => SemanticsRole::Button,
        SemanticsRoleTag::Checkbox => SemanticsRole::Checkbox,
        SemanticsRoleTag::Switch => SemanticsRole::Switch,
        SemanticsRoleTag::Slider => SemanticsRole::Slider,
        SemanticsRoleTag::Link => SemanticsRole::Link,
        SemanticsRoleTag::Group => SemanticsRole::Group,
        SemanticsRoleTag::Text => SemanticsRole::Text,
        SemanticsRoleTag::List => SemanticsRole::List,
        SemanticsRoleTag::ListItem => SemanticsRole::ListItem,
        SemanticsRoleTag::Tab => SemanticsRole::Tab,
        SemanticsRoleTag::TabList => SemanticsRole::TabList,
        // `SemanticsRoleTag` is `#[non_exhaustive]`; future tags fall back to the neutral group
        // role until this crate learns to map them.
        _ => SemanticsRole::Group,
    }
}

/// Resolves a node's accessible role, preferring an explicit `.role(..)` override over the
/// kind-derived fallback so custom clickable containers stop defaulting to `Group`.
pub(crate) fn semantics_role_for_node(node: &ViewNode) -> SemanticsRole {
    node.modifiers
        .role
        .map(map_role_tag)
        .unwrap_or_else(|| semantics_role_for(&node.kind))
}

/// Resolves a node's accessible name, preferring an explicit `.a11y_label(..)` override over the
/// localized/visual label.
pub(crate) fn semantics_label_for_node(node: &ViewNode, env: &ResourceEnv) -> String {
    node.modifiers
        .a11y_label
        .clone()
        .unwrap_or_else(|| resolve_semantics_label(node, env))
}

pub(crate) fn semantics_role_for(kind: &str) -> SemanticsRole {
    use astra_widgets::WidgetKind as K;
    match K::parse(kind) {
        K::Text | K::RichText | K::Math | K::Badge => SemanticsRole::Text,
        K::Button | K::Chip | K::DropdownSelect | K::SegmentedControl => SemanticsRole::Button,
        K::TextField | K::TextEditor | K::TextArea => SemanticsRole::TextField,
        K::Checkbox | K::RadioGroup => SemanticsRole::Checkbox,
        K::Switch => SemanticsRole::Switch,
        K::Slider | K::RangeSlider | K::Knob | K::DragValue | K::Spinbox => SemanticsRole::Slider,
        K::ScrollView | K::LazyColumn | K::LazyRow | K::NavigationRail | K::NavigationDrawer => {
            SemanticsRole::List
        }
        K::DockTabBar | K::TabRow => SemanticsRole::TabList,
        K::DockTab => SemanticsRole::Tab,
        K::SplitDivider => SemanticsRole::Splitter,
        K::Dialog | K::AlertDialog | K::ModalBottomSheet => SemanticsRole::Dialog,
        _ => SemanticsRole::Group,
    }
}

/// Outcome of comparing an incoming [`ViewNode`] tree against the retained tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReconcileStats {
    /// Nodes whose kind, label, spacing, modifiers and child IDs were identical.
    pub unchanged: usize,
    /// Nodes patched in place without structural remounting.
    pub patched: usize,
    /// Whether a full remount occurred (keyed structural edits do not require one).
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
    retained: &crate::runtime::id_map::IdMap<ViewNode>,
    patches: &mut Vec<NodePatch>,
) -> Option<usize> {
    let prev = retained.get(&incoming.id.0)?;
    if prev.kind != incoming.kind
        || prev.children.len() != incoming.children.len()
        || prev.modifiers.field_id != incoming.modifiers.field_id
        || prev.modifiers.scroll_id != incoming.modifiers.scroll_id
        || prev.modifiers.key != incoming.modifiers.key
        || prev.modifiers.content_type != incoming.modifiers.content_type
        || prev.modifiers.extent_cache != incoming.modifiers.extent_cache
    {
        return None;
    }

    let mut unchanged = 0usize;
    if let Some(patch) = node_patch(prev, incoming) {
        patches.push(patch);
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

pub(crate) fn node_patch(prev: &ViewNode, incoming: &ViewNode) -> Option<NodePatch> {
    let label_changed = prev.label != incoming.label;
    let spacing_changed = prev.spacing != incoming.spacing;
    let style_changed = style_modifiers_changed(prev, incoming);
    let layout_changed = spacing_changed
        || prev.modifiers.padding != incoming.modifiers.padding
        || prev.modifiers.padding_edges != incoming.modifiers.padding_edges
        || prev.modifiers.padding_logical != incoming.modifiers.padding_logical
        || prev.modifiers.layout_direction != incoming.modifiers.layout_direction
        || prev.modifiers.resource_key != incoming.modifiers.resource_key
        || prev.modifiers.resource_args != incoming.modifiers.resource_args
        || prev.modifiers.width != incoming.modifiers.width
        || prev.modifiers.height != incoming.modifiers.height
        || prev.modifiers.height_fill != incoming.modifiers.height_fill
        || prev.modifiers.min_size != incoming.modifiers.min_size
        || prev.modifiers.max_size != incoming.modifiers.max_size
        || prev.modifiers.flex_grow != incoming.modifiers.flex_grow
        || prev.modifiers.align_items != incoming.modifiers.align_items
        || prev.modifiers.justify_content != incoming.modifiers.justify_content
        || prev.modifiers.margin != incoming.modifiers.margin
        || prev.modifiers.aspect_ratio != incoming.modifiers.aspect_ratio
        || prev.modifiers.flex_shrink != incoming.modifiers.flex_shrink
        || prev.modifiers.flex_basis != incoming.modifiers.flex_basis
        || prev.modifiers.flex_wrap != incoming.modifiers.flex_wrap
        || prev.modifiers.inline_math != incoming.modifiers.inline_math
        || prev.modifiers.font_size != incoming.modifiers.font_size
        || prev.modifiers.font_family != incoming.modifiers.font_family
        || prev.modifiers.font_weight != incoming.modifiers.font_weight
        || prev.modifiers.line_height != incoming.modifiers.line_height
        || prev.modifiers.letter_spacing != incoming.modifiers.letter_spacing
        || prev.modifiers.max_lines != incoming.modifiers.max_lines
        || prev.modifiers.ellipsis != incoming.modifiers.ellipsis
        || prev.modifiers.wrap != incoming.modifiers.wrap
        || prev.modifiers.width_fill != incoming.modifiers.width_fill
        || (label_changed
            && !matches!(
                prev.typed_kind(),
                astra_widgets::WidgetKind::Slider | astra_widgets::WidgetKind::ProgressBar
            ));
    let paint_changed = label_changed || prev.modifiers != incoming.modifiers;
    let semantics_changed = label_changed
        || prev.modifiers.inline_math != incoming.modifiers.inline_math
        || prev.modifiers.resource_key != incoming.modifiers.resource_key
        || prev.modifiers.resource_args != incoming.modifiers.resource_args
        || prev.modifiers.role != incoming.modifiers.role
        || prev.modifiers.a11y_label != incoming.modifiers.a11y_label
        || prev.modifiers.selected != incoming.modifiers.selected
        || prev.modifiers.enabled != incoming.modifiers.enabled
        || prev
            .children
            .iter()
            .map(|node| node.id)
            .ne(incoming.children.iter().map(|node| node.id));

    if paint_changed || style_changed || layout_changed || semantics_changed {
        Some(NodePatch {
            id: incoming.id.0,
            style_changed,
            layout_changed,
            paint_changed,
            semantics_changed,
        })
    } else {
        None
    }
}

fn style_modifiers_changed(prev: &ViewNode, next: &ViewNode) -> bool {
    prev.modifiers.padding != next.modifiers.padding
        || prev.modifiers.font_size != next.modifiers.font_size
        || prev.modifiers.width_fill != next.modifiers.width_fill
        || prev.modifiers.corner_radius != next.modifiers.corner_radius
        || prev.modifiers.style_class != next.modifiers.style_class
}
