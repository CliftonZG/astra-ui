//! Music theory & audio DSP timing helpers for DAWs, tuners, and interactive lessons.

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Converts a MIDI note number (`0..=127`) to frequency in Hz (`A4 = 69 -> 440.0 Hz`).
#[must_use]
pub fn midi_to_hz(note: u8) -> f64 {
    440.0 * 2.0_f64.powf((f64::from(note) - 69.0) / 12.0)
}

/// Formats a MIDI note number into scientific pitch notation (e.g., `60 -> "C4"`).
#[must_use]
pub fn midi_to_name(note: u8) -> String {
    let idx = usize::from(note % 12);
    let octave = i32::from(note / 12) - 1;
    format!("{}{octave}", NOTE_NAMES[idx])
}

/// Converts tempo in BPM to milliseconds per quarter-note beat.
#[must_use]
pub fn bpm_to_ms(bpm: f64) -> Option<f64> {
    (bpm > 0.0 && bpm.is_finite()).then_some(60_000.0 / bpm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_midi_pitch_and_bpm() {
        assert!((midi_to_hz(69) - 440.0).abs() < 1e-6);
        assert_eq!(midi_to_name(60), "C4");
        assert_eq!(midi_to_name(69), "A4");
        assert_eq!(bpm_to_ms(120.0), Some(500.0));
    }
}
