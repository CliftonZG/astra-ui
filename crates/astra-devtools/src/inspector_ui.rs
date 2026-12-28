#![forbid(unsafe_code)]

//! Visual DevTools inspector tree, box-model snapshots, and live token hot-reload patches.
//!
//! Provides lightweight, serializable inspection primitives for hit-testing a visual
//! node tree, computing CSS-style content/outer box-model rectangles, and parsing
//! sub-millisecond `key=value` design-token overrides without recompiling Rust.

use crate::inspector::InspectorRect;
use serde::{Deserialize, Serialize};

/// Box-model geometry snapshot for a single inspected UI node.
///
/// `padding` and `margin` follow CSS clockwise order: `[top, right, bottom, left]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct BoxModelSnapshot {
    /// Left edge X coordinate of the border box in logical pixels.
    pub x: f32,
    /// Top edge Y coordinate of the border box in logical pixels.
    pub y: f32,
    /// Width of the border box in logical pixels.
    pub width: f32,
    /// Height of the border box in logical pixels.
    pub height: f32,
    /// Inner padding `[top, right, bottom, left]` in logical pixels.
    pub padding: [f32; 4],
    /// Outer margin `[top, right, bottom, left]` in logical pixels.
    pub margin: [f32; 4],
    /// Uniform corner radius in logical pixels.
    pub corner_radius: f32,
}

impl BoxModelSnapshot {
    /// Creates a box-model snapshot with zero padding, margin, and corner radius.
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            padding: [0.0; 4],
            margin: [0.0; 4],
            corner_radius: 0.0,
        }
    }

    /// Sets inner padding in `[top, right, bottom, left]` order.
    #[must_use]
    pub const fn with_padding(mut self, padding: [f32; 4]) -> Self {
        self.padding = padding;
        self
    }

    /// Sets outer margin in `[top, right, bottom, left]` order.
    #[must_use]
    pub const fn with_margin(mut self, margin: [f32; 4]) -> Self {
        self.margin = margin;
        self
    }

    /// Sets the uniform corner radius in logical pixels.
    #[must_use]
    pub const fn with_corner_radius(mut self, corner_radius: f32) -> Self {
        self.corner_radius = corner_radius;
        self
    }

    /// Returns the border box rectangle `(x, y, width, height)`.
    #[must_use]
    pub const fn border_rect(&self) -> InspectorRect {
        InspectorRect::new(self.x, self.y, self.width, self.height)
    }

    /// Returns the content rectangle inset by `padding` (`[top, right, bottom, left]`).
    ///
    /// Width and height are clamped to `>= 0.0` when padding exceeds the border box.
    #[must_use]
    pub fn content_rect(&self) -> InspectorRect {
        let [top, right, bottom, left] = self.padding;
        InspectorRect::new(
            self.x + left,
            self.y + top,
            (self.width - left - right).max(0.0),
            (self.height - top - bottom).max(0.0),
        )
    }

    /// Returns the outer margin rectangle expanded by `margin` (`[top, right, bottom, left]`).
    #[must_use]
    pub fn outer_rect(&self) -> InspectorRect {
        let [top, right, bottom, left] = self.margin;
        InspectorRect::new(
            self.x - left,
            self.y - top,
            (self.width + left + right).max(0.0),
            (self.height + top + bottom).max(0.0),
        )
    }

    /// Returns `true` when `(px, py)` lies within this node's border box.
    #[must_use]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        self.border_rect().contains(px, py)
    }
}

/// Hierarchical node in the visual DevTools inspector tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InspectorNode {
    /// Stable node identifier.
    pub id: u64,
    /// Widget or element kind (for example, `"Button"`, `"Stack"`, `"Text"`).
    pub kind: String,
    /// Optional human-readable label or debug name.
    pub label: Option<String>,
    /// Computed box-model geometry for this node.
    pub box_model: BoxModelSnapshot,
    /// Child nodes in back-to-front paint order.
    pub children: Vec<InspectorNode>,
}

impl InspectorNode {
    /// Constructs a leaf inspector node with no label or children.
    #[must_use]
    pub fn new(id: u64, kind: impl Into<String>, box_model: BoxModelSnapshot) -> Self {
        Self {
            id,
            kind: kind.into(),
            label: None,
            box_model,
            children: Vec::new(),
        }
    }

    /// Attaches a human-readable label to this node.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the ordered child nodes (back-to-front paint order).
    #[must_use]
    pub fn with_children(mut self, children: Vec<InspectorNode>) -> Self {
        self.children = children;
        self
    }

