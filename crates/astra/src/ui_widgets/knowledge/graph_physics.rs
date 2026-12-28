//! Obsidian-style Knowledge Graph data model, `BlockDoc` extraction, BFS local
//! neighborhood filtering, and Fruchterman-Reingold force-directed physics.

use super::block_doc::BlockDoc;
use super::inline_parse::{parse_inline_spans, InlineMark};
use crate::ui_widgets::draw_ctx::Camera2D;
use astra_style_layout::Color;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Category of a node inside an Obsidian-style [`KnowledgeGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphNodeKind {
    Page,
    Tag,
    Attachment,
    Unresolved,
}

/// Category of an edge inside a [`KnowledgeGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphEdgeKind {
    PageLink,
    BlockRef,
    TagEdge,
}

/// Single node in the force-directed knowledge graph.
#[derive(Debug, Clone)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub kind: GraphNodeKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub degree: usize,
    pub pinned: bool,
    pub custom_color: Option<Color>,
}

/// Directed edge between two graph nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub kind: GraphEdgeKind,
    pub weight: f32,
}

/// Obsidian-style physics parameters (Center force, Repel force, Link force, Link distance).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphPhysicsConfig {
    pub center_force: f32,
    pub repel_force: f32,
    pub link_force: f32,
    pub link_distance: f32,
    pub damping: f32,
    pub max_velocity: f32,
}

impl Default for GraphPhysicsConfig {
    fn default() -> Self {
        Self {
            center_force: 0.08,
            repel_force: 2_400.0,
            link_force: 0.14,
            link_distance: 95.0,
            damping: 0.86,
            max_velocity: 45.0,
        }
    }
}

/// Obsidian-style graph filter & visual display toggles.
#[derive(Debug, Clone)]
pub struct GraphFilter {
    pub search_query: String,
    pub show_tags: bool,
    pub show_attachments: bool,
    pub show_orphans: bool,
    pub show_unresolved: bool,
    pub show_arrows: bool,
    /// When `Some((node_id, depth))`, renders Obsidian's Local Graph around `node_id`.
    pub local_focus: Option<(String, usize)>,
    /// Semantic-zoom threshold above which node labels fade in.
    pub label_fade_zoom: f32,
    /// Prefix/tag color rules (e.g. `("#gui", purple)`).
    pub color_groups: Vec<(String, Color)>,
}

impl Default for GraphFilter {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            show_tags: true,
            show_attachments: true,
            show_orphans: true,
            show_unresolved: true,
            show_arrows: false,
            local_focus: None,
            label_fade_zoom: 0.55,
            color_groups: Vec::new(),
        }
    }
}

/// Interactive Obsidian-style force-directed knowledge graph controller.
#[derive(Debug, Clone)]
pub struct KnowledgeGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub camera: Camera2D,
    pub physics: GraphPhysicsConfig,
    pub filter: GraphFilter,
    pub hovered_node: Option<String>,
    pub dragging_node: Option<String>,
}

