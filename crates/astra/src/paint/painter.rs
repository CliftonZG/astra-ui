//! Real declarative widget `DisplayList` painting for [`crate::AstraApp`].
//!
//! Intrinsic layout measurement lives in [`crate::measure`]; form controls live in
//! `controls`.

mod controls;
mod extra_controls;
mod text_field;

pub(crate) use controls::button_colors;
pub(crate) use extra_controls::{anchored_dropdown_popup_rect, compose_open_dropdown_overlays};
use controls::{
    paint_badge, paint_checkbox, paint_chip, paint_focus_ring, paint_progress_bar,
    paint_segmented_control, paint_slider, paint_split_divider, paint_switch,
};
use text_field::{paint_text_field, TextFieldPaintCtx};

use crate::measure::resolve_line_height;
pub use crate::measure::{measure_view_node, measure_view_node_with_engine};
use crate::rich_widgets::{decode_editor_spec, decode_image_spec, paint_text_editor, ImageFit};
use crate::scroll::{
    paint_scroll_chrome_for_dir, paint_scroll_chrome_interactive, ScrollSpec, ScrollbarPaintState,
};
use crate::text_layout::{
    resolve_font_style, resolve_text_align_for_dir, wrap_text_lines_with_spacing, WrapOptions,
};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{Color, ComputedStyle, ThemeTokens};
use astra_text::TextEngine;
use astra_widgets::{ButtonStyle, EditableTextState, ScrollState2D, ViewNode};
use std::cell::Cell;

thread_local! {
    static PAINT_ANIM_PHASE: Cell<f32> = const { Cell::new(0.0) };
    static PAINT_REDUCED_MOTION: Cell<bool> = const { Cell::new(false) };
}

/// Sets the active frame time (in seconds) and reduced-motion flag used by indeterminate
/// `CircularProgress`, `ProgressBar`, and `Skeleton` shimmer painters.
pub fn set_paint_animation_phase(secs: f32, reduced_motion: bool) {
    let t = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    PAINT_ANIM_PHASE.with(|c| c.set(t));
    PAINT_REDUCED_MOTION.with(|c| c.set(reduced_motion));
}

/// Returns `(phase_secs, reduced_motion)` for live paint-time animations.
#[must_use]
pub fn paint_animation_phase() -> (f32, bool) {
    (
        PAINT_ANIM_PHASE.with(Cell::get),
        PAINT_REDUCED_MOTION.with(Cell::get),
    )
}

fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn with_alpha(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a,
    }
}

/// Linearly mix `base` toward `toward` by `t` (0 = base, 1 = toward), keeping `base`'s alpha.
/// Used where a tone must contrast with the surface it sits on (e.g. an off switch track).
fn blend(base: ColorRgba, toward: ColorRgba, t: f32) -> ColorRgba {
    let t = t.clamp(0.0, 1.0);
    ColorRgba {
        r: base.r + (toward.r - base.r) * t,
        g: base.g + (toward.g - base.g) * t,
        b: base.b + (toward.b - base.b) * t,
        a: base.a,
    }
}

struct TextRunStyle {
    font_size: f32,
    weight: TextWeightStyle,
    align: TextAlign,
    color: ColorRgba,
    letter_spacing: Option<f32>,
}

fn push_aligned_or_tracked_text(
    dl: &mut DisplayList,
    rect: Rect,
    text: String,
    run: TextRunStyle,
) {
    if let Some(ls) = run.letter_spacing.filter(|ls| ls.is_finite() && ls.abs() > 1e-4) {
        dl.push(DrawCommand::TrackedTextRun {
            rect,
            text,
            font_size: run.font_size,
            style: run.weight,
            align: run.align,
            letter_spacing: ls,
            color: run.color,
        });
    } else {
        dl.push(DrawCommand::AlignedTextRun {
            rect,
            text,
            font_size: run.font_size,
            style: run.weight,
            align: run.align,
            color: run.color,
        });
    }
}

fn parse_unit_float(raw: &str, default: f32) -> f32 {
    raw.parse::<f32>()
        .ok()
        .map_or(default, |v| v.clamp(0.0, 1.0))
}

/// Per-node visual interaction state passed to [`paint_view_node`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PaintFlags {
    pub hovered: bool,
    pub focused: bool,
    /// True when focus originated from keyboard navigation or programmatic focus (`:focus-visible`).
    pub focus_visible: bool,
}

