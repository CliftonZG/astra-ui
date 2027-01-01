//! Declarative `View` trait, retained `ViewNode` tree, and fluent modifier storage.

use crate::modifier_types::{
    CrossAlign, FlowDirection, FontWeightMode, MainJustify, TextAlignMode,
};
use crate::shared_string::SharedString;
use serde::{Deserialize, Serialize};

/// Unique identifier for a view instance inside a [`WidgetTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ViewId(pub u64);

/// Visual button emphasis preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ButtonStyle {
    #[default]
    Secondary,
    Primary,
    Ghost,
    Destructive,
}

/// Soft drop shadow rendered behind a view's rounded box background.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DropShadow {
    /// Blur radius in logical pixels. Values `<= 0.0` disable the shadow.
    pub blur: f32,
    /// RGBA color (`0.0..=1.0` per channel); alpha controls shadow strength.
    pub color: [f32; 4],
}

/// Modifier metadata attached directly to a [`ViewNode`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ViewModifier {
    /// Stable domain identity within one parent's children, independent of label or action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Semantic slot/template tag for virtualized reuse (prevents in-place reuse across mismatched kinds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(skip)]
    pub extent_cache: Option<crate::extent_cache::ExtentCache>,
    pub padding: Option<f32>,
    #[serde(default)]
    pub padding_edges: Option<[f32; 4]>,
    /// Logical padding `(start, top, end, bottom)` resolved against active layout direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding_logical: Option<[f32; 4]>,
    /// Explicit subtree layout direction override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_direction: Option<FlowDirection>,
    /// Stable localization key resolved against the host's `ResourceEnv` (independent of `key`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_key: Option<String>,
    /// Optional `{placeholder}` arguments substituted into the localized template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_args: Option<Vec<(String, String)>>,
    pub font_size: Option<f32>,
    /// Compact scripts and limits for a formula alongside prose.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inline_math: bool,
    pub font_weight: Option<FontWeightMode>,
    pub width_fill: bool,
    #[serde(default)]
    pub height_fill: bool,
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub min_size: Option<[f32; 2]>,
    #[serde(default)]
    pub max_size: Option<[f32; 2]>,
    #[serde(default)]
    pub border: Option<(f32, [f32; 4])>,
    #[serde(default)]
    pub clip: bool,
    pub alignment: Option<String>,
    pub style_class: Option<String>,
    pub button_style: Option<ButtonStyle>,
    pub corner_radius: Option<f32>,
    pub on_click: Option<String>,
    /// Explicit accessible role override (otherwise derived from the node's kind).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<crate::semantics::SemanticsRoleTag>,
    /// Accessible-name override, distinct from the visual label and `resource_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a11y_label: Option<String>,
    /// Selection state (tab, nav row, list item) surfaced as `SemanticsState.selected`
    /// (ARIA `aria-selected`), distinct from a checkable's `SemanticsState.checked`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    /// Enabled gate (`None` == enabled). `Some(false)` makes the node inert and announced disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// When `Some(true)`, activating this control does not move keyboard focus or relocate a
    /// focused `TextField` caret (for on-screen keyboards, toolbars, and command palettes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserve_focus: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<DropShadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_id: Option<String>,
    #[serde(default)]
    pub flex_grow: Option<f32>,
    #[serde(default)]
    pub foreground: Option<[f32; 4]>,
    #[serde(default)]
    pub background: Option<[f32; 4]>,
    /// Background painted instead of `background` while the pointer is over the node.
    #[serde(default)]
    pub hover_background: Option<[f32; 4]>,
    /// Hover reaction gate (`None` == theme default enabled). `Some(false)` suppresses hover styling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover_enabled: Option<bool>,
    /// Optional per-property hover overrides (foreground, border, opacity, transition).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover_style: Option<HoverStyle>,
    #[serde(default)]
    pub align_items: Option<CrossAlign>,
    #[serde(default)]
    pub justify_content: Option<MainJustify>,
    #[serde(default)]
    pub opacity: Option<f32>,
    #[serde(default)]
    pub margin: Option<[f32; 4]>,
    #[serde(default)]
    pub aspect_ratio: Option<f32>,
    #[serde(default)]
    pub flex_shrink: Option<f32>,
    #[serde(default)]
    pub flex_basis: Option<f32>,
    #[serde(default)]
    pub flex_wrap: bool,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub line_height: Option<f32>,
    #[serde(default)]
    pub text_align: Option<TextAlignMode>,
    #[serde(default)]
    pub max_lines: Option<usize>,
    #[serde(default)]
    pub wrap: Option<bool>,
    #[serde(default)]
    pub ellipsis: bool,
    #[serde(default)]
    pub on_hover: Option<String>,
    #[serde(default)]
    pub on_right_click: Option<String>,
    #[serde(default)]
    pub on_middle_click: Option<String>,
    #[serde(default)]
    pub on_double_click: Option<String>,
    #[serde(default)]
    pub on_drag: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    /// Opt-in frosted glass backdrop blur radius (logical px) rendered via `DrawCommand::BackdropSurface`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass_blur: Option<f32>,
    /// Optional character tracking / letter spacing in logical pixels (negative tightens display headings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f32>,
}

impl ViewModifier {
    /// Child content is clipped to a container's bounds unless explicitly allowed to overflow.
    #[must_use]
    pub fn container() -> Self {
        Self {
            clip: true,
            ..Self::default()
        }
    }
}

