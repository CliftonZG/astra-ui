//! Lowers the declarative `.shadow(blur, color)` modifier into a [`DrawCommand::Shadow`].
//!
//! The shadow is emitted before a view's rounded background so it reads as a soft drop
//! shadow, and it is skipped for views that paint no box background.

use crate::painter::button_colors;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::{ComputedStyle, ThemeTokens};
use astra_widgets::{ButtonStyle, ViewNode};

/// Inputs needed to decide whether `node` casts a shadow and where it lands.
pub(crate) struct ShadowInput<'a> {
    pub node: &'a ViewNode,
    pub rect: Rect,
    pub radius: f32,
    pub explicit_bg: Option<ColorRgba>,
    pub style: Option<&'a ComputedStyle>,
    pub theme: &'a ThemeTokens,
    pub hovered: bool,
}

/// Pushes a soft shadow behind `input.node`'s rounded box background when the modifier is set.
pub(crate) fn push_node_shadow(input: ShadowInput<'_>, dl: &mut DisplayList) {
    let ShadowInput {
        node,
        rect,
        radius,
        explicit_bg,
        style,
        theme,
        hovered,
    } = input;
    let Some(shadow) = node.modifiers.shadow else {
        return;
    };
    let blur = if shadow.blur.is_finite() {
        shadow.blur.max(0.0)
    } else {
        0.0
    };
    let color = ColorRgba {
        r: shadow.color[0].clamp(0.0, 1.0),
        g: shadow.color[1].clamp(0.0, 1.0),
        b: shadow.color[2].clamp(0.0, 1.0),
        a: shadow.color[3].clamp(0.0, 1.0),
    };
    if blur <= 0.0
        || color.a <= 0.0
        || !paints_box_background(node, explicit_bg, style, theme, hovered)
    {
        return;
    }
    dl.push(DrawCommand::Shadow {
        rect,
        radius,
        blur,
        color,
    });
}

/// Returns `true` when the node paints a rounded box background that can cast a shadow.
fn paints_box_background(
    node: &ViewNode,
    explicit_bg: Option<ColorRgba>,
    style: Option<&ComputedStyle>,
    theme: &ThemeTokens,
    hovered: bool,
) -> bool {
    match node.kind.as_str() {
        "Container" | "Box" | "VStack" | "HStack" | "ZStack" | "Grid" => {
            explicit_bg.is_some() || style.is_some_and(|s| s.background.a > 0.0)
        }
        "Text" => explicit_bg.is_some(),
        "Button" => {
            let preset = node
                .modifiers
                .button_style
                .unwrap_or(ButtonStyle::Secondary);
            let show_hover = hovered && node.modifiers.hover_enabled.unwrap_or(true);
            let (bg, _, _) = button_colors(preset, theme, show_hover);
            bg.a > 0.0
        }
        "Spacer" | "Divider" | "VDivider" | "Icon" | "Gradient" | "Image" | "Switch" | "Checkbox" | "Slider"
        | "ProgressBar" => false,
        _ => true,
    }
}
