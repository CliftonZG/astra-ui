//! Mechanical & Tactile Interaction Metaphors:
//! - Detented knurled jog/thumbwheel (`jog_wheel_view`)
//! - Discrete notched rotary selector switch (`rotary_selector_view`)
//! - Mechanical combination tumbler drum picker (`tumbler_lock_view`)
//! - Slide-to-confirm safety rail (`slide_to_confirm_view`)
//! - Hold-to-confirm radial charge ring (`hold_to_confirm_view`)
//! - Aviation guarded flip-cover safety switch (`guarded_switch_view`)

mod interlocks;
mod wheels_dials;

pub use interlocks::{
    guarded_switch_view, hold_to_confirm_view, paint_guarded_switch, paint_hold_to_confirm,
    paint_slide_to_confirm, slide_to_confirm_view, GuardedSwitchSpec, HoldConfirmSpec,
    SlideConfirmSpec,
};
pub use wheels_dials::{
    jog_wheel_view, paint_jog_wheel, paint_rotary_selector, paint_tumbler_lock,
    rotary_selector_view, tumbler_lock_view, JogWheelSpec, RotarySelectorSpec, TumblerLockSpec,
};