/// Optional visual overrides applied while a node is hovered.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct HoverStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// Optional hover scale multiplier around the node's center (`1.0` = no resize).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    /// Optional hover transition duration in seconds (`None` or `0.0` = instant snap).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_secs: Option<f32>,
}

/// Declarative view node descriptor lowered by Astra's runtime pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewNode {
    pub id: ViewId,
    pub kind: String,
    pub label: Option<SharedString>,
    pub spacing: f32,
    pub modifiers: ViewModifier,
    pub children: Vec<ViewNode>,
}

/// Core declarative interface implemented by every Astra widget and user component.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an Astra UI view",
    label = "this is not a `View`",
    note = "A view is a widget (`Text`, `Button`, `VStack`, …), a `col!`/`row!` tree, or anything built with `astra::prelude::*` builders.",
    note = "If this is a `#[component]` function, make sure it returns `impl View` and that its body ends in a view expression (no trailing `;`)."
)]
pub trait View {
    fn into_node(self, next_id: &mut u64) -> ViewNode;
}

/// A built [`ViewNode`] is itself a [`View`]: mounting it renumbers its id subtree from the
/// parent's counter so embedded ids stay unique. This is the type-erasure path — returning a
/// `ViewNode` lets a `match`/router yield heterogeneous view types from different arms through one
/// concrete type, which an `impl View` return cannot express.
impl View for ViewNode {
    fn into_node(mut self, next_id: &mut u64) -> ViewNode {
        renumber(&mut self, next_id);
        self
    }
}

/// Reassign `node` and its descendants from `next_id`, depth-first, so an already-built subtree
/// embedded under a new parent cannot collide with the parent's own ids.
fn renumber(node: &mut ViewNode, next_id: &mut u64) {
    node.id = ViewId(*next_id);
    *next_id += 1;
    for child in &mut node.children {
        renumber(child, next_id);
    }
}

/// Retained widget registry keyed by [`ViewId`].
#[derive(Debug, Default)]
pub struct WidgetTree {
    root: Option<ViewNode>,
    node_count: usize,
    next_id: u64,
}

impl WidgetTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Lowers a root [`View`] into the retained node tree.
    pub fn mount(&mut self, view: impl View) -> ViewId {
        let mut next = 1;
        let node = view.into_node(&mut next);
        node.validate_keys();
        self.mount_validated(node)
    }

    /// Installs an already-numbered, key-validated [`ViewNode`] tree without re-indexing into a
    /// `BTreeMap` or re-running `validate_keys()`.
    pub fn mount_validated(&mut self, node: ViewNode) -> ViewId {
        let root_id = node.id;
        let (count, max_id) = count_and_max_id(&node);
        self.node_count = count;
        let next = max_id.checked_add(1).expect("exhausted view IDs");
        self.next_id = self.next_id.max(next);
        self.root = Some(node);
        root_id
    }

    /// Match IDs by parent, key and compatible control kind. Unkeyed children
    /// match the same position. New IDs are never reused during this tree's lifetime.
    pub fn assign_retained_ids(&mut self, incoming: &mut ViewNode) {
        incoming.validate_keys();
        self.next_id = self.next_id.max(1);
        crate::identity::assign(incoming, self.root.as_ref(), &mut self.next_id);
    }

    #[must_use]
    pub fn root(&self) -> Option<&ViewNode> {
        self.root.as_ref()
    }

    #[must_use]
    pub fn node_count(&self) -> usize {
        self.node_count
    }
}

fn count_and_max_id(node: &ViewNode) -> (usize, u64) {
    let mut count = 1usize;
    let mut max_id = node.id.0;
    for child in &node.children {
        let (c, m) = count_and_max_id(child);
        count += c;
        max_id = max_id.max(m);
    }
    (count, max_id)
}

#[cfg(test)]
mod view_node_as_view_tests {
    use super::*;

    fn leaf(kind: &str) -> ViewNode {
        ViewNode {
            id: ViewId(0),
            kind: kind.into(),
            label: None,
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: vec![leaf_child()],
        }
    }

    fn leaf_child() -> ViewNode {
        ViewNode {
            id: ViewId(0),
            kind: "child".into(),
            label: None,
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: vec![],
        }
    }

    fn collect_ids(node: &ViewNode, out: &mut Vec<u64>) {
        out.push(node.id.0);
        for c in &node.children {
            collect_ids(c, out);
        }
    }

    #[test]
    fn view_node_is_a_view_and_renumbers_from_the_parent_counter() {
        let mut next = 42;
        let node = leaf("panel").into_node(&mut next);
        let mut ids = Vec::new();
        collect_ids(&node, &mut ids);
        assert_eq!(
            ids,
            vec![42, 43],
            "ids are assigned depth-first from the counter"
        );
        assert_eq!(next, 44, "the counter advances past every assigned id");
    }

    #[test]
    fn two_embedded_nodes_get_disjoint_ids() {
        let mut next = 0;
        let a = leaf("a").into_node(&mut next);
        let b = leaf("b").into_node(&mut next);
        let mut ids = Vec::new();
        collect_ids(&a, &mut ids);
        collect_ids(&b, &mut ids);
        let unique: std::collections::BTreeSet<_> = ids.iter().copied().collect();
        assert_eq!(
            unique.len(),
            ids.len(),
            "embedded subtrees must not share ids"
        );
    }
}
