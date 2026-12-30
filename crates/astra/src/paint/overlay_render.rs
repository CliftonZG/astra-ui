//! Overlay composition, layout, hit-testing, and keyboard navigation for [`crate::AstraApp`].

use crate::events::{EventOutcome, KeyMods, PointerButton};
use crate::measure::{measure_layout_content, wrapped_height};
use crate::hit_test::HitTestTree;
use crate::overlays::{paint_overlay_scrim, OverlayEntry, OverlayStack};
use crate::painter::{paint_view_node, PaintContext, PaintFlags};
use crate::reconcile::build_layout;
use crate::resources::ResourceEnv;
use crate::AstraApp;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{Constraints, LayoutTree, ThemeTokens};
use astra_text::TextEngine;
use astra_widgets::ViewNode;

/// Hit-test target collected from the topmost mounted [`crate::overlays::OverlayEntry`].
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayHitTarget {
    pub overlay_id: String,
    pub node_id: u64,
    pub rect: Rect,
    pub action: Option<String>,
    pub on_right_click: Option<String>,
    pub on_middle_click: Option<String>,
    pub on_double_click: Option<String>,
    pub enabled: bool,
    pub focusable: bool,
}

impl OverlayHitTarget {
    #[must_use]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.rect.x
            && x <= self.rect.x + self.rect.width
            && y >= self.rect.y
            && y <= self.rect.y + self.rect.height
    }
}

/// Composites all active overlays bottom-to-top onto `composed` and collects hit targets
/// for the topmost overlay.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compose_overlays(
    overlays: &OverlayStack,
    viewport: Rect,
    theme: &ThemeTokens,
    resource_env: &ResourceEnv,
    text_engine: &mut TextEngine,
    focused_index: Option<usize>,
    out_targets: &mut Vec<OverlayHitTarget>,
    composed: &mut DisplayList,
) {
    out_targets.clear();
    let entries = overlays.entries();
    let last_idx = entries.len().saturating_sub(1);
    for (idx, entry) in entries.iter().enumerate() {
        if entry.modal_scrim {
            composed
                .commands
                .extend(paint_overlay_scrim(viewport, theme).commands);
        }
        paint_overlay_chrome(entry.rect, theme, composed);

        let mut layout = LayoutTree::new();
        layout.set_rtl(resource_env.is_rtl());
        insert_overlay_layout(&entry.content, None, &mut layout, text_engine, resource_env);
        let mut nodes = std::collections::BTreeMap::new();
        crate::reconcile::collect_nodes(&entry.content, &mut nodes);
        layout.compute_layout_with_measure(
            entry.content.id.0,
            Constraints {
                max_width: entry.rect.width.max(1.0),
                max_height: entry.rect.height.max(1.0),
            },
            |id, width| wrapped_height(nodes.get(&id)?, width, text_engine, resource_env),
        );
        let focused_node = if idx == last_idx {
            collect_overlay_targets(entry, &layout, viewport, out_targets);
            focused_index
                .and_then(|fi| {
                    out_targets
                        .iter()
                        .filter(|t| t.focusable && t.enabled)
                        .nth(fi)
                })
                .map(|t| t.node_id)
        } else {
            None
        };
        composed.push(DrawCommand::PushClip { rect: entry.rect });
        paint_overlay_subtree(
            &entry.content,
            &layout,
            (entry.rect.x, entry.rect.y),
            focused_node,
            theme,
            resource_env,
            text_engine,
            composed,
        );
        composed.push(DrawCommand::PopClip);
    }
}

fn paint_overlay_chrome(rect: Rect, theme: &ThemeTokens, dl: &mut DisplayList) {
    let radius = 8.0;
    dl.push(DrawCommand::Shadow {
        rect,
        radius,
        blur: 14.0,
        color: ColorRgba { r: 0.0, g: 0.0, b: 0.0, a: 0.36 },
    });
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius,
        color: ColorRgba {
            r: theme.surface.r,
            g: theme.surface.g,
            b: theme.surface.b,
            a: 0.98,
        },
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius,
        width: 1.0,
        color: ColorRgba {
            r: theme.foreground.r,
            g: theme.foreground.g,
            b: theme.foreground.b,
            a: 0.16,
        },
    });
}