impl Default for KnowledgeGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl KnowledgeGraph {
    #[must_use]
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            camera: Camera2D::default(),
            physics: GraphPhysicsConfig::default(),
            filter: GraphFilter::default(),
            hovered_node: None,
            dragging_node: None,
        }
    }

    /// Adds a node (or returns its index if already present) with deterministic spiral placement.
    pub fn ensure_node(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        kind: GraphNodeKind,
    ) -> usize {
        let id_str = id.into();
        if let Some(pos) = self.nodes.iter().position(|n| n.id == id_str) {
            if self.nodes[pos].kind == GraphNodeKind::Unresolved && kind == GraphNodeKind::Page {
                self.nodes[pos].kind = GraphNodeKind::Page;
            }
            return pos;
        }
        let idx = self.nodes.len();
        let angle = (idx as f32) * 2.399_963_1;
        let radius = 36.0 * ((idx + 1) as f32).sqrt();
        self.nodes.push(GraphNode {
            id: id_str,
            label: label.into(),
            kind,
            x: radius * angle.cos(),
            y: radius * angle.sin(),
            vx: 0.0,
            vy: 0.0,
            degree: 0,
            pinned: false,
            custom_color: None,
        });
        idx
    }

    pub fn add_edge(
        &mut self,
        source: impl Into<String>,
        target: impl Into<String>,
        kind: GraphEdgeKind,
    ) {
        let s = source.into();
        let t = target.into();
        if s == t || self.edges.iter().any(|e| e.source == s && e.target == t && e.kind == kind) {
            return;
        }
        self.edges.push(GraphEdge {
            source: s.clone(),
            target: t.clone(),
            kind,
            weight: 1.0,
        });
        for n in &mut self.nodes {
            if n.id == s || n.id == t {
                n.degree += 1;
            }
        }
    }

    /// Builds a live Obsidian-style graph directly from one or more [`BlockDoc`]s.
    #[must_use]
    pub fn from_block_docs(docs: &[&BlockDoc]) -> Self {
        let mut g = Self::new();
        for doc in docs {
            g.ensure_node(doc.title.clone(), doc.title.clone(), GraphNodeKind::Page);
        }
        for doc in docs {
            for node in doc.iter() {
                for span in parse_inline_spans(&node.text) {
                    match span.mark {
                        InlineMark::PageLink(target) => {
                            g.ensure_node(target.clone(), target.clone(), GraphNodeKind::Unresolved);
                            g.add_edge(doc.title.clone(), target, GraphEdgeKind::PageLink);
                        }
                        InlineMark::Tag(tag) => {
                            let tag_id = format!("#{tag}");
                            g.ensure_node(tag_id.clone(), tag_id.clone(), GraphNodeKind::Tag);
                            g.add_edge(doc.title.clone(), tag_id, GraphEdgeKind::TagEdge);
                        }
                        _ => {}
                    }
                }
            }
        }
        g
    }

    /// Returns node IDs within `depth` hops of `center_id` (undirected BFS).
    #[must_use]
    pub fn neighborhood(&self, center_id: &str, depth: usize) -> BTreeSet<String> {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        visited.insert(center_id.to_string());
        queue.push_back((center_id.to_string(), 0usize));

        while let Some((curr, d)) = queue.pop_front() {
            if d >= depth {
                continue;
            }
            for e in &self.edges {
                let next = if e.source == curr {
                    Some(&e.target)
                } else if e.target == curr {
                    Some(&e.source)
                } else {
                    None
                };
                if let Some(nb) = next {
                    if visited.insert(nb.clone()) {
                        queue.push_back((nb.clone(), d + 1));
                    }
                }
            }
        }
        visited
    }

    #[must_use]
    pub fn visible_node_ids(&self) -> BTreeSet<String> {
        let local_set = self
            .filter
            .local_focus
            .as_ref()
            .map(|(id, depth)| self.neighborhood(id, *depth));
        let q = self.filter.search_query.trim().to_ascii_lowercase();

        self.nodes
            .iter()
            .filter(|n| {
                if !self.filter.show_tags && n.kind == GraphNodeKind::Tag {
                    return false;
                }
                if !self.filter.show_attachments && n.kind == GraphNodeKind::Attachment {
                    return false;
                }
                if !self.filter.show_unresolved && n.kind == GraphNodeKind::Unresolved {
                    return false;
                }
                if !self.filter.show_orphans && n.degree == 0 {
                    return false;
                }
                if let Some(ref set) = local_set {
                    if !set.contains(&n.id) {
                        return false;
                    }
                }
                q.is_empty() || n.label.to_ascii_lowercase().contains(&q)
            })
            .map(|n| n.id.clone())
            .collect()
    }

    /// Advances the force-directed layout simulation by `dt` seconds.
    pub fn step_physics(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.05);
        let n = self.nodes.len();
        if n == 0 {
            return;
        }
        let mut fx = vec![0.0f32; n];
        let mut fy = vec![0.0f32; n];

        for i in 0..n {
            for j in (i + 1)..n {
                let dx = self.nodes[i].x - self.nodes[j].x;
                let dy = self.nodes[i].y - self.nodes[j].y;
                let dist_sq = (dx * dx + dy * dy).max(16.0);
                let dist = dist_sq.sqrt();
                let f = self.physics.repel_force / dist_sq;
                let (ux, uy) = (dx / dist, dy / dist);
                fx[i] += ux * f;
                fy[i] += uy * f;
                fx[j] -= ux * f;
                fy[j] -= uy * f;
            }
        }

        let id_to_idx: BTreeMap<&str, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.id.as_str(), i))
            .collect();
        for e in &self.edges {
            if let (Some(&si), Some(&ti)) = (
                id_to_idx.get(e.source.as_str()),
                id_to_idx.get(e.target.as_str()),
            ) {
                let dx = self.nodes[ti].x - self.nodes[si].x;
                let dy = self.nodes[ti].y - self.nodes[si].y;
                let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                let f = (dist - self.physics.link_distance) * self.physics.link_force * e.weight;
                let (ux, uy) = (dx / dist, dy / dist);
                fx[si] += ux * f;
                fy[si] += uy * f;
                fx[ti] -= ux * f;
                fy[ti] -= uy * f;
            }
        }

        for i in 0..n {
            if self.nodes[i].pinned {
                self.nodes[i].vx = 0.0;
                self.nodes[i].vy = 0.0;
                continue;
            }
            fx[i] -= self.nodes[i].x * self.physics.center_force;
            fy[i] -= self.nodes[i].y * self.physics.center_force;
            let vx = (self.nodes[i].vx + fx[i] * dt * 60.0) * self.physics.damping;
            let vy = (self.nodes[i].vy + fy[i] * dt * 60.0) * self.physics.damping;
            let speed = (vx * vx + vy * vy).sqrt();
            let scale = if speed > self.physics.max_velocity {
                self.physics.max_velocity / speed
            } else {
                1.0
            };
            self.nodes[i].vx = vx * scale;
            self.nodes[i].vy = vy * scale;
            self.nodes[i].x += self.nodes[i].vx * dt * 10.0;
            self.nodes[i].y += self.nodes[i].vy * dt * 10.0;
        }
    }

    pub fn settle(&mut self, steps: usize) {
        for _ in 0..steps {
            self.step_physics(0.016);
        }
    }
}