/// Bundled context passed to [`paint_view_node`].
pub struct PaintContext<'a> {
    pub style: Option<&'a ComputedStyle>,
    pub theme: &'a ThemeTokens,
    pub flags: PaintFlags,
    pub text_state: Option<&'a EditableTextState>,
    pub scroll_state: Option<&'a ScrollState2D>,
    pub text_engine: Option<&'a mut TextEngine>,
    pub resource_env: Option<&'a crate::resources::ResourceEnv>,
    pub is_rtl: bool,
}

/// Lowers a single [`ViewNode`] into real backend-agnostic [`DrawCommand`]s inside `rect`.
#[must_use]
pub fn paint_view_node(node: &ViewNode, rect: Rect, ctx: PaintContext<'_>) -> DisplayList {
    paint_view_node_with_scrollbar(node, rect, ctx, None, None)
}

fn hover_duration_secs(node: &ViewNode) -> f32 {
    node.modifiers
        .hover_style
        .and_then(|s| s.transition_secs)
        .unwrap_or(0.0)
}

#[must_use]
fn resolve_button_colors(
    node: &ViewNode,
    theme: &ThemeTokens,
    hover_t: f32,
) -> (ColorRgba, ColorRgba, Option<ColorRgba>) {
    let preset = node
        .modifiers
        .button_style
        .unwrap_or(ButtonStyle::Secondary);
    let selected = node.modifiers.selected == Some(true);
    let rest = button_colors(preset, theme, selected);
    if hover_t <= 0.0 {
        return rest;
    }
    let (mut h_bg, mut h_fg, mut h_border) = button_colors(preset, theme, true);
    let hs = node.modifiers.hover_style;
    if let Some([r, g, b, a]) = node
        .modifiers
        .hover_background
        .or_else(|| hs.and_then(|s| s.background))
    {
        h_bg = ColorRgba { r, g, b, a };
    }
    if let Some([r, g, b, a]) = hs.and_then(|s| s.foreground) {
        h_fg = ColorRgba { r, g, b, a };
    }
    if let Some([r, g, b, a]) = hs.and_then(|s| s.border) {
        h_border = Some(ColorRgba { r, g, b, a });
    }
    if let Some(op) = hs.and_then(|s| s.opacity) {
        let op = op.clamp(0.0, 1.0);
        h_bg = h_bg.scale_alpha(op);
        h_fg = h_fg.scale_alpha(op);
        h_border = h_border.map(|c| c.scale_alpha(op));
    }
    if hover_t >= 1.0 {
        return (h_bg, h_fg, h_border);
    }
    (
        super::hover_anim::lerp_color(rest.0, h_bg, hover_t),
        super::hover_anim::lerp_color(rest.1, h_fg, hover_t),
        super::hover_anim::lerp_opt_color(rest.2, h_border, hover_t),
    )
}

fn resolve_hover_context(
    node: &ViewNode,
    hovered: bool,
    text_col: ColorRgba,
    explicit_bg: Option<ColorRgba>,
) -> (bool, f32, ColorRgba, Option<ColorRgba>) {
    let hover_allowed = hovered && node.modifiers.hover_enabled.unwrap_or(true);
    let t = super::hover_anim::hover_progress(node.id.0, hover_allowed, hover_duration_secs(node));
    if t <= 0.0 {
        return (false, 0.0, text_col, explicit_bg);
    }
    let hs = node.modifiers.hover_style;
    let next_fg = hs
        .and_then(|s| s.foreground)
        .map_or(text_col, |[r, g, b, a]| {
            super::hover_anim::lerp_color(text_col, ColorRgba { r, g, b, a }, t)
        });
    let target_bg = node
        .modifiers
        .hover_background
        .or_else(|| hs.and_then(|s| s.background))
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a });
    let next_bg = match target_bg {
        Some(hb) => super::hover_anim::lerp_opt_color(explicit_bg, Some(hb), t),
        None => explicit_bg,
    };
    (hover_allowed, t, next_fg, next_bg)
}

