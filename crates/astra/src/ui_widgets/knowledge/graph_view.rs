//! Obsidian-style interactive Knowledge Graph rendering, hit-testing, drag-pinning,
//! hover-neighborhood highlighting, semantic-zoom labels, and control HUD.

use super::graph_physics::{GraphNode, GraphNodeKind, KnowledgeGraph};
use crate::ui::{button, container, hstack, text, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};
use std::collections::BTreeMap;

impl KnowledgeGraph {
    /// Hit-tests a screen point `(sx, sy)` inside `viewport` against visible nodes.
    #[must_use]
    pub fn hit_test_node(&self, sx: f32, sy: f32, viewport: Rect) -> Option<String> {
        let visible = self.visible_node_ids();
        let (wx, wy) = self.camera.screen_to_world(sx, sy, viewport);
        for node in self.nodes.iter().rev() {
            if !visible.contains(&node.id) {
                continue;
            }
            let r_world = (node_radius_px(node.degree) / self.camera.zoom.max(0.1)).max(8.0);
            let dx = wx - node.x;
            let dy = wy - node.y;
            if dx * dx + dy * dy <= r_world * r_world {
                return Some(node.id.clone());
            }
        }
        None
    }

    /// Drags and pins a node to world coordinates `(wx, wy)`.
    pub fn drag_node_to(&mut self, node_id: &str, wx: f32, wy: f32) -> bool {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.id == node_id) {
            node.x = wx;
            node.y = wy;
            node.pinned = true;
            self.dragging_node = Some(node_id.to_string());
            return true;
        }
        false
    }

    /// Paints the Obsidian-style graph onto a [`DrawCtx`] with hover-dimming and semantic labels.
    pub fn paint(&self, ctx: &mut DrawCtx<'_>, theme: &ThemeTokens) {
        ctx.camera = Some(self.camera);
        ctx.clear(theme.background, 10.0);

        let visible = self.visible_node_ids();
        let hover_neighbors = self
            .hovered_node
            .as_deref()
            .map(|id| self.neighborhood(id, 1));

        let pos_map: BTreeMap<&str, (f32, f32)> = self
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), (n.x, n.y)))
            .collect();

        // 1. Edges (non-adjacent edges fade to 8% when hovering a node)
        for e in &self.edges {
            if !visible.contains(&e.source) || !visible.contains(&e.target) {
                continue;
            }
            let (Some(&(x0, y0)), Some(&(x1, y1))) = (
                pos_map.get(e.source.as_str()),
                pos_map.get(e.target.as_str()),
            ) else {
                continue;
            };
            let highlighted = self
                .hovered_node
                .as_deref()
                .is_some_and(|h| e.source == h || e.target == h);
            let alpha = if self.hovered_node.is_none() {
                0.32
            } else if highlighted {
                0.88
            } else {
                0.08
            };
            let base = if highlighted { theme.accent } else { Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.55) };
            let color = Color::rgba(base.r, base.g, base.b, alpha);
            let width = if highlighted { 2.0 } else { 1.1 };
            if self.filter.show_arrows {
                ctx.world_arrow(x0, y0, x1, y1, width, color);
            } else {
                ctx.world_line(x0, y0, x1, y1, width, color);
            }
        }

        // 2. Nodes + Semantic-Zoom Labels
        let show_labels = self.camera.zoom >= self.filter.label_fade_zoom;
        for node in &self.nodes {
            if !visible.contains(&node.id) {
                continue;
            }
            let is_hovered = self.hovered_node.as_deref() == Some(node.id.as_str());
            let is_neighbor = hover_neighbors
                .as_ref()
                .is_some_and(|set| set.contains(&node.id));
            let alpha = if self.hovered_node.is_none() || is_neighbor { 1.0 } else { 0.18 };

            let base = self.resolve_node_color(node, theme);
            let color = Color::rgba(base.r, base.g, base.b, alpha);
            let radius = node_radius_px(node.degree) * self.camera.zoom.clamp(0.55, 1.8);

            if is_hovered {
                ctx.world_circle(
                    node.x,
                    node.y,
                    radius + 5.0,
                    Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.30),
                );
            }
            ctx.world_circle(node.x, node.y, radius, color);

            if show_labels || is_hovered || is_neighbor {
                let (sx, sy) = ctx.project(node.x, node.y);
                let label_color = Color::rgba(
                    theme.foreground.r,
                    theme.foreground.g,
                    theme.foreground.b,
                    if is_hovered { 1.0 } else { alpha * 0.9 },
                );
                ctx.text(
                    sx + radius + 5.0,
                    sy - 7.0,
                    140.0,
                    16.0,
                    node.label.clone(),
                    11.5,
                    label_color,
                );
            }
        }
    }

    fn resolve_node_color(&self, node: &GraphNode, theme: &ThemeTokens) -> Color {
        if let Some(c) = node.custom_color {
            return c;
        }
        for (prefix, col) in &self.filter.color_groups {
            if node.label.starts_with(prefix) || node.id.starts_with(prefix) {
                return *col;
            }
        }
        match node.kind {
            GraphNodeKind::Page => theme.accent,
            GraphNodeKind::Tag => Color::rgba(0.28, 0.78, 0.56, 1.0),
            GraphNodeKind::Attachment => Color::rgba(0.92, 0.65, 0.24, 1.0),
            GraphNodeKind::Unresolved => Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.55),
        }
    }
}

