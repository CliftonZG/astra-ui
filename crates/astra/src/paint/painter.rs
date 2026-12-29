//! Real declarative widget `DisplayList` painting for [`crate::AstraApp`].
//!
//! Intrinsic layout measurement lives in [`crate::measure`]; form controls live in
//! `controls`.

mod common;
mod controls;
mod controls_extra;
mod extra_controls;
mod hover;
mod surface;
mod text_field;
mod text_node;

use hover::{apply_hover_post_overrides, apply_hover_scale, resolve_hover_context};
use surface::{paint_image_node, paint_scroll_view_node, ScrollViewPaintCtx};
use text_node::{
    paint_button_node, paint_container_node, paint_text_node, ButtonPaintCtx, TextNodePaintCtx,
};

pub use common::{paint_animation_phase, set_paint_animation_phase};
use common::{blend, parse_unit_float, to_rgba, with_alpha};
pub(crate) use controls::button_colors;
pub(crate) use extra_controls::{anchored_dropdown_popup_rect, compose_open_dropdown_overlays};
use controls::{
    paint_checkbox, paint_focus_ring, paint_progress_bar, paint_slider, paint_switch,
};
use controls_extra::{paint_badge, paint_chip, paint_segmented_control, paint_split_divider};
use text_field::{paint_text_field, TextFieldPaintCtx};

pub use crate::measure::{measure_view_node, measure_view_node_with_engine};
use crate::rich_widgets::{decode_editor_spec, paint_text_editor};
use crate::scroll::ScrollbarPaintState;
use crate::text_layout::resolve_font_style;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::{ComputedStyle, ThemeTokens};
use astra_text::TextEngine;
use astra_widgets::{EditableTextState, ScrollState2D, ViewNode};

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
        K::ScrollView | K::LazyColumn | K::LazyRow => paint_scroll_view_node(
            ScrollViewPaintCtx {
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
            },
            &mut dl,
        ),
        K::Image => paint_image_node(node, rect, radius, label, &mut dl),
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
        | K::DockTabItem => paint_container_node(node, rect, radius, explicit_bg, style, &mut dl),
        K::Text => paint_text_node(
            TextNodePaintCtx {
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
            },
            &mut dl,
        ),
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
        K::Button | K::DockTab => paint_button_node(
            ButtonPaintCtx {
                node,
                rect,
                radius,
                label,
                font_size,
                hover_t,
                flags,
                theme,
            },
            &mut dl,
        ),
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
