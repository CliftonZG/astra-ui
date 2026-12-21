//! Intrinsic widget measurement feeding [`astra_style_layout::LayoutTree`].
//!
//! Separated from [`crate::painter`] so layout sizing bugs and paint bugs live behind
//! distinct, easy-to-find module boundaries.

use crate::reconcile::node_padding;
use crate::scroll::ScrollSpec;
use astra_render::TextWeightStyle;
use astra_text::{FontStyle, TextEngine};
use astra_widgets::ViewNode;

pub(crate) fn text_weight_from_modifier(weight: Option<&str>) -> TextWeightStyle {
    match weight.map(|w| w.to_ascii_lowercase()).as_deref() {
        Some("bold") => TextWeightStyle::SansBold,
        Some("medium" | "semibold") => TextWeightStyle::SansMedium,
        _ => TextWeightStyle::Sans,
    }
}

pub(crate) fn font_style_from_weight(weight: TextWeightStyle) -> FontStyle {
    match weight {
        TextWeightStyle::SansBold => FontStyle::SansBold,
        TextWeightStyle::SansMedium => FontStyle::SansMedium,
        TextWeightStyle::Mono => FontStyle::Mono,
        TextWeightStyle::MonoBold => FontStyle::MonoBold,
        TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
        TextWeightStyle::Sans => FontStyle::Sans,
    }
}

pub(crate) fn split_bool_suffix(raw: &str) -> (&str, Option<bool>) {
    if let Some(prefix) = raw.strip_suffix(":true") {
        (prefix, Some(true))
    } else if let Some(prefix) = raw.strip_suffix(":false") {
        (prefix, Some(false))
    } else {
        match raw {
            "true" => ("", Some(true)),
            "false" => ("", Some(false)),
            _ => (raw, None),
        }
    }
}

pub(crate) fn split_checkbox_state(raw: &str) -> (&str, bool, bool) {
    if let Some(prefix) = raw.strip_suffix(":indeterminate") {
        (prefix, false, true)
    } else if let Some(prefix) = raw.strip_suffix(":true") {
        (prefix, true, false)
    } else if let Some(prefix) = raw.strip_suffix(":false") {
        (prefix, false, false)
    } else {
        (raw, false, false)
    }
}

pub(crate) fn measure_label_width(label: &str, style: FontStyle, font_size: f32, engine: Option<&mut TextEngine>) -> f32 {
    if label.is_empty() {
        return 0.0;
    }
    match engine {
        Some(te) if te.has_fonts() => te.measure_width(label, style, font_size),
        _ => label.chars().count() as f32 * font_size * 0.56,
    }
}

/// Computes realistic intrinsic `(width, height)` for a [`ViewNode`] using real
/// [`TextEngine`] advance measurements when fonts are available.
#[must_use]
pub fn measure_view_node_with_engine(node: &ViewNode, text_engine: &mut TextEngine) -> (f32, f32) {
    measure_view_node_inner(node, Some(text_engine))
}

/// Computes realistic intrinsic `(width, height)` for a [`ViewNode`] using a heuristic fallback
/// when no [`TextEngine`] is available.
#[must_use]
pub fn measure_view_node(node: &ViewNode) -> (f32, f32) {
    measure_view_node_inner(node, None)
}

fn measure_view_node_inner(node: &ViewNode, text_engine: Option<&mut TextEngine>) -> (f32, f32) {
    let font_size = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
    let pad = node_padding(node);
    let raw_label = node.label.as_deref().unwrap_or("");
    let display_label = match node.kind.as_str() {
        "Switch" => split_bool_suffix(raw_label).0,
        "Checkbox" => split_checkbox_state(raw_label).0,
        _ => raw_label,
    };
    let weight = text_weight_from_modifier(node.modifiers.font_weight.as_deref());
    let text_w = measure_label_width(display_label, font_style_from_weight(weight), font_size, text_engine);
    let line_h = font_size * 1.4;

    let (w, h) = match node.kind.as_str() {
        "Text" => (text_w.max(1.0), line_h),
        "Button" => ((text_w + 32.0).max(72.0), (line_h + 18.0).max(36.0)),
        "Switch" => ((text_w + 58.0).max(52.0), 28.0),
        "Checkbox" => ((text_w + 34.0).max(28.0), 24.0),
        "Slider" => (220.0, 24.0),
        "ProgressBar" => (220.0, 12.0),
        "TextField" => (260.0, 38.0),
        "Spacer" => (0.0, 0.0),
        "Divider" => (0.0, 1.0),
        "VDivider" => (1.0, 0.0),
        "Icon" | "Dot" => {
            let s = node.spacing.max(2.0);
            (s, s)
        }
        "ScrollView" | "LazyColumn" | "LazyRow" => {
            ScrollSpec::decode(raw_label).map_or((300.0, 200.0), |s| s.viewport_size())
        }
        _ => (0.0, 0.0),
    };
    (w + pad.left + pad.right, h + pad.top + pad.bottom)
}