    /// Returns the deepest node identifier under `(px, py)`.
    ///
    /// Children are tested in reverse paint order so later siblings painted on top
    /// take precedence over earlier siblings.
    #[must_use]
    pub fn hit_test(&self, px: f32, py: f32) -> Option<u64> {
        for child in self.children.iter().rev() {
            if let Some(hit_id) = child.hit_test(px, py) {
                return Some(hit_id);
            }
        }
        self.box_model.contains(px, py).then_some(self.id)
    }

    /// Finds a node anywhere in this subtree by its identifier.
    #[must_use]
    pub fn find_by_id(&self, id: u64) -> Option<&InspectorNode> {
        if self.id == id {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find_by_id(id) {
                return Some(found);
            }
        }
        None
    }
}

/// Hot-reloadable design-token overrides parsed from lightweight `key=value` text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveTokenPatch {
    /// Override for the primary accent color as a hex string (e.g. `"#3B82F6"`).
    pub accent_hex: Option<String>,
    /// Override for the root background color as a hex string.
    pub background_hex: Option<String>,
    /// Override for elevated surface color as a hex string.
    pub surface_hex: Option<String>,
    /// Override for primary foreground/text color as a hex string.
    pub foreground_hex: Option<String>,
    /// Override for default button corner radius in logical pixels.
    pub button_radius: Option<f32>,
    /// Override for default body font size in logical pixels.
    pub default_font_size: Option<f32>,
}

impl LiveTokenPatch {
    /// Parses a `key=value` patch string into a [`LiveTokenPatch`].
    #[must_use]
    pub fn parse(text: &str) -> Self {
        parse_key_value_patch(text)
    }

    /// Returns the number of populated token override fields.
    #[must_use]
    pub fn override_count(&self) -> usize {
        usize::from(self.accent_hex.is_some())
            + usize::from(self.background_hex.is_some())
            + usize::from(self.surface_hex.is_some())
            + usize::from(self.foreground_hex.is_some())
            + usize::from(self.button_radius.is_some())
            + usize::from(self.default_font_size.is_some())
    }

    /// Returns `true` when no token overrides are set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.override_count() == 0
    }

    /// Merges any populated fields from `other` into `self`.
    pub fn merge(&mut self, other: &Self) {
        if let Some(ref v) = other.accent_hex {
            self.accent_hex = Some(v.clone());
        }
        if let Some(ref v) = other.background_hex {
            self.background_hex = Some(v.clone());
        }
        if let Some(ref v) = other.surface_hex {
            self.surface_hex = Some(v.clone());
        }
        if let Some(ref v) = other.foreground_hex {
            self.foreground_hex = Some(v.clone());
        }
        if let Some(v) = other.button_radius {
            self.button_radius = Some(v);
        }
        if let Some(v) = other.default_font_size {
            self.default_font_size = Some(v);
        }
    }
}

/// Parses line-oriented `key=value` token overrides for sub-millisecond live hot-reload.
///
/// Blank lines and comments starting with `#` or `//` are ignored. Unrecognized keys
/// or malformed values are silently skipped so partial edits never panic.
#[must_use]
pub fn parse_key_value_patch(text: &str) -> LiveTokenPatch {
    let mut patch = LiveTokenPatch::default();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            apply_patch_entry(&mut patch, key.trim(), value.trim());
        }
    }
    patch
}

fn apply_patch_entry(patch: &mut LiveTokenPatch, key: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    match key {
        "accent" | "accent_hex" => patch.accent_hex = normalize_hex_value(value),
        "background" | "background_hex" => patch.background_hex = normalize_hex_value(value),
        "surface" | "surface_hex" => patch.surface_hex = normalize_hex_value(value),
        "foreground" | "foreground_hex" => patch.foreground_hex = normalize_hex_value(value),
        "button_radius" => patch.button_radius = parse_non_negative_f32(value),
        "default_font_size" => patch.default_font_size = parse_positive_f32(value),
        _ => {}
    }
}

