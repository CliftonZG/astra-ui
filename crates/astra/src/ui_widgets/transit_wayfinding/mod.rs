//! Transit, Wayfinding & Venue Metaphors:
//! - Subway / metro schematic line map (`subway_map_view`)
//! - Cinema / flight seat-map selector (`seat_map_view`)
//! - Multi-row Solari split-flap departure board (`paint_solari_board`)
//! - Illuminated elevator floor indicator & call panel (`elevator_panel_view`)

mod boards_elevator;
mod transit_seat;

pub use boards_elevator::{
    elevator_panel_view, paint_elevator_panel, paint_solari_board, ElevatorPanelSpec,
    SolariBoardSpec, SolariRow,
};
pub use transit_seat::{
    paint_seat_map, paint_subway_map, seat_map_view, subway_map_view, SeatMapSpec, SeatState,
    SubwayMapSpec,
};
