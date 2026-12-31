//! Everyday Appliance & Focus Metaphors:
//! - Nest-style smart thermostat dial (`thermostat_dial_view`)
//! - Braun / Time-Timer receding red-wedge countdown dial (`time_timer_view`)
//! - Smart Kelvin light dimmer & radial glow halo (`kelvin_dimmer_view`)
//! - Analog hanging / postal weigh scale with tare (`analog_scale_view`)

mod dimmer_scale;
mod thermostat_timer;

pub use dimmer_scale::{
    analog_scale_view, kelvin_dimmer_view, paint_analog_scale, paint_kelvin_dimmer,
    AnalogScaleSpec, KelvinDimmerSpec,
};
pub use thermostat_timer::{
    paint_thermostat_dial, paint_time_timer, thermostat_dial_view, time_timer_view,
    ThermostatSpec, TimeTimerSpec,
};