fn normalize_hex_value(value: &str) -> Option<String> {
    apply_hex_color(value).map(|[r, g, b, a]| {
        if a == 0xFF {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    })
}

fn parse_non_negative_f32(value: &str) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

fn parse_positive_f32(value: &str) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// Parses a CSS-style hex color string into `[r, g, b, a]` bytes.
///
/// Supports `#RGB`, `#RGBA`, `#RRGGBB`, and `#RRGGBBAA` (with or without leading `#`).
/// Returns `None` if the input is not a valid hex color.
#[must_use]
pub fn apply_hex_color(hex: &str) -> Option<[u8; 4]> {
    let digits = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    let bytes = digits.as_bytes();
    match bytes.len() {
        3 => Some([
            parse_hex_nibble_dup(bytes[0])?,
            parse_hex_nibble_dup(bytes[1])?,
            parse_hex_nibble_dup(bytes[2])?,
            0xFF,
        ]),
        4 => Some([
            parse_hex_nibble_dup(bytes[0])?,
            parse_hex_nibble_dup(bytes[1])?,
            parse_hex_nibble_dup(bytes[2])?,
            parse_hex_nibble_dup(bytes[3])?,
        ]),
        6 => Some([
            parse_hex_byte(bytes[0], bytes[1])?,
            parse_hex_byte(bytes[2], bytes[3])?,
            parse_hex_byte(bytes[4], bytes[5])?,
            0xFF,
        ]),
        8 => Some([
            parse_hex_byte(bytes[0], bytes[1])?,
            parse_hex_byte(bytes[2], bytes[3])?,
            parse_hex_byte(bytes[4], bytes[5])?,
            parse_hex_byte(bytes[6], bytes[7])?,
        ]),
        _ => None,
    }
}

fn parse_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_hex_nibble_dup(b: u8) -> Option<u8> {
    let n = parse_hex_nibble(b)?;
    Some((n << 4) | n)
}

fn parse_hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((parse_hex_nibble(hi)? << 4) | parse_hex_nibble(lo)?)
}

/// Interactive state for the visual DevTools inspector overlay and live token editor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DevToolsInspectorState {
    /// Whether the visual inspector overlay is currently active.
    pub enabled: bool,
    /// Currently selected node identifier, if any.
    pub selected_id: Option<u64>,
    /// Currently hovered node identifier, if any.
    pub hovered_id: Option<u64>,
    /// Pending live token overrides staged for hot-reload.
    pub pending_patch: LiveTokenPatch,
}

impl DevToolsInspectorState {
    /// Creates a disabled inspector state with no selection and an empty token patch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggles `enabled` and returns the new value.
    pub fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        self.enabled
    }

    /// Selects the deepest node under `(x, y)` in `tree` and updates `selected_id`.
    pub fn select_at(&mut self, tree: &InspectorNode, x: f32, y: f32) -> Option<u64> {
        let hit = tree.hit_test(x, y);
        self.selected_id = hit;
        hit
    }

    /// Updates `hovered_id` with the deepest node under `(x, y)` in `tree`.
    pub fn hover_at(&mut self, tree: &InspectorNode, x: f32, y: f32) -> Option<u64> {
        let hit = tree.hit_test(x, y);
        self.hovered_id = hit;
        hit
    }

    /// Parses `text` as a `key=value` patch and merges it into `pending_patch`.
    pub fn apply_patch_text(&mut self, text: &str) {
        let parsed = parse_key_value_patch(text);
        self.pending_patch.merge(&parsed);
    }

    /// Formats a compact human-readable summary of the current inspector state.
    #[must_use]
    pub fn format_summary(&self) -> String {
        let status = if self.enabled { "on" } else { "off" };
        let selected = format_optional_id(self.selected_id);
        let hovered = format_optional_id(self.hovered_id);
        let overrides = self.pending_patch.override_count();
        format!(
            "DevToolsInspector[status={status}, selected={selected}, hovered={hovered}, overrides={overrides}]"
        )
    }
}

