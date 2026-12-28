//! Figma-class Vector Design Studio GUI:
//! - Hierarchical Layer Tree (Frames, AutoLayout, Components, Instances, Masks, Booleans)
//! - Design Properties Inspector (Transform, Auto-Layout, Fill/Stroke/Effect stacks)
//! - Canvas Rulers, Smart Distance Measurement Guides, and HSV Color Wheel painter

use crate::ui::{button, container, divider, hstack, text, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Category of a layer in a Figma-style design document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignLayerKind {
    Frame,
    AutoLayout,
    Group,
    Component,
    Instance,
    Vector,
    Text,
    Mask,
    BooleanUnion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Difference,
}

/// Auto-Layout properties attached to a Frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoLayoutProps {
    pub horizontal: bool,
    pub gap: f32,
    pub padding_x: f32,
    pub padding_y: f32,
}

/// Visual fill or stroke entry inside a layer's Inspector stack.
#[derive(Debug, Clone, PartialEq)]
pub struct PaintLayer {
    pub color: Color,
    pub opacity: f32,
    pub visible: bool,
}

/// Single node inside a Figma-style layer hierarchy.
#[derive(Debug, Clone)]
pub struct DesignLayer {
    pub id: u64,
    pub name: String,
    pub kind: DesignLayerKind,
    pub depth: usize,
    pub bounds: Rect,
    pub rotation_deg: f32,
    pub corner_radius: f32,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub visible: bool,
    pub locked: bool,
    pub selected: bool,
    pub auto_layout: Option<AutoLayoutProps>,
    pub fills: Vec<PaintLayer>,
    pub strokes: Vec<PaintLayer>,
}

