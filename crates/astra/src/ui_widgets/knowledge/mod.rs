//! Knowledge-workspace GUI suite for Notion, SiYuan, Logseq, and Obsidian-class apps.
//!
//! - [`block_doc`], [`inline_parse`], & [`block_editor`]: Block-tree editor, hybrid inline rich text,
//!   caret-anchored `/` slash menu, floating toolbar, hoisting, backlinks, OCP `BlockPluginRegistry`.
//! - [`database_model`] & [`database_views`]: Multi-view database GUI (Table, Kanban, Timeline,
//!   Calendar, Gallery) plus OCP `DatabaseViewRegistry`.
//! - [`graph_physics`] & [`graph_view`]: Obsidian-style interactive force-directed Knowledge Graph
//!   on `Camera2D` + `DrawCtx`.
//! - [`rich_blocks`]: TeX math layout preview, OCP syntax-highlighted code blocks,
//!   bidirectional PDF highlight overlay, and spaced-repetition flashcard review UI.

pub mod block_doc;
pub mod block_editor;
pub mod database_model;
pub mod database_views;
pub mod graph_physics;
pub mod graph_view;
pub mod inline_parse;
pub mod rich_blocks;

pub use block_doc::{
    BacklinkIndex, BlockDoc, BlockId, BlockKind, BlockNode, CalloutTone, CrossBlockSelection,
    EditorMode, VisibleBlockRow,
};
pub use block_editor::{
    block_editor_view, BlockDropTarget, BlockEditorState, BlockPlugin, BlockPluginRegistry,
    SlashCommandItem,
};
pub use database_model::{
    ColumnAggregation, DatabaseCollection, DatabaseColumn, DatabaseRecord, DatabaseViewKind,
    DatabaseViewSpec, PropertyType, PropertyValue,
};
pub use database_views::{
    database_view_switcher, db_calendar_view, db_gallery_view, db_kanban_view, db_table_view,
    db_timeline_view, DatabaseViewRegistry, DatabaseViewRenderer,
};
pub use graph_physics::{
    GraphEdge, GraphEdgeKind, GraphFilter, GraphNode, GraphNodeKind, GraphPhysicsConfig,
    KnowledgeGraph,
};
pub use graph_view::obsidian_graph_hud;
pub use inline_parse::{
    detect_active_trigger, parse_inline_spans, ActiveTrigger, InlineMark, InlineSpan, TriggerKind,
};
pub use rich_blocks::{
    code_block_view, flashcard_review_view, paint_math_box, parse_math_preview, CodeToken,
    DefaultCodeHighlighter, FlashcardCard, MathBox, PdfAnnotationOverlay, PdfHighlightRect,
    ReviewRating, SyntaxHighlighter, TokenKind,
};