fn format_optional_id(id: Option<u64>) -> String {
    match id {
        Some(value) => format!("#{value}"),
        None => "none".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tree() -> InspectorNode {
        InspectorNode::new(1, "Root", BoxModelSnapshot::new(0.0, 0.0, 800.0, 600.0))
            .with_label("app-root")
            .with_children(vec![
                InspectorNode::new(
                    2,
                    "Panel",
                    BoxModelSnapshot::new(20.0, 20.0, 300.0, 200.0)
                        .with_padding([10.0, 12.0, 10.0, 12.0])
                        .with_margin([4.0, 8.0, 4.0, 8.0])
                        .with_corner_radius(8.0),
                )
                .with_label("sidebar")
                .with_children(vec![
                    InspectorNode::new(
                        3,
                        "Button",
                        BoxModelSnapshot::new(40.0, 40.0, 100.0, 36.0).with_corner_radius(6.0),
                    )
                    .with_label("save-btn"),
                    InspectorNode::new(
                        4,
                        "Badge",
                        BoxModelSnapshot::new(100.0, 50.0, 60.0, 24.0).with_corner_radius(12.0),
                    )
                    .with_label("overlap-badge"),
                ]),
            ])
    }

    #[test]
    fn box_model_content_and_outer_rects() {
        let bm = BoxModelSnapshot::new(50.0, 40.0, 200.0, 100.0)
            .with_padding([10.0, 15.0, 20.0, 5.0])
            .with_margin([6.0, 8.0, 10.0, 4.0])
            .with_corner_radius(12.0);

        assert_eq!(
            bm.content_rect(),
            InspectorRect::new(55.0, 50.0, 180.0, 70.0)
        );
        assert_eq!(
            bm.outer_rect(),
            InspectorRect::new(46.0, 34.0, 212.0, 116.0)
        );
        assert_eq!(bm.corner_radius, 12.0);
    }

    #[test]
    fn box_model_content_rect_clamps_excessive_padding() {
        let bm = BoxModelSnapshot::new(0.0, 0.0, 20.0, 10.0).with_padding([15.0, 15.0, 15.0, 15.0]);
        let content = bm.content_rect();
        assert_eq!(content.width, 0.0);
        assert_eq!(content.height, 0.0);
    }

    #[test]
    fn inspector_node_hit_test_returns_deepest_topmost_node() {
        let tree = sample_tree();
        // Overlap between Button (3) and Badge (4): Badge is later in paint order.
        assert_eq!(tree.hit_test(110.0, 55.0), Some(4));
        // Inside Button (3) only.
        assert_eq!(tree.hit_test(50.0, 50.0), Some(3));
        // Inside Panel (2) outside children.
        assert_eq!(tree.hit_test(250.0, 180.0), Some(2));
        // Inside Root (1) outside Panel.
        assert_eq!(tree.hit_test(700.0, 500.0), Some(1));
        // Outside Root entirely.
        assert_eq!(tree.hit_test(900.0, 900.0), None);
    }

    #[test]
    fn inspector_node_find_by_id_locates_nested_nodes() {
        let tree = sample_tree();
        let btn = tree.find_by_id(3).expect("should find nested button");
        assert_eq!(btn.kind, "Button");
        assert_eq!(btn.label.as_deref(), Some("save-btn"));
        assert!(tree.find_by_id(999).is_none());
    }

    #[test]
    fn parse_key_value_patch_handles_comments_aliases_and_invalid_lines() {
        let input = "\
            # Live theme overrides\n\
            // Comment line\n\
            accent_hex = #3b82f6\n\
            background = #111\n\
            surface_hex = 1e293bcc\n\
            foreground = #f8fafc\n\
            button_radius = 10.5\n\
            default_font_size = 15.0\n\
            unknown_key = ignored\n\
            malformed_line_without_equals\n\
        ";
        let patch = parse_key_value_patch(input);
        assert_eq!(patch.accent_hex.as_deref(), Some("#3B82F6"));
        assert_eq!(patch.background_hex.as_deref(), Some("#111111"));
        assert_eq!(patch.surface_hex.as_deref(), Some("#1E293BCC"));
        assert_eq!(patch.foreground_hex.as_deref(), Some("#F8FAFC"));
        assert_eq!(patch.button_radius, Some(10.5));
        assert_eq!(patch.default_font_size, Some(15.0));
        assert_eq!(patch.override_count(), 6);
    }

    #[test]
    fn apply_hex_color_supports_rgb_rgba_rrggbb_rrggbbaa() {
        assert_eq!(apply_hex_color("#0f8"), Some([0x00, 0xFF, 0x88, 0xFF]));
        assert_eq!(apply_hex_color("#0f8a"), Some([0x00, 0xFF, 0x88, 0xAA]));
        assert_eq!(apply_hex_color("#3B82F6"), Some([0x3B, 0x82, 0xF6, 0xFF]));
        assert_eq!(apply_hex_color("3b82f680"), Some([0x3B, 0x82, 0xF6, 0x80]));
        assert_eq!(apply_hex_color("#ZZZZZZ"), None);
        assert_eq!(apply_hex_color("#12345"), None);
    }

    #[test]
    fn devtools_inspector_state_select_patch_and_summary() {
        let tree = sample_tree();
        let mut state = DevToolsInspectorState::new();
        assert!(!state.enabled);
        assert_eq!(
            state.format_summary(),
            "DevToolsInspector[status=off, selected=none, hovered=none, overrides=0]"
        );

        assert!(state.toggle());
        assert_eq!(state.select_at(&tree, 50.0, 50.0), Some(3));
        assert_eq!(state.hover_at(&tree, 110.0, 55.0), Some(4));
        state.apply_patch_text("accent_hex = #ff5500\nbutton_radius = 8\n");

        assert_eq!(state.selected_id, Some(3));
        assert_eq!(state.hovered_id, Some(4));
        assert_eq!(state.pending_patch.accent_hex.as_deref(), Some("#FF5500"));
        assert_eq!(state.pending_patch.button_radius, Some(8.0));
        assert_eq!(
            state.format_summary(),
            "DevToolsInspector[status=on, selected=#3, hovered=#4, overrides=2]"
        );
    }
}
