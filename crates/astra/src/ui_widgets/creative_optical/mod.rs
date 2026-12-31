//! Creative, Optical & Modular Synthesis Metaphors:
//! - Modular synth patchbay with gravity-sagging cables (`patchbay_view`)
//! - Interactive cubic-bezier easing curve editor (`bezier_editor_view`)
//! - Circular HSV hue wheel & inner saturation/value picker (`hue_wheel_view`)
//! - Mechanical camera aperture iris & viewfinder dial (`aperture_iris_view`)

mod color_optics;
mod patchbay_curve;

pub use color_optics::{
    aperture_iris_view, hue_wheel_view, paint_aperture_iris, paint_hue_wheel, ApertureIrisSpec,
    HueWheelSpec,
};
pub use patchbay_curve::{
    bezier_editor_view, paint_bezier_editor, paint_patchbay, patchbay_view, BezierCurveSpec,
    PatchCable, PatchbaySpec,
};
