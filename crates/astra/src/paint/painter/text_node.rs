//! Container, button, and text node painting helpers extracted from [`super::paint_view_node`].

use super::controls::paint_focus_ring;
use super::hover::resolve_button_colors;
use super::{to_rgba, PaintFlags};
use crate::measure::resolve_line_height;
use crate::text_layout::{
    resolve_text_align_for_dir, wrap_text_lines_with_spacing, WrapOptions,
};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{ComputedStyle, ThemeTokens};
use astra_text::{FontStyle, TextEngine};
use astra_widgets::ViewNode;

pub(super) struct TextRunStyle {
    pub font_size: f32,
    pub weight: TextWeightStyle,
    pub align: TextAlign,
    pub color: ColorRgba,
    pub letter_spacing: Option<f32>,
}

pub(super) fn push_aligned_or_tracked_text(
    dl: &mut DisplayList,
    rect: Rect,
    text: String,
    run: TextRunStyle,
) {
    if let Some(ls) = run
        .letter_spacing
        .filter(|ls| ls.is_finite() && ls.abs() > 1e-4)
    {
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

pub(super) fn paint_container_node(
    node: &ViewNode,
    rect: Rect,
    radius: f32,
    explicit_bg: Option<ColorRgba>,
    style: Option<&ComputedStyle>,
    dl: &mut DisplayList,
) {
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

pub(super) struct TextNodePaintCtx<'a> {
    pub node: &'a ViewNode,
    pub rect: Rect,
    pub radius: f32,
    pub label: &'a str,
    pub font_size: f32,
    pub font_style: FontStyle,
    pub weight: TextWeightStyle,
    pub text_col: ColorRgba,
    pub explicit_bg: Option<ColorRgba>,
    pub is_rtl: bool,
    pub text_engine: Option<&'a mut TextEngine>,
}

pub(super) fn paint_text_node(ctx: TextNodePaintCtx<'_>, dl: &mut DisplayList) {
    let TextNodePaintCtx {
        node,
        rect,
        radius,
        label,
        font_size,
        font_style,
        weight,
        text_col,
        explicit_bg,
        is_rtl,
        text_engine,
    } = ctx;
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
    let align = resolve_text_align_for_dir(node.modifiers.text_align, fallback_align, is_rtl);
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
                dl,
                inner,
                lines.into_iter().next().unwrap_or_default(),
                TextRunStyle {
                    font_size,
                    weight,
                    align,
                    color: text_col,
                    letter_spacing,
                },
            );
        } else {
            for (idx, line) in lines.into_iter().enumerate() {
                push_aligned_or_tracked_text(
                    dl,
                    Rect::new(inner.x, inner.y + idx as f32 * lh, inner.width, lh),
                    line,
                    TextRunStyle {
                        font_size,
                        weight,
                        align,
                        color: text_col,
                        letter_spacing,
                    },
                );
            }
        }
    } else {
        push_aligned_or_tracked_text(
            dl,
            inner,
            label.to_owned(),
            TextRunStyle {
                font_size,
                weight,
                align,
                color: text_col,
                letter_spacing,
            },
        );
    }
}

pub(super) struct ButtonPaintCtx<'a> {
    pub node: &'a ViewNode,
    pub rect: Rect,
    pub radius: f32,
    pub label: &'a str,
    pub font_size: f32,
    pub hover_t: f32,
    pub flags: PaintFlags,
    pub theme: &'a ThemeTokens,
}

pub(super) fn paint_button_node(ctx: ButtonPaintCtx<'_>, dl: &mut DisplayList) {
    let ButtonPaintCtx {
        node,
        rect,
        radius,
        label,
        font_size,
        hover_t,
        flags,
        theme,
    } = ctx;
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
        paint_focus_ring(rect, radius, theme, dl);
    }
}
