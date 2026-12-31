//! Aviation, Automotive & Telemetry Cockpit Metaphors:
//! - Artificial horizon / attitude indicator (`attitude_indicator_view`)
//! - Scrolling compass heading tape (`compass_tape_view`)
//! - Arc tachometer / shift-light speedometer cluster (`tachometer_view`)
//! - Phosphor radar / sonar sweep scope (`radar_scope_view`)

mod automotive_radar;
mod flight_instruments;

pub use automotive_radar::{
    paint_radar_scope, paint_tachometer, radar_scope_view, tachometer_view, RadarBlip,
    RadarScopeSpec, TachometerSpec,
};
pub use flight_instruments::{
    attitude_indicator_view, compass_tape_view, paint_attitude_indicator, paint_compass_tape,
    AttitudeSpec, CompassTapeSpec,
};
