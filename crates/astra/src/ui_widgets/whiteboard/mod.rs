//! Infinite Whiteboard Engine (Excalidraw / Apple Freeform / Miro parity).
//!
//! - [`rough`]: Deterministic seeded hand-drawn strokes, bowed shapes, and hachure/cross-hatch fills.
//! - [`ink`]: Pressure-sensitive freehand calligraphy ribbons with RDP simplification & Chaikin smoothing.
//! - [`scene`]: Elements, sticky notes, presentation frames, anchored connectors, grouping, undo/redo, and SVG export.
//! - [`editor`]: `Camera2D` pan/zoom, marquee selection, smart alignment snap guides, adaptive dot grid, and `DrawCtx` rendering.

pub mod editor;
pub mod ink;
pub mod rough;
pub mod scene;
pub mod svg_export;

pub use editor::{BoardEditor, BoardTool, SnapGuide};
pub use ink::{build_ink_ribbon, simplify_ink, smooth_ink, InkSample, InkStyle};
pub use rough::{
    append_rough_line, rough_diamond_stroke, rough_ellipse_stroke, rough_hachure_rect,
    rough_rect_stroke, FillStyle, RoughStyle,
};
pub use scene::{
    AnchorSide, ArrowHead, BoardElement, BoardScene, BoardShape, ConnectorEndpoint,
    ConnectorRouting, ElementId, GroupId,
};
pub use svg_export::export_board_svg;