fn apply_hover_scale(
    rect: Rect,
    hover_t: f32,
    hover_style: Option<astra_widgets::HoverStyle>,
) -> Rect {
    let Some(target_scale) = hover_style.and_then(|s| s.scale) else {
        return rect;
    };
    if hover_t <= 0.0 || !target_scale.is_finite() {
        return rect;
    }
    let eff = 1.0 + (target_scale.clamp(0.5, 2.0) - 1.0) * hover_t;
    let dw = rect.width * (eff - 1.0);
    let dh = rect.height * (eff - 1.0);
    Rect::new(
        rect.x - dw * 0.5,
        rect.y - dh * 0.5,
        rect.width + dw,
        rect.height + dh,
    )
}

fn apply_hover_post_overrides(
    dl: &mut DisplayList,
    start: usize,
    rect: Rect,
    radius: f32,
    kind: &astra_widgets::WidgetKind,
    ctx: (f32, bool, Option<astra_widgets::HoverStyle>, &ThemeTokens),
) {
    use astra_widgets::WidgetKind as K;
    let (hover_t, focused, hover_style, theme) = ctx;
    if hover_t <= 0.0 || matches!(kind, K::Button | K::DockTab) {
        return;
    }
    let explicit_border = hover_style.and_then(|s| s.border);
    let border_col = explicit_border
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a })
        .or_else(|| {
            let is_text_input = matches!(kind, K::TextField | K::TextEditor | K::TextArea);
            (is_text_input && !focused).then(|| with_alpha(to_rgba(theme.accent), 0.45))
        });
    if let Some(color) = super::hover_anim::lerp_opt_color(None, border_col, hover_t) {
        dl.push(DrawCommand::RoundedBorder {
            rect,
            radius,
            width: 1.0,
            color,
        });
    }
    if let Some(op) = hover_style.and_then(|s| s.opacity) {
        let target_op = op.clamp(0.0, 1.0);
        let eff_op = 1.0 + (target_op - 1.0) * hover_t;
        for cmd in &mut dl.commands[start..] {
            *cmd = cmd.scale_opacity(eff_op);
        }
    }
}

