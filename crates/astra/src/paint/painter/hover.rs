//! Hover transition color, scale, border, and opacity helpers for [`super::paint_view_node`].

use super::controls::button_colors;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::ThemeTokens;
use astra_widgets::{ButtonStyle, HoverStyle, ViewNode, WidgetKind};

fn hover_duration_secs(node: &ViewNode) -> f32 {
    node.modifiers
        .hover_style
        .and_then(|s| s.transition_secs)
        .unwrap_or(0.0)
}

#[must_use]
pub(super) fn resolve_button_colors(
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
        super::super::hover_anim::lerp_color(rest.0, h_bg, hover_t),
        super::super::hover_anim::lerp_color(rest.1, h_fg, hover_t),
        super::super::hover_anim::lerp_opt_color(rest.2, h_border, hover_t),
    )
}

pub(super) fn resolve_hover_context(
    node: &ViewNode,
    hovered: bool,
    text_col: ColorRgba,
    explicit_bg: Option<ColorRgba>,
) -> (bool, f32, ColorRgba, Option<ColorRgba>) {
    let hover_allowed = hovered && node.modifiers.hover_enabled.unwrap_or(true);
    let t = super::super::hover_anim::hover_progress(
        node.id.0,
        hover_allowed,
        hover_duration_secs(node),
    );
    if t <= 0.0 {
        return (false, 0.0, text_col, explicit_bg);
    }
    let hs = node.modifiers.hover_style;
    let next_fg = hs
        .and_then(|s| s.foreground)
        .map_or(text_col, |[r, g, b, a]| {
            super::super::hover_anim::lerp_color(text_col, ColorRgba { r, g, b, a }, t)
        });
    let target_bg = node
        .modifiers
        .hover_background
        .or_else(|| hs.and_then(|s| s.background))
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a });
    let next_bg = match target_bg {
        Some(hb) => super::super::hover_anim::lerp_opt_color(explicit_bg, Some(hb), t),
        None => explicit_bg,
    };
    (hover_allowed, t, next_fg, next_bg)
}

pub(super) fn apply_hover_scale(
    rect: Rect,
    hover_t: f32,
    hover_style: Option<HoverStyle>,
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

pub(super) fn apply_hover_post_overrides(
    dl: &mut DisplayList,
    start: usize,
    rect: Rect,
    radius: f32,
    kind: &WidgetKind,
    ctx: (f32, bool, Option<HoverStyle>, &ThemeTokens),
) {
    use WidgetKind as K;
    let (hover_t, focused, hover_style, theme) = ctx;
    if hover_t <= 0.0 || matches!(kind, K::Button | K::DockTab) {
        return;
    }
    let explicit_border = hover_style.and_then(|s| s.border);
    let border_col = explicit_border
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a })
        .or_else(|| {
            let is_text_input = matches!(kind, K::TextField | K::TextEditor | K::TextArea);
            (is_text_input && !focused).then(|| super::with_alpha(super::to_rgba(theme.accent), 0.45))
        });
    if let Some(color) = super::super::hover_anim::lerp_opt_color(None, border_col, hover_t) {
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
