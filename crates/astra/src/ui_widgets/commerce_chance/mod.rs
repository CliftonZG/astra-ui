//! Commerce, Cards & Interactive Chance Metaphors:
//! - Physical payment card preview with flip-to-CVV (`payment_card_view`)
//! - Interactive scratch-off metallic foil card (`scratch_card_view`)
//! - Rolling mechanical odometer (`odometer_view`)
//! - Prize / decision wheel spinner (`prize_wheel_view`)

mod card_scratch;
mod odometer_wheel;

pub use card_scratch::{
    paint_payment_card, paint_scratch_card, payment_card_view, scratch_card_view, PaymentCardSpec,
    ScratchCardSpec,
};
pub use odometer_wheel::{
    odometer_view, paint_odometer, paint_prize_wheel, prize_wheel_view, OdometerSpec,
    PrizeWheelSpec,
};