/// Renders the Figma-style left Layer Tree panel.
#[must_use]
pub fn figma_layer_tree_view(layers: &[DesignLayer], theme: &ThemeTokens) -> ViewNode {
    let mut col = vstack(4.0)
        .push(text("Layers").font_size(12.5))
        .push(divider());

    for layer in layers {
        let glyph = match layer.kind {
            DesignLayerKind::Frame => "#",
            DesignLayerKind::AutoLayout => "⊞",
            DesignLayerKind::Group => "⬚",
            DesignLayerKind::Component => "❖",
            DesignLayerKind::Instance => "◇",
            DesignLayerKind::Vector => "✎",
            DesignLayerKind::Text => "T",
            DesignLayerKind::Mask => "◐",
            DesignLayerKind::BooleanUnion => "∪",
        };
        let bg = if layer.selected {
            Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.22)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };
        let indent = "  ".repeat(layer.depth.min(6));
        let lock = if layer.locked { " [L]" } else { "" };
        let vis = if layer.visible { "" } else { " (hidden)" };
        col = col.push(
            container(text(format!("{indent}{glyph} {}{lock}{vis}", layer.name)).font_size(12.0))
                .pad(5.0)
                .rounded(5.0)
                .background(bg),
        );
    }

    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(10.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders the Figma-style right Properties Inspector for the active layer.
#[must_use]
pub fn figma_inspector_view(layer: &DesignLayer, theme: &ThemeTokens) -> ViewNode {
    let mut col = vstack(8.0)
        .push(text(format!("Inspector • {}", layer.name)).font_size(13.0))
        .push(divider())
        .push(
            hstack(8.0)
                .push(text(format!("X: {:.0}", layer.bounds.x)).font_size(11.5))
                .push(text(format!("Y: {:.0}", layer.bounds.y)).font_size(11.5))
                .push(text(format!("W: {:.0}", layer.bounds.width)).font_size(11.5))
                .push(text(format!("H: {:.0}", layer.bounds.height)).font_size(11.5)),
        )
        .push(
            hstack(8.0)
                .push(text(format!("Rot: {:.1}°", layer.rotation_deg)).font_size(11.5))
                .push(text(format!("Radius: {:.0}", layer.corner_radius)).font_size(11.5))
                .push(text(format!("Opacity: {:.0}%", layer.opacity * 100.0)).font_size(11.5)),
        );

    if let Some(al) = layer.auto_layout {
        let dir = if al.horizontal { "Horizontal →" } else { "Vertical ↓" };
        col = col.push(divider()).push(
            text(format!(
                "Auto Layout: {dir} • Gap {:.0} • Pad {:.0}/{:.0}",
                al.gap, al.padding_x, al.padding_y
            ))
            .font_size(11.5),
        );
    }

    col = col
        .push(divider())
        .push(
            hstack(8.0)
                .push(text(format!("Fills ({})", layer.fills.len())).font_size(12.0))
                .push(button("+").style(ButtonStyle::Ghost)),
        )
        .push(
            hstack(8.0)
                .push(text(format!("Strokes ({})", layer.strokes.len())).font_size(12.0))
                .push(button("+").style(ButtonStyle::Ghost)),
        );

    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(10.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Paints Figma-style top & left pixel rulers and red Alt-hover distance guides onto [`DrawCtx`].
pub fn paint_design_rulers_and_distance(
    ctx: &mut DrawCtx<'_>,
    a: Rect,
    b: Rect,
    theme: &ThemeTokens,
) {
    // Top & left ruler strips
    ctx.rounded_rect(0.0, 0.0, ctx.rect.width, 20.0, 0.0, theme.surface);
    ctx.rounded_rect(0.0, 0.0, 20.0, ctx.rect.height, 0.0, theme.surface);
    let mut x = 40.0;
    while x < ctx.rect.width {
        ctx.hairline(x, 12.0, x, 20.0, theme.foreground);
        x += 40.0;
    }
    let mut y = 40.0;
    while y < ctx.rect.height {
        ctx.hairline(12.0, y, 20.0, y, theme.foreground);
        y += 40.0;
    }

    // Horizontal smart measurement indicator between `a` and `b`
    let gap_x = (b.x - (a.x + a.width)).max(0.0);
    if gap_x > 0.5 {
        let mid_y = (a.y + a.height * 0.5 + b.y + b.height * 0.5) * 0.5;
        let guide_col = Color::rgba(0.98, 0.28, 0.36, 0.95);
        ctx.line(a.x + a.width, mid_y, b.x, mid_y, 1.5, guide_col);
        ctx.text(
            a.x + a.width + gap_x * 0.5 - 14.0,
            mid_y - 16.0,
            36.0,
            14.0,
            format!("{gap_x:.0}"),
            10.5,
            guide_col,
        );
    }
}

/// Paints an interactive segmented HSV Color Wheel onto [`DrawCtx`].
pub fn paint_color_wheel(ctx: &mut DrawCtx<'_>, cx: f32, cy: f32, radius: f32, hue_deg: f32) {
    let steps = 24usize;
    for i in 0..steps {
        let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let col = hsv_to_rgba((i as f32 / steps as f32) * 360.0, 0.85, 0.95);
        ctx.circle(cx + radius * a.cos(), cy + radius * a.sin(), 6.0, col);
    }
    let sel_rad = hue_deg.to_radians();
    ctx.circle(
        cx + radius * sel_rad.cos(),
        cy + radius * sel_rad.sin(),
        8.0,
        Color::rgba(1.0, 1.0, 1.0, 0.95),
    );
}

fn hsv_to_rgba(h: f32, s: f32, v: f32) -> Color {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h as u32) % 360 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color::rgba(r + m, g + m, b + m, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::DisplayList;

    #[test]
    fn figma_layer_tree_inspector_rulers_and_color_wheel() {
        let theme = ThemeTokens::dark();
        let layer = DesignLayer {
            id: 1,
            name: "Hero Card".into(),
            kind: DesignLayerKind::AutoLayout,
            depth: 1,
            bounds: Rect::new(40.0, 40.0, 220.0, 140.0),
            rotation_deg: 0.0,
            corner_radius: 12.0,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            visible: true,
            locked: false,
            selected: true,
            auto_layout: Some(AutoLayoutProps { horizontal: false, gap: 12.0, padding_x: 16.0, padding_y: 16.0 }),
            fills: vec![PaintLayer { color: theme.surface, opacity: 1.0, visible: true }],
            strokes: vec![],
        };
        let _tree = figma_layer_tree_view(std::slice::from_ref(&layer), &theme);
        let _insp = figma_inspector_view(&layer, &theme);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 500.0, 320.0), &mut dl, None);
            paint_design_rulers_and_distance(&mut ctx, layer.bounds, Rect::new(300.0, 40.0, 120.0, 140.0), &theme);
            paint_color_wheel(&mut ctx, 420.0, 220.0, 44.0, 210.0);
        }
        assert!(!dl.is_empty());
    }
}
