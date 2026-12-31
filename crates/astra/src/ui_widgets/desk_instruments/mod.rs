//! Analog Time, Desk & Environmental Instruments:
//! - Chronograph / analog watch face (`chronograph_view`)
//! - 24-hour radial sleep / time-range ring (`radial_time_range_view`)
//! - Retro Nixie vacuum-tube display (`paint_nixie_display`)
//! - 5x7 dot-matrix LED marquee (`paint_dot_matrix_marquee`)
//! - Liquid column thermometer / tank level gauge (`liquid_column_view`)

mod timepieces;
mod tubes_gauges;

pub use timepieces::{
    chronograph_view, paint_chronograph, paint_radial_time_range, radial_time_range_view,
    ChronographSpec, RadialTimeRangeSpec,
};
pub use tubes_gauges::{
    liquid_column_view, paint_dot_matrix_marquee, paint_liquid_column, paint_nixie_display,
    DotMatrixSpec, LiquidColumnSpec, NixieSpec,
};