fn insert_overlay_layout(
    node: &ViewNode,
    parent: Option<u64>,
    layout: &mut LayoutTree,
    text_engine: &mut TextEngine,
    env: &ResourceEnv,
) {
    let (iw, ih) = measure_layout_content(node, text_engine, env, false);
    let mut ln = build_layout(node, (iw, ih));
    ln.parent = parent;
    layout.insert(ln);
    if let Some(pid) = parent {
        layout.attach_child(pid, node.id.0);
    }
    for child in &node.children {
        insert_overlay_layout(child, Some(node.id.0), layout, text_engine, env);
    }
}

fn collect_overlay_targets(
    entry: &OverlayEntry,
    layout: &LayoutTree,
    viewport: Rect,
    out: &mut Vec<OverlayHitTarget>,
) {
    let Some(clip) = entry.rect.intersect(viewport) else {
        return;
    };
    let mut hits = HitTestTree::new();
    hits.rebuild_from_layout(&entry.content, layout);
    for target in hits.targets() {
        let mut rect = target.rect;
        rect.x += entry.rect.x;
        rect.y += entry.rect.y;
        let Some(rect) = rect.intersect(clip) else {
            continue;
        };
        out.push(OverlayHitTarget {
            overlay_id: entry.id.clone(),
            node_id: target.id,
            rect,
            action: target.action.clone(),
            on_right_click: target.on_right_click.clone(),
            on_middle_click: target.on_middle_click.clone(),
            on_double_click: target.on_double_click.clone(),
            enabled: target.enabled,
            focusable: target.focusable,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_overlay_subtree(
    node: &ViewNode,
    layout: &LayoutTree,
    origin: (f32, f32),
    focused_node: Option<u64>,
    theme: &ThemeTokens,
    env: &ResourceEnv,
    text_engine: &mut TextEngine,
    dl: &mut DisplayList,
) {
    let clip_children = node.modifiers.clip && !node.children.is_empty();
    if let Some(lr) = layout.rect(node.id.0) {
        let rect = Rect::new(origin.0 + lr.x, origin.1 + lr.y, lr.width, lr.height);
        let focused = focused_node == Some(node.id.0);
        let sub = paint_view_node(
            node,
            rect,
            PaintContext {
                style: None,
                theme,
                flags: PaintFlags {
                    hovered: focused,
                    focused,
                    focus_visible: focused,
                },
                text_state: None,
                scroll_state: None,
                text_engine: Some(text_engine),
                resource_env: Some(env),
                is_rtl: layout.effective_rtl(node.id.0),
            },
        );
        dl.commands.extend(sub.commands);
        if clip_children {
            dl.push(DrawCommand::PushClip { rect });
        }
    } else {
        return;
    }
    for child in &node.children {
        paint_overlay_subtree(child, layout, origin, focused_node, theme, env, text_engine, dl);
    }
    if clip_children {
        dl.push(DrawCommand::PopClip);
    }
}

/// Paints standalone `"ContextMenu" | "Popover" | "Tooltip" | "Dialog" | "AlertDialog"` leaf nodes.
pub(crate) fn paint_overlay_widget(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    paint_overlay_chrome(rect, theme, dl);
    if !label.is_empty() {
        let inner = Rect::new(
            rect.x + 10.0,
            rect.y + 4.0,
            (rect.width - 20.0).max(0.0),
            (rect.height - 8.0).max(0.0),
        );
        dl.push(DrawCommand::AlignedTextRun {
            rect: inner,
            text: label.to_owned(),
            font_size,
            style: TextWeightStyle::SansMedium,
            align: TextAlign::Start,
            color: text_col,
        });
    }
}

impl AstraApp {
    /// Routes a pointer press against the topmost overlay, returning `Some` when consumed.
    pub(crate) fn dispatch_overlay_pointer_down(
        &mut self,
        x: f32,
        y: f32,
        button: PointerButton,
    ) -> Option<EventOutcome> {
        let top = self.overlays.entries().last()?;
        let (top_rect, modal_scrim) = (top.rect, top.modal_scrim);
        if let Some(hit) = self
            .overlay_hit_targets
            .iter()
            .rev()
            .find(|t| t.contains(x, y))
            .cloned()
        {
            let action = if !hit.enabled {
                None
            } else {
                match button {
                    PointerButton::Primary => hit.action,
                    PointerButton::Secondary => hit.on_right_click,
                    PointerButton::Middle => hit.on_middle_click,
                }
            };
            return Some(EventOutcome {
                action,
                needs_redraw: true,
                handled: true,
            });
        }
        let inside = x >= top_rect.x
            && x <= top_rect.x + top_rect.width
            && y >= top_rect.y
            && y <= top_rect.y + top_rect.height;
        if inside {
            return Some(EventOutcome {
                action: None,
                needs_redraw: false,
                handled: true,
            });
        }
        if self.overlays.handle_outside_click(x, y) {
            self.overlay_focused_idx = None;
            return Some(EventOutcome {
                action: None,
                needs_redraw: true,
                handled: true,
            });
        }
        if modal_scrim {
            return Some(EventOutcome {
                action: None,
                needs_redraw: false,
                handled: true,
            });
        }
        None
    }

    /// Routes keyboard navigation (`ArrowUp`/`ArrowDown`/`Tab`/`Home`/`End`/`Enter`/`Space`/`Escape`)
    /// inside the topmost active overlay (providing natural menu navigation & modal focus trap).
    pub(crate) fn dispatch_overlay_key_down(
        &mut self,
        key: &str,
        mods: KeyMods,
    ) -> Option<EventOutcome> {
        if self.overlays.is_empty() {
            return None;
        }
        if key.eq_ignore_ascii_case("Escape") {
            self.overlays.handle_escape();
            self.overlay_focused_idx = None;
            return Some(EventOutcome {
                action: None,
                needs_redraw: true,
                handled: true,
            });
        }
        let focusable: Vec<&OverlayHitTarget> = self
            .overlay_hit_targets
            .iter()
            .filter(|t| t.focusable && t.enabled)
            .collect();
        if focusable.is_empty() {
            return None;
        }
        let len = focusable.len();
        if key == "ArrowDown" || (key.eq_ignore_ascii_case("Tab") && !mods.shift) {
            self.overlay_focused_idx = Some(self.overlay_focused_idx.map_or(0, |i| (i + 1) % len));
            return Some(EventOutcome { action: None, needs_redraw: true, handled: true });
        }
        if key == "ArrowUp" || (key.eq_ignore_ascii_case("Tab") && mods.shift) {
            self.overlay_focused_idx =
                Some(self.overlay_focused_idx.map_or(len - 1, |i| (i + len - 1) % len));
            return Some(EventOutcome { action: None, needs_redraw: true, handled: true });
        }
        if key == "Home" {
            self.overlay_focused_idx = Some(0);
            return Some(EventOutcome { action: None, needs_redraw: true, handled: true });
        }
        if key == "End" {
            self.overlay_focused_idx = Some(len - 1);
            return Some(EventOutcome { action: None, needs_redraw: true, handled: true });
        }
        if key.eq_ignore_ascii_case("Enter") || key == " " || key.eq_ignore_ascii_case("Space") {
            let idx = self.overlay_focused_idx.unwrap_or(0).min(len - 1);
            let action = focusable[idx].action.clone();
            return Some(EventOutcome {
                action,
                needs_redraw: true,
                handled: true,
            });
        }
        None
    }
}
