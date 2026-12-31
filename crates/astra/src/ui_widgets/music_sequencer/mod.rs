//! Musical Instruments & Sequencer Metaphors:
//! - TR-808 / 909 16-step drum sequencer (`step_sequencer_view`)
//! - Spinning vinyl turntable platter & tonearm (`vinyl_turntable_view`)
//! - Guitar chord fretboard diagram (`fretboard_view`)
//! - Thermal waterfall spectrogram (`paint_spectrogram`)

mod fretboard_spec;
mod sequencer_vinyl;

pub use fretboard_spec::{
    fretboard_view, paint_fretboard, paint_spectrogram, FretboardSpec, SpectrogramSpec,
};
pub use sequencer_vinyl::{
    paint_step_sequencer, paint_vinyl_turntable, step_sequencer_view, vinyl_turntable_view,
    StepSequencerSpec, VinylTurntableSpec,
};
