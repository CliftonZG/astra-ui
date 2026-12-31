//! Retro Media, Scope & Gaming HUD Metaphors:
//! - Cassette tape transport with rotating spoked reels (`cassette_transport_view`)
//! - CRT oscilloscope / XY Lissajous phosphor scope (`oscilloscope_view`)
//! - Virtual 8-way arcade fightstick & button cluster (`arcade_stick_view`)
//! - Tactical HUD bar with damage-lag ghost fill & corner brackets (`paint_tactical_hud_bar`)

mod arcade_hud;
mod media_scope;

pub use arcade_hud::{
    arcade_stick_view, paint_arcade_stick, paint_tactical_hud_bar, ArcadeStickSpec,
    TacticalHudSpec,
};
pub use media_scope::{
    cassette_transport_view, oscilloscope_view, paint_cassette_transport, paint_oscilloscope,
    CassetteTransportSpec, OscilloscopeSpec,
};
