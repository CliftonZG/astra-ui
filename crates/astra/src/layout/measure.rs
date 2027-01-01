//! Intrinsic widget measurement feeding [`astra_style_layout::LayoutTree`].
//!
//! Separated from [`crate::painter`] so layout sizing bugs and paint bugs live behind
//! distinct, easy-to-find module boundaries.

use crate::reconcile::node_padding_for_dir;
use crate::resources::{resolve_node_label, ResourceEnv};
use crate::rich_widgets::{decode_editor_spec, decode_image_spec};
use crate::scroll::ScrollSpec;
use crate::text_layout::{layout_label, resolve_font_style};
use astra_text::{FontStyle, TextEngine};
use astra_widgets::ViewNode;

pub(crate) fn resolve_line_height(font_size: f32, line_height: Option<f32>) -> f32 {
    match line_height {
        Some(lh) if lh > 0.0 && lh <= 4.0 => font_size * lh,
        Some(lh) if lh > 4.0 => lh,
        _ => font_size * 1.28,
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

pub(crate) fn letter_spacing_delta(label: &str, letter_spacing: Option<f32>) -> f32 {
    match letter_spacing {
        Some(ls) if ls.is_finite() && ls.abs() > 1e-5 => {
            label.chars().count().saturating_sub(1) as f32 * ls
        }
        _ => 0.0,
    }
}

pub(crate) fn measure_label_width(
    label: &str,
    style: FontStyle,
    font_size: f32,
    engine: Option<&mut TextEngine>,
) -> f32 {
    if label.is_empty() {
        return 0.0;
    }
    match engine {
        Some(te) if te.has_fonts() => te.measure_width(label, style, font_size),
        _ => label.chars().count() as f32 * font_size * 0.56,
    }
}

/// Computes intrinsic `(width, height)` including padding, resolving `resource_key` against `env`.
#[must_use]
pub fn measure_view_node_with_env(
    node: &ViewNode,
    text_engine: &mut TextEngine,
    env: &ResourceEnv,
    is_rtl: bool,
) -> (f32, f32) {
    measure_view_node_inner(node, Some(text_engine), Some(env), is_rtl)
}

/// Computes realistic intrinsic `(width, height)` for a [`ViewNode`] using real
/// [`TextEngine`] advance measurements when fonts are available.
#[must_use]
pub fn measure_view_node_with_engine(node: &ViewNode, text_engine: &mut TextEngine) -> (f32, f32) {
    measure_view_node_inner(node, Some(text_engine), None, false)
}

/// Computes realistic intrinsic `(width, height)` for a [`ViewNode`] using a heuristic fallback
/// when no [`TextEngine`] is available.
#[must_use]
pub fn measure_view_node(node: &ViewNode) -> (f32, f32) {
    measure_view_node_inner(node, None, None, false)
}

fn measure_view_node_inner(
    node: &ViewNode,
    text_engine: Option<&mut TextEngine>,
    env: Option<&ResourceEnv>,
    is_rtl: bool,
) -> (f32, f32) {
    let pad = node_padding_for_dir(node, is_rtl);
    let (w, h) = measure_content(node, text_engine, env, pad);
    (w + pad.left + pad.right, h + pad.top + pad.bottom)
}

/// The layout engine adds padding after resolving content dimensions.
pub(crate) fn measure_layout_content(
    node: &ViewNode,
    text_engine: &mut TextEngine,
    env: &ResourceEnv,
    is_rtl: bool,
) -> (f32, f32) {
    let pad = node_padding_for_dir(node, is_rtl);
    measure_content(node, Some(text_engine), Some(env), pad)
}

fn measure_content(
    node: &ViewNode,
    mut text_engine: Option<&mut TextEngine>,
    env: Option<&ResourceEnv>,
    pad: astra_style_layout::Edges,
) -> (f32, f32) {
    let font_size = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
    let resolved = env
        .filter(|_| node.modifiers.resource_key.is_some())
        .map(|e| resolve_node_label(node, e));
    let raw_label = resolved.as_deref().or(node.label.as_deref()).unwrap_or("");
    use astra_widgets::WidgetKind as K;
    let kind = node.typed_kind();
    // Bypass normal text shaping for a typeset expression. An incomplete
    // expression uses the ordinary text path so its source stays editable.
    #[cfg(feature = "math")]
    if let Some(formula) = crate::math::Formula::for_node(node, raw_label) {
        return (formula.width, formula.height);
    }
    let display_label = match kind {
        K::Switch => split_bool_suffix(raw_label).0,
        K::Checkbox => split_checkbox_state(raw_label).0,
        _ => raw_label,
    };
    let (font_style, _) = resolve_font_style(
        node.modifiers.font_family.as_deref(),
        node.modifiers.font_weight,
    );
    let line_h = resolve_line_height(font_size, node.modifiers.line_height);
    let text_w = measure_label_width(
        display_label,
        font_style,
        font_size,
        text_engine.as_deref_mut(),
    );

    match kind {
        K::Text | K::Math => {
            let ls = node.modifiers.letter_spacing;
            let wrap_w = node
                .modifiers
                .width
                .or_else(|| node.modifiers.max_size.map(|[mw, _]| mw))
                .map(|mw| (mw - pad.left - pad.right).max(1.0));
            if wrap_w.is_some()
                || display_label.contains('\n')
                || node.modifiers.max_lines.is_some()
            {
                let paragraph = layout_label(
                    display_label,
                    &node.modifiers,
                    font_style,
                    font_size,
                    wrap_w.unwrap_or(f32::INFINITY),
                    None,
                    text_engine.as_deref_mut(),
                );
                (paragraph.width.max(1.), paragraph.height.max(line_h))
            } else {
                ((text_w + letter_spacing_delta(display_label, ls)).max(1.0), line_h)
            }
        }
        K::RichText => crate::ui_widgets::rich_text::measure_rich_text(
            raw_label,
            node.modifiers.line_height,
            text_engine,
        ),
        K::Button => ((text_w + 32.0).max(72.0), (line_h + 18.0).max(36.0)),
        K::DockTab => ((text_w + 20.0).max(40.0), (line_h + 8.0).max(24.0)),
        K::Switch => ((text_w + 58.0).max(52.0), 28.0),
        K::Checkbox => ((text_w + 34.0).max(28.0), 24.0),
        K::RadioGroup => {
            let max_w = if let Some(astra_widgets::ControlState::RadioGroup(r)) = node.typed_state()
            {
                let max_w = r
                    .options
                    .iter()
                    .map(|o| {
                        measure_label_width(o, font_style, font_size, text_engine.as_deref_mut())
                            + 34.0
                    })
                    .fold(28.0_f32, f32::max);
                let h = (r.options.len().max(1) as f32) * 24.0;
                return (max_w, h);
            } else {
                28.0
            };
            (max_w, 24.0)
        }
        K::Badge => {
            if display_label.is_empty() {
                (8.0, 8.0)
            } else {
                ((text_w + 14.0).max(20.0), (line_h + 6.0).max(18.0))
            }
        }
        K::Chip => ((text_w + 24.0).max(48.0), (line_h + 10.0).max(26.0)),
        K::SegmentedControl => {
            let total_w: f32 =
                if let Some(astra_widgets::ControlState::Segmented(s)) = node.typed_state() {
                    s.segments
                        .iter()
                        .map(|seg| {
                            measure_label_width(
                                seg,
                                font_style,
                                font_size,
                                text_engine.as_deref_mut(),
                            ) + 22.0
                        })
                        .sum()
                } else {
                    0.0
                };
            (total_w.max(88.0), (line_h + 12.0).max(30.0))
        }
        K::DropdownSelect => {
            let w = if let Some(astra_widgets::ControlState::Dropdown(d)) = node.typed_state() {
                let shown = d
                    .selected_index
                    .and_then(|i| d.options.get(i))
                    .map_or(d.placeholder.as_str(), String::as_str);
                measure_label_width(shown, font_style, font_size, text_engine.as_deref_mut())
            } else {
                0.0
            };
            ((w + 42.0).max(120.0), (line_h + 14.0).max(32.0))
        }
        K::DragValue => {
            let w = if let Some(astra_widgets::ControlState::DragValue(d)) = node.typed_state() {
                let shown = d.display_text();
                measure_label_width(&shown, font_style, font_size, text_engine.as_deref_mut())
            } else {
                0.0
            };
            ((w + 22.0).max(56.0), (line_h + 10.0).max(26.0))
        }
        K::RangeSlider | K::Slider => (220.0, 24.0),
        K::CircularProgress => (28.0, 28.0),
        K::Knob => (44.0, 44.0),
        K::Spinbox => {
            let w = if let Some(astra_widgets::ControlState::Spinbox(s)) = node.typed_state() {
                let shown = s.format_value();
                measure_label_width(&shown, font_style, font_size, text_engine.as_deref_mut())
            } else {
                0.0
            };
            ((w + 64.0).max(96.0), (line_h + 12.0).max(30.0))
        }
        K::Skeleton => (
            node.modifiers.width.unwrap_or(120.0),
            node.modifiers.height.unwrap_or(16.0),
        ),
        K::TabRow => {
            let total_w: f32 =
                if let Some(astra_widgets::ControlState::TabRow(t)) = node.typed_state() {
                    t.tabs
                        .iter()
                        .map(|tab| {
                            measure_label_width(
                                tab,
                                font_style,
                                font_size,
                                text_engine.as_deref_mut(),
                            ) + 28.0
                        })
                        .sum()
                } else {
                    0.0
                };
            (total_w.max(120.0), (line_h + 16.0).max(34.0))
        }
        K::ProgressBar => (220.0, 12.0),
        K::TextField => (260.0, 38.0),
        K::TextEditor => {
            let (ew, eh, _) = decode_editor_spec(raw_label);
            (ew.max(1.0), eh.max(1.0))
        }
        K::TextArea => {
            let (ew, eh, _, _, _) = crate::text_area::decode_textarea_spec(raw_label);
            (ew.max(1.0), eh.max(1.0))
        }
        K::Image => decode_image_spec(raw_label)
            .map_or((64.0, 64.0), |(_, iw, ih, _)| (iw.max(1.0), ih.max(1.0))),
        K::Spacer => (0.0, 0.0),
        K::Divider => (0.0, 1.0),
        K::VDivider => (1.0, 0.0),
        K::Icon | K::Dot => {
            let s = node.spacing.max(2.0);
            (s, s)
        }
        K::Gradient => (
            node.modifiers.width.unwrap_or(0.0),
            node.modifiers.height.unwrap_or(0.0),
        ),
        K::Canvas => (
            node.modifiers.width.unwrap_or(100.0),
            node.modifiers.height.unwrap_or(60.0),
        ),
        K::ScrollView | K::LazyColumn | K::LazyRow => {
            ScrollSpec::decode(raw_label).map_or((300.0, 200.0), |s| s.viewport_size())
        }
        _ => (0.0, 0.0),
    }
}

/// Measure a wrapping label at the width assigned by flex or grid layout.
pub(crate) fn wrapped_height(
    node: &ViewNode,
    width: f32,
    engine: &mut TextEngine,
    env: &ResourceEnv,
) -> Option<f32> {
    let modifiers = &node.modifiers;
    if modifiers.wrap == Some(false)
        || modifiers.height.is_some()
        || modifiers.height_fill
        || modifiers.max_lines == Some(1)
    {
        return None;
    }
    let font_size = modifiers.font_size.unwrap_or(14.).max(8.);
    let (style, _) = resolve_font_style(modifiers.font_family.as_deref(), modifiers.font_weight);
    let localized = modifiers
        .resource_key
        .as_ref()
        .map(|_| resolve_node_label(node, env));
    let label = localized
        .as_deref()
        .or(node.label.as_deref())
        .unwrap_or_default();
    #[cfg(feature = "math")]
    if let Some(formula) = crate::math::Formula::for_node(node, label) {
        return Some(formula.height_at(width));
    }
    let paragraph = layout_label(
        label,
        modifiers,
        style,
        font_size,
        width,
        None,
        Some(engine),
    );
    Some(paragraph.height.max(paragraph.line_height))
}