#[inline]
fn node_radius_px(degree: usize) -> f32 {
    (5.0 + (degree as f32).sqrt() * 2.8).min(18.0)
}

/// Renders the Obsidian-style Graph View control HUD (Global/Local toggle, counts, filters).
#[must_use]
pub fn obsidian_graph_hud(graph: &KnowledgeGraph, theme: &ThemeTokens) -> ViewNode {
    let visible = graph.visible_node_ids();
    let mode = match &graph.filter.local_focus {
        Some((id, depth)) => format!("Local Graph: {id} (depth {depth})"),
        None => "Global Graph".into(),
    };
    let mut next_id = 1u64;
    container(
        vstack(6.0)
            .push(text(mode).font_size(13.0))
            .push(
                text(format!(
                    "{} / {} nodes • {} links",
                    visible.len(),
                    graph.nodes.len(),
                    graph.edges.len()
                ))
                .font_size(11.0),
            )
            .push(
                hstack(6.0)
                    .push(button(if graph.filter.show_tags { "Tags: On" } else { "Tags: Off" }).style(ButtonStyle::Ghost))
                    .push(button(if graph.filter.show_orphans { "Orphans: On" } else { "Orphans: Off" }).style(ButtonStyle::Ghost))
                    .push(button(if graph.filter.show_arrows { "Arrows: On" } else { "Arrows: Off" }).style(ButtonStyle::Ghost)),
            ),
    )
    .pad(10.0)
    .rounded(10.0)
    .background(theme.surface)
    .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::block_doc::{BlockDoc, BlockKind};
    use astra_render::DisplayList;

    #[test]
    fn obsidian_graph_extracts_from_docs_settles_filters_and_paints() {
        let mut d1 = BlockDoc::new("Astra UI");
        d1.insert_block(None, BlockKind::Paragraph, "Connects [[Graph View]] and [[Block Editor]] #gui");
        let mut d2 = BlockDoc::new("Graph View");
        d2.insert_block(None, BlockKind::Paragraph, "Uses [[Camera2D]] #gui");
        let d3 = BlockDoc::new("Orphan Note");

        let mut graph = KnowledgeGraph::from_block_docs(&[&d1, &d2, &d3]);
        assert!(graph.nodes.len() >= 5);
        assert!(graph.edges.len() >= 4);

        graph.settle(25);
        graph.filter.local_focus = Some(("Astra UI".into(), 1));
        let local = graph.visible_node_ids();
        assert!(local.contains("Astra UI"));
        assert!(local.contains("Graph View"));
        assert!(!local.contains("Orphan Note"));

        graph.filter.local_focus = None;
        graph.filter.show_orphans = false;
        graph.hovered_node = Some("Astra UI".into());
        assert!(graph.drag_node_to("Astra UI", 12.0, -8.0));

        let mut dl = DisplayList::new();
        let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
        let (sx, sy) = graph.camera.world_to_screen(12.0, -8.0, viewport);
        assert_eq!(graph.hit_test_node(sx, sy, viewport), Some("Astra UI".into()));

        let theme = ThemeTokens::dark();
        {
            let mut ctx = DrawCtx::new(viewport, &mut dl, None);
            graph.paint(&mut ctx, &theme);
        }
        assert!(!dl.is_empty());
        let _hud = obsidian_graph_hud(&graph, &theme);
    }
}
