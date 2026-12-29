//! Interactive Entity-Relationship (ER) Schema Diagram Canvas with Foreign-Key Routing.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

/// Standard width of a rendered table card on the ER canvas.
pub const ER_TABLE_W: f32 = 196.0;
/// Header height of a rendered table card.
pub const ER_HEADER_H: f32 = 24.0;
/// Row height per column inside a table card.
pub const ER_COL_ROW_H: f32 = 19.0;

/// Cardinality of a foreign-key relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationKind {
    OneToOne,
    OneToMany,
    ManyToMany,
}

impl RelationKind {
    #[must_use]
    pub const fn markers(self) -> (&'static str, &'static str) {
        match self {
            Self::OneToOne => ("1", "1"),
            Self::OneToMany => ("1", "*"),
            Self::ManyToMany => ("*", "*"),
        }
    }
}

/// One column inside a relational table schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDef {
    pub name: String,
    pub data_type: String,
    pub is_pk: bool,
    pub is_fk: bool,
    pub nullable: bool,
}

impl ColumnDef {
    #[must_use]
    pub fn pk(name: impl Into<String>, data_type: impl Into<String>) -> Self {
        Self { name: name.into(), data_type: data_type.into(), is_pk: true, is_fk: false, nullable: false }
    }

    #[must_use]
    pub fn fk(name: impl Into<String>, data_type: impl Into<String>) -> Self {
        Self { name: name.into(), data_type: data_type.into(), is_pk: false, is_fk: true, nullable: false }
    }

    #[must_use]
    pub fn col(name: impl Into<String>, data_type: impl Into<String>, nullable: bool) -> Self {
        Self { name: name.into(), data_type: data_type.into(), is_pk: false, is_fk: false, nullable }
    }
}

/// One positioned table node on the ER canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct TableSchema {
    pub id: u64,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub columns: Vec<ColumnDef>,
}

impl TableSchema {
    #[must_use]
    pub fn bounds(&self) -> Rect {
        let h = ER_HEADER_H + (self.columns.len().max(1) as f32) * ER_COL_ROW_H + 8.0;
        Rect::new(self.x, self.y, ER_TABLE_W, h)
    }

    #[must_use]
    pub fn column_y(&self, col_name: &str) -> f32 {
        let idx = self.columns.iter().position(|c| c.name == col_name).unwrap_or(0);
        self.y + ER_HEADER_H + (idx as f32 + 0.5) * ER_COL_ROW_H + 2.0
    }
}

/// Foreign-key edge connecting two table columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignKeyEdge {
    pub from_table: u64,
    pub from_col: String,
    pub to_table: u64,
    pub to_col: String,
    pub kind: RelationKind,
}

/// Stateful ER schema diagram model.
#[derive(Debug, Clone)]
pub struct ErDiagramState {
    pub tables: Vec<TableSchema>,
    pub relations: Vec<ForeignKeyEdge>,
    pub selected_table: Option<u64>,
}

impl ErDiagramState {
    #[must_use]
    pub fn new(tables: Vec<TableSchema>, relations: Vec<ForeignKeyEdge>) -> Self {
        let first = tables.first().map(|t| t.id);
        Self { tables, relations, selected_table: first }
    }

    pub fn move_table(&mut self, id: u64, x: f32, y: f32) -> bool {
        let Some(t) = self.tables.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        t.x = x.max(8.0);
        t.y = y.max(8.0);
        true
    }
}

/// Hit-tests `(x, y)` on the ER canvas to find the topmost table under the pointer.
#[must_use]
pub fn hit_test_er_table(state: &ErDiagramState, x: f32, y: f32) -> Option<u64> {
    state
        .tables
        .iter()
        .rev()
        .find(|t| {
            let b = t.bounds();
            x >= b.x && x <= b.x + b.width && y >= b.y && y <= b.y + b.height
        })
        .map(|t| t.id)
}

/// Paints the ER schema tables and Manhattan-routed foreign-key edges onto `ctx`.
pub fn paint_er_diagram(ctx: &mut DrawCtx<'_>, state: &ErDiagramState, theme: &ThemeTokens) {
    ctx.clear(Color::rgba(0.06, 0.07, 0.10, 1.0), 8.0);

    // Subtle dot grid background.
    let dot_col = Color::rgba(0.22, 0.25, 0.32, 0.45);
    let mut gx = 20.0;
    while gx < ctx.rect.width {
        let mut gy = 20.0;
        while gy < ctx.rect.height {
            ctx.circle(gx, gy, 1.0, dot_col);
            gy += 24.0;
        }
        gx += 24.0;
    }

    // Orthogonal FK edges first (underneath table cards).
    let edge_col = Color::rgba(0.42, 0.68, 0.96, 0.85);
    for edge in &state.relations {
        let (Some(src), Some(dst)) = (
            state.tables.iter().find(|t| t.id == edge.from_table),
            state.tables.iter().find(|t| t.id == edge.to_table),
        ) else {
            continue;
        };
        let sx = if dst.x >= src.x { src.x + ER_TABLE_W } else { src.x };
        let dx = if dst.x >= src.x { dst.x } else { dst.x + ER_TABLE_W };
        let sy = src.column_y(&edge.from_col);
        let dy = dst.column_y(&edge.to_col);
        let mid_x = (sx + dx) * 0.5;
        ctx.line(sx, sy, mid_x, sy, 1.6, edge_col);
        ctx.line(mid_x, sy, mid_x, dy, 1.6, edge_col);
        ctx.line(mid_x, dy, dx, dy, 1.6, edge_col);
        let (m1, m2) = edge.kind.markers();
        ctx.text(sx + if dx >= sx { 4.0 } else { -12.0 }, sy - 11.0, 16.0, 14.0, m1, 10.0, Color::rgba(0.96, 0.84, 0.40, 1.0));
        ctx.text(dx + if dx >= sx { -12.0 } else { 4.0 }, dy - 11.0, 16.0, 14.0, m2, 10.0, Color::rgba(0.96, 0.84, 0.40, 1.0));
    }

    // Table cards.
    for t in &state.tables {
        let b = t.bounds();
        let selected = state.selected_table == Some(t.id);
        ctx.rounded_rect(b.x, b.y, b.width, b.height, 6.0, Color::rgba(0.11, 0.13, 0.18, 0.96));
        let hdr_col = if selected { theme.accent } else { Color::rgba(0.18, 0.24, 0.36, 1.0) };
        ctx.rounded_rect(b.x, b.y, b.width, ER_HEADER_H, 6.0, hdr_col);
        ctx.text(b.x + 8.0, b.y + 5.0, b.width - 16.0, 16.0, &t.name, 12.0, Color::WHITE);

        for (i, col) in t.columns.iter().enumerate() {
            let cy = b.y + ER_HEADER_H + 4.0 + i as f32 * ER_COL_ROW_H;
            let tag = match (col.is_pk, col.is_fk) {
                (true, _) => "PK",
                (false, true) => "FK",
                (false, false) => "  ",
            };
            let tag_col = if col.is_pk {
                Color::rgba(0.96, 0.78, 0.28, 1.0)
            } else {
                Color::rgba(0.46, 0.76, 0.98, 1.0)
            };
            ctx.text(b.x + 6.0, cy, 22.0, 16.0, tag, 9.5, tag_col);
            ctx.text(b.x + 28.0, cy, 98.0, 16.0, &col.name, 10.5, Color::rgba(0.90, 0.92, 0.96, 1.0));
            ctx.text(b.x + 126.0, cy, 64.0, 16.0, &col.data_type, 9.5, Color::rgba(0.60, 0.66, 0.76, 1.0));
        }
    }
}
