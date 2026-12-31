//! Editorial, spatial, and data-visualization UI metaphors:
//! - Before / After split curtain slider
//! - Subway / metro route stepper
//! - Contribution heatmap grid
//! - Multi-axis radar / spider chart
//! - Interactive parametric EQ / transfer curve editor
//! - Swipeable spatial card deck / cover-flow stack

pub mod card_deck;
pub mod charts_eq;
pub mod curtain_stepper;

pub use card_deck::{card_deck_view, paint_card_deck, CardDeckState, DeckCard};
pub use charts_eq::{
    curve_editor_view, paint_curve_editor, paint_heatmap_grid, paint_radar_chart, CurveNode,
    HeatmapGrid, RadarAxis,
};
pub use curtain_stepper::{
    before_after_curtain_view, paint_before_after_curtain, paint_subway_stepper,
    subway_stepper_view, CurtainSpec, StopStatus, SubwayStop,
};
