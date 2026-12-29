//! Scroll view chrome and image widget painting extracted from [`super::paint_view_node`].

use super::{to_rgba, with_alpha};
use crate::rich_widgets::{decode_image_spec, ImageFit};
use crate::scroll::{
    paint_scroll_chrome_for_dir, paint_scroll_chrome_interactive, ScrollSpec, ScrollbarPaintState,
};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::ThemeTokens;
use astra_widgets::{ScrollState2D, ViewNode};

pub(super) struct ScrollViewPaintCtx<'a> {
    pub node: &'a ViewNode,
    pub rect: Rect,
    pub radius: f32,
    pub label: &'a str,
    pub text_col: ColorRgba,
    pub explicit_bg: Option<ColorRgba>,
    pub theme: &'a ThemeTokens,
    pub scroll_state: Option<&'a ScrollState2D>,
    pub scrollbar: Option<ScrollbarPaintState<'a>>,
    pub is_rtl: bool,
}

pub(super) fn paint_scroll_view_node(ctx: ScrollViewPaintCtx<'_>, dl: &mut DisplayList) {
    let ScrollViewPaintCtx {
        node,
        rect,
        radius,
        label,
        text_col,
        explicit_bg,
        theme,
        scroll_state,
        scrollbar,
        is_rtl,
    } = ctx;
    let Some(spec) = ScrollSpec::decode(label) else {
        return;
    };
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
        paint_scroll_chrome_interactive(rect, spec, st, theme, sb, dl);
    } else {
        paint_scroll_chrome_for_dir(rect, spec, st, theme, is_rtl, dl);
    }
    dl.push(DrawCommand::PopClip);
}

pub(super) fn paint_image_node(
    node: &ViewNode,
    rect: Rect,
    radius: f32,
    label: &str,
    dl: &mut DisplayList,
) {
    let Some((texture_id, src_w, src_h, fit)) = decode_image_spec(label) else {
        return;
    };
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