pub(crate) fn paint_view_node_with_scrollbar(
    node: &ViewNode,
    rect: Rect,
    ctx: PaintContext<'_>,
    scrollbar: Option<ScrollbarPaintState<'_>>,
    canvas_painters: Option<&crate::ui_widgets::canvas_paint::CanvasPainterMap>,
) -> DisplayList {
    let PaintContext {
        style,
        theme,
        flags,
        text_state,
        scroll_state,
        text_engine,
        resource_env,
        is_rtl,
    } = ctx;
    let mut dl = DisplayList::new();
    let radius = node
        .modifiers
        .corner_radius
        .or_else(|| style.map(|s| s.corner_radius))
        .unwrap_or(8.0);
    let font_size = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
    let (font_style, weight) = resolve_font_style(
        node.modifiers.font_family.as_deref(),
        node.modifiers.font_weight,
    );
    let text_col = node
        .modifiers
        .foreground
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a })
        .unwrap_or_else(|| to_rgba(theme.foreground));
    let explicit_bg = node
        .modifiers
        .background
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a });
    let resolved_label = resource_env.and_then(|env| {
        node.modifiers
            .resource_key
            .is_some()
            .then(|| crate::resources::resolve_node_label(node, env))
    });
    let label = resolved_label
        .as_deref()
        .or(node.label.as_deref())
        .unwrap_or("");
    use astra_widgets::WidgetKind as K;
    let kind = node.typed_kind();
    let (hover_active, hover_t, text_col, explicit_bg) =
        resolve_hover_context(node, flags.hovered, text_col, explicit_bg);
    let rect = apply_hover_scale(rect, hover_t, node.modifiers.hover_style);
    crate::shadow::push_node_shadow(
        crate::shadow::ShadowInput {
            node,
            rect,
            radius,
            explicit_bg,
            style,
            theme,
            hovered: flags.hovered,
        },
        &mut dl,
    );
    let cmd_start = dl.commands.len();
    match &kind {
        K::Spacer | K::DragWindowArea | K::DragResizeWindowArea => {}
        K::Divider => {
            let y = rect.y + 0.5;
            dl.push(DrawCommand::Hairline {
                x0: rect.x,
                y0: y,
                x1: rect.x + rect.width,
                y1: y,
                color: text_col,
            });
        }
        K::VDivider => {
            let x = rect.x + 0.5;
            dl.push(DrawCommand::Hairline {
                x0: x,
                y0: rect.y,
                x1: x,
                y1: rect.y + rect.height,
                color: text_col,
            });
        }
        K::SplitDivider => paint_split_divider(
            rect,
            label,
            if hover_active { to_rgba(theme.accent) } else { text_col },
            &mut dl,
        ),
        K::Icon => {
            let icon_rect = match (node.modifiers.font_size, text_engine.as_deref()) {
                (Some(paired_size), Some(engine)) => {
                    let fm = engine.font_metrics(font_style, paired_size.max(8.0));
                    Rect::new(
                        rect.x,
                        rect.y + fm.optical_center_offset(),
                        rect.width,
                        rect.height,
                    )
                }
                _ => rect,
            };
            dl.push(DrawCommand::Icon {
                rect: icon_rect,
                name: label.to_owned(),
                color: text_col,
            });
        }
        K::Canvas => {
            crate::ui_widgets::canvas_paint::paint_canvas_with_registry(
                label,
                rect,
                canvas_painters,
                &mut dl,
            );
        }
        K::Gradient => {
            if let Some(cmd) = crate::ui_widgets::gradient::decode_gradient_command(label, rect, radius) {
                dl.push(cmd);
            }
        }
        K::Dot => dl.push(DrawCommand::RoundedRect {
            rect,
            radius: rect.width.min(rect.height) * 0.5,
            color: explicit_bg.unwrap_or(text_col),
        }),
        K::ScrollView | K::LazyColumn | K::LazyRow => {
            if let Some(spec) = ScrollSpec::decode(label) {
                let default_state = ScrollState2D::new();
                let st = scroll_state.unwrap_or(&default_state);
                // An explicit background (transparent included) replaces the default card look,
                // so an app can lay a scroll view flush on its own surface.
                if let Some(bg) = explicit_bg {
                    if bg.a > 0.0 {
                        dl.push(DrawCommand::RoundedRect {
                            rect,
                            radius,
                            color: bg,
                        });
                    }
                    if let Some((bw, [r, g, b, a])) = node.modifiers.border {
                        if bw > 0.0 && a > 0.0 {
                            dl.push(DrawCommand::RoundedBorder {
                                rect,
                                radius,
                                width: bw,
                                color: ColorRgba { r, g, b, a },
                            });
                        }
                    }
                } else {
                    dl.push(DrawCommand::RoundedRect {
                        rect,
                        radius,
                        color: with_alpha(to_rgba(theme.surface), 0.72),
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect,
                        radius,
                        width: 1.0,
                        color: with_alpha(text_col, 0.14),
                    });
                }
                dl.push(DrawCommand::PushClip { rect });
                if let Some(sb) = scrollbar {
                    paint_scroll_chrome_interactive(rect, spec, st, theme, sb, &mut dl);
                } else {
                    paint_scroll_chrome_for_dir(rect, spec, st, theme, is_rtl, &mut dl);
                }
                dl.push(DrawCommand::PopClip);
            }
        }
        K::Image => {
            if let Some((texture_id, src_w, src_h, fit)) = decode_image_spec(label) {
                let dst = fit.fit_rect(src_w, src_h, rect);
                let clip = matches!(fit, ImageFit::Cover);
                if clip {
                    dl.push(DrawCommand::PushClip { rect });
                }
                let tint = node.modifiers.foreground.map_or(
                    ColorRgba {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                    |[r, g, b, a]| ColorRgba { r, g, b, a },
                );
                dl.push(DrawCommand::RoundedImage {
                    rect: dst,
                    radius,
                    texture_id,
                    tint,
                });
                if clip {
                    dl.push(DrawCommand::PopClip);
                }
            }
        }
        K::ContextMenu | K::Popover | K::Tooltip | K::Dialog | K::AlertDialog => {
            crate::paint::overlay_render::paint_overlay_widget(
                rect, label, font_size, text_col, theme, &mut dl,
            );
        }
        K::TextEditor => {
            let (_, _, placeholder) = decode_editor_spec(label);
            paint_text_editor(rect, placeholder, text_state, flags.focused, theme, &mut dl);
        }
        K::TextArea => {
            crate::text_area::paint_text_area(
                crate::text_area::TextAreaPaintCtx {
                    node,
                    rect,
                    radius,
                    raw_label: label,
                    text_col,
                    explicit_bg,
                    focused: flags.focused,
                    theme,
                    text_state,
                    text_engine,
                },
                &mut dl,
            );
        }
        K::Container
        | K::Box
        | K::VStack
        | K::HStack
        | K::ZStack
        | K::Grid
        | K::Dock
        | K::DockPane
        | K::Scaffold
        | K::NavigationRail
        | K::NavigationDrawer
        | K::ModalBottomSheet
        | K::DockTabBar
        | K::DockTabItem => {
            let bg = explicit_bg.or_else(|| {
                style
                    .filter(|s| s.background.a > 0.0)
                    .map(|s| to_rgba(s.background))
            });
            if let Some(blur_radius) = node.modifiers.glass_blur {
                let tint = bg.unwrap_or(ColorRgba {
                    r: 0.08,
                    g: 0.10,
                    b: 0.14,
                    a: 0.55,
                });
                dl.push(DrawCommand::BackdropSurface {
                    rect,
                    radius,
                    material: astra_render::effects::BackdropMaterial::Frosted {
                        tint,
                        blur_radius: blur_radius.max(0.0),
                        saturation: 1.2,
                        rim_light: 0.25,
                    },
                    policy: astra_render::effects::EffectPolicy::default(),
                });
            } else if let Some(color) = bg {
                dl.push(DrawCommand::RoundedRect {
                    rect,
                    radius,
                    color,
                });
            }
            if let Some((bw, [r, g, b, a])) = node.modifiers.border {
                if bw > 0.0 && a > 0.0 {
                    dl.push(DrawCommand::RoundedBorder {
                        rect,
                        radius,
                        width: bw,
                        color: ColorRgba { r, g, b, a },
                    });
                }
            }
        }
        K::Text => {
            let pad = crate::reconcile::node_padding_for_dir(node, is_rtl);
            let inner = Rect::new(
                rect.x + pad.left,
                rect.y + pad.top,
                (rect.width - pad.left - pad.right).max(0.0),
                (rect.height - pad.top - pad.bottom).max(0.0),
            );
            let fallback_align = if let Some(color) = explicit_bg {
                dl.push(DrawCommand::RoundedRect {
                    rect,
                    radius,
                    color,
                });
                TextAlign::Center
            } else if is_rtl {
                TextAlign::End
            } else {
                TextAlign::Start
            };
            let align =
                resolve_text_align_for_dir(node.modifiers.text_align, fallback_align, is_rtl);
            let letter_spacing = node.modifiers.letter_spacing;
            let multiline = node.modifiers.wrap == Some(true)
                || label.contains('\n')
                || node.modifiers.max_lines.is_some()
                || node.modifiers.ellipsis;
            if multiline {
                let max_width = if node.modifiers.wrap == Some(false) {
                    f32::INFINITY
                } else {
                    inner.width.max(1.0)
                };
                let lines = wrap_text_lines_with_spacing(
                    label,
                    WrapOptions {
                        max_width,
                        font_size,
                        style: font_style,
                        max_lines: node.modifiers.max_lines,
                        ellipsis: node.modifiers.ellipsis,
                    },
                    letter_spacing.unwrap_or(0.0),
                    text_engine,
                );
                let lh = resolve_line_height(font_size, node.modifiers.line_height);
                if lines.len() == 1 && node.modifiers.wrap != Some(true) {
                    push_aligned_or_tracked_text(
                        &mut dl,
                        inner,
                        lines.into_iter().next().unwrap_or_default(),
                        TextRunStyle { font_size, weight, align, color: text_col, letter_spacing },
                    );
                } else {
                    for (idx, line) in lines.into_iter().enumerate() {
                        push_aligned_or_tracked_text(
                            &mut dl,
                            Rect::new(inner.x, inner.y + idx as f32 * lh, inner.width, lh),
                            line,
                            TextRunStyle { font_size, weight, align, color: text_col, letter_spacing },
                        );
                    }
                }
            } else {
                push_aligned_or_tracked_text(
                    &mut dl,
                    inner,
                    label.to_owned(),
                    TextRunStyle { font_size, weight, align, color: text_col, letter_spacing },
                );
            }
        }
        K::RichText => {
            let pad = crate::reconcile::node_padding_for_dir(node, is_rtl);
            let inner = Rect::new(
                rect.x + pad.left,
                rect.y + pad.top,
                (rect.width - pad.left - pad.right).max(0.0),
                (rect.height - pad.top - pad.bottom).max(0.0),
            );
            crate::ui_widgets::rich_text::paint_rich_text(label, inner, text_col, &mut dl);
        }
        K::Button | K::DockTab => {
            let btn_radius = node.modifiers.corner_radius.unwrap_or(theme.button_radius);
            let (bg, fg, border) = resolve_button_colors(node, theme, hover_t);
            if bg.a > 0.0 {
                dl.push(DrawCommand::RoundedRect {
                    rect,
                    radius: btn_radius,
                    color: bg,
                });
            }
            if let Some(bc) = border {
                dl.push(DrawCommand::RoundedBorder {
                    rect,
                    radius: btn_radius,
                    width: 1.0,
                    color: bc,
                });
            }
            dl.push(DrawCommand::AlignedTextRun {
                rect,
                text: label.to_owned(),
                font_size,
                style: TextWeightStyle::SansMedium,
                align: TextAlign::Center,
                color: fg,
            });
            if flags.focus_visible {
                paint_focus_ring(rect, radius, theme, &mut dl);
            }
        }
        K::Switch => paint_switch(
            rect,
            label,
            font_size,
            text_col,
            hover_active,
            is_rtl,
            theme,
            &mut dl,
        ),
        K::Checkbox => paint_checkbox(
            rect,
            label,
            font_size,
            text_col,
            hover_active || flags.focus_visible,
            is_rtl,
            theme,
            &mut dl,
        ),
        K::Slider => paint_slider(
            rect,
            label,
            hover_active || flags.focus_visible,
            is_rtl,
            theme,
            &mut dl,
        ),
        K::Badge => paint_badge(rect, label, font_size, explicit_bg, text_col, theme, &mut dl),
        K::Chip => paint_chip(
            rect,
            label,
            font_size,
            explicit_bg,
            text_col,
            node.modifiers.selected.unwrap_or(false),
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::SegmentedControl => paint_segmented_control(
            rect,
            label,
            font_size,
            text_col,
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::RadioGroup => extra_controls::paint_radio_group(
            rect,
            label,
            font_size,
            text_col,
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::CircularProgress => {
            extra_controls::paint_circular_progress(rect, label, text_col, theme, &mut dl)
        }
        K::DropdownSelect => extra_controls::paint_dropdown_select(
            rect,
            label,
            font_size,
            text_col,
            hover_active || flags.focus_visible,
            is_rtl,
            theme,
            &mut dl,
        ),
        K::Skeleton => extra_controls::paint_skeleton(rect, radius, text_col, theme, &mut dl),
        K::DragValue => extra_controls::paint_drag_value(
            rect,
            label,
            font_size,
            text_col,
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::RangeSlider => extra_controls::paint_range_slider(
            rect,
            label,
            text_col,
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::Knob => extra_controls::paint_knob(
            rect,
            label,
            text_col,
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::Spinbox => extra_controls::paint_spinbox(
            rect,
            label,
            font_size,
            text_col,
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::TabRow => extra_controls::paint_tab_row(
            rect,
            label,
            font_size,
            text_col,
            hover_active || flags.focus_visible,
            theme,
            &mut dl,
        ),
        K::ProgressBar => paint_progress_bar(rect, label, is_rtl, theme, &mut dl),
        K::TextField => paint_text_field(
            TextFieldPaintCtx {
                node,
                rect,
                radius,
                label,
                font_size,
                font_style,
                weight,
                text_col,
                explicit_bg,
                focused: flags.focused,
                is_rtl,
                theme,
                text_state,
                text_engine,
            },
            &mut dl,
        ),
        _ => {
            let bg = style.map_or(to_rgba(theme.surface), |s| to_rgba(s.background));
            dl.push(DrawCommand::RoundedRect {
                rect,
                radius,
                color: bg,
            });
        }
    }
    apply_hover_post_overrides(
        &mut dl,
        cmd_start,
        rect,
        radius,
        &kind,
        (hover_t, flags.focused, node.modifiers.hover_style, theme),
    );
    if flags.focus_visible
        && !matches!(
            kind,
            K::Button | K::DockTab | K::TextField | K::TextEditor | K::TextArea | K::SplitDivider
        )
        && (kind.is_focusable_control()
            || node
                .modifiers
                .role
                .is_some_and(astra_widgets::SemanticsRoleTag::is_interactive))
    {
        paint_focus_ring(rect, radius, theme, &mut dl);
    }
    dl
}
