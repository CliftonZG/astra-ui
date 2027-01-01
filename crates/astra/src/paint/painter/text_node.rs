//! Container, button, and text node painting helpers extracted from [`super::paint_view_node`].

use super::controls::paint_focus_ring;
use super::hover::resolve_button_colors;
use super::{to_rgba, PaintFlags};
use crate::text_layout::{layout_label, resolve_text_align_for_dir};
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
    #[cfg(feature = "math")]
    if let Some(formula) = crate::math::Formula::for_node(node, label) {
        crate::math::paint_in(dl, &formula, inner, align, text_col);
        return;
    }
    let paragraph = layout_label(
        label,
        &node.modifiers,
        font_style,
        font_size,
        inner.width,
        Some(inner.height),
        text_engine,
    );
    let single_line = paragraph.lines.len() == 1 && node.modifiers.wrap != Some(true);
    let lh = paragraph.line_height;
    for (idx, line) in paragraph.lines.into_iter().enumerate() {
        let bounds = if single_line {
            inner
        } else {
            Rect::new(inner.x, inner.y + idx as f32 * lh, inner.width, lh)
        };
        push_aligned_or_tracked_text(
            dl,
            bounds,
            line.text,
            TextRunStyle {
                font_size,
                weight,
                align,
                color: text_col,
                letter_spacing: node.modifiers.letter_spacing,
            },
        );
    }
}

pub(super) struct ButtonPaintCtx<'a> {
    pub node: &'a ViewNode,
    pub rect: Rect,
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
    let align = resolve_text_align_for_dir(node.modifiers.text_align, TextAlign::Center, false);
    let text_rect = if align == TextAlign::Center {
        rect
    } else {
        let (pad_left, pad_right) = if let Some([_, right, _, left]) = node.modifiers.padding_edges
        {
            (left.max(0.0), right.max(0.0))
        } else {
            let p = node.modifiers.padding.unwrap_or(8.0).max(0.0);
            (p, p)
        };
        Rect {
            x: rect.x + pad_left,
            y: rect.y,
            width: (rect.width - pad_left - pad_right).max(0.0),
            height: rect.height,
        }
    };
    let fg = node
        .modifiers
        .foreground
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a })
        .unwrap_or(fg);
    let weight = match node.modifiers.font_weight {
        Some(astra_widgets::FontWeightMode::Bold) => TextWeightStyle::SansBold,
        Some(astra_widgets::FontWeightMode::SemiBold) => TextWeightStyle::SansSemiBold,
        Some(astra_widgets::FontWeightMode::Medium) => TextWeightStyle::SansMedium,
        Some(astra_widgets::FontWeightMode::Light | astra_widgets::FontWeightMode::Italic | astra_widgets::FontWeightMode::Regular) => {
            TextWeightStyle::Sans
        }
        None => {
            if matches!(node.modifiers.button_style, Some(astra_widgets::ButtonStyle::Ghost)) {
                TextWeightStyle::Sans
            } else {
                TextWeightStyle::SansMedium
            }
        }
    };
    dl.push(DrawCommand::PushClip { rect: text_rect });
    dl.push(DrawCommand::AlignedTextRun {
        rect: text_rect,
        text: label.to_owned(),
        font_size,
        style: weight,
        align,
        color: fg,
    });
    dl.push(DrawCommand::PopClip);
    if flags.focus_visible {
        paint_focus_ring(rect, btn_radius, theme, dl);
    }
}
