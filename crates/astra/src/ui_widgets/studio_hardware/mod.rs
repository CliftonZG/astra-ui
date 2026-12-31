//! Physical hardware & audio/studio UI metaphors:
//! - Motorized / linear channel faders with dB scale & integrated stereo LED meter
//! - Segmented LED peak-hold meter & vintage warm-backlit analog VU needle meter
//! - 7-segment LED display & mechanical split-flap flip clock
//! - Bat-handle hardware toggle, MPC/Launchpad illuminated pad grid, and DIP switch bank
//! - Spring-return pitch-bend & friction modulation wheels

pub mod displays_switches;
pub mod fader_meter;

pub use displays_switches::{
    bat_toggle_view, dip_switch_bank_view, mod_wheel_view, pad_grid_view, paint_bat_toggle,
    paint_dip_switch_bank, paint_flip_clock, paint_mod_wheel, paint_pad_grid,
    paint_seven_segment_display,
};
pub use fader_meter::{
    channel_fader_view, paint_analog_vu_meter, paint_channel_fader, paint_led_meter, AnalogVuSpec,
    ChannelFaderSpec, LedMeterSpec,
};
