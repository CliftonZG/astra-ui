//! Backend-agnostic procedural audio synthesis & PCM output port.
//!
//! Gives Astra apps WebAudio-style procedural sound capability (music tools, DSP labs,
//! sonification, interactive games) without tying core crates to an OS audio daemon.

use std::collections::VecDeque;

/// OCP port for streaming interleaved 32-bit float PCM audio samples (`-1.0..=1.0`).
pub trait AudioStreamPort {
    fn sample_rate(&self) -> u32;
    fn channels(&self) -> u16;
    fn push_interleaved(&mut self, samples: &[f32]);
    fn clear(&mut self);
}

/// No-op audio stream port for headless tests or muted hosts.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopAudioStreamPort {
    pub sample_rate: u32,
    pub channels: u16,
}

impl AudioStreamPort for NoopAudioStreamPort {
    fn sample_rate(&self) -> u32 {
        self.sample_rate.max(44_100)
    }
    fn channels(&self) -> u16 {
        self.channels.max(1)
    }
    fn push_interleaved(&mut self, _samples: &[f32]) {}
    fn clear(&mut self) {}
}

/// Bounded PCM ring buffer implementing [`AudioStreamPort`] for live audio callbacks & tests.
#[derive(Debug, Clone)]
pub struct RingAudioBuffer {
    sample_rate: u32,
    channels: u16,
    capacity: usize,
    samples: VecDeque<f32>,
}

impl RingAudioBuffer {
    #[must_use]
    pub fn new(sample_rate: u32, channels: u16, capacity: usize) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000),
            channels: channels.max(1),
            capacity: capacity.max(64),
            samples: VecDeque::with_capacity(capacity.max(64)),
        }
    }

    /// Drains up to `count` samples for consumption by a host audio backend.
    pub fn drain_into(&mut self, out: &mut [f32]) -> usize {
        let mut n = 0;
        for slot in out.iter_mut() {
            if let Some(s) = self.samples.pop_front() {
                *slot = s;
                n += 1;
            } else {
                *slot = 0.0;
            }
        }
        n
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

impl AudioStreamPort for RingAudioBuffer {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn push_interleaved(&mut self, samples: &[f32]) {
        for &s in samples {
            if self.samples.len() == self.capacity {
                self.samples.pop_front();
            }
            self.samples.push_back(s.clamp(-1.0, 1.0));
        }
    }
    fn clear(&mut self) {
        self.samples.clear();
    }
}

/// Basic procedural waveform shape for built-in synth voices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform {
    Sine,
    Square,
    Saw,
    Triangle,
}

/// Phase-continuous procedural oscillator for DSP labs, music apps, and sonification.
#[derive(Debug, Clone, Copy)]
pub struct Oscillator {
    pub waveform: Waveform,
    pub freq_hz: f32,
    pub amplitude: f32,
    phase: f32,
}

impl Oscillator {
    #[must_use]
    pub fn new(waveform: Waveform, freq_hz: f32, amplitude: f32) -> Self {
        Self {
            waveform,
            freq_hz: freq_hz.max(0.0),
            amplitude: amplitude.clamp(0.0, 1.0),
            phase: 0.0,
        }
    }

    /// Synthesizes the next mono sample at `sample_rate`.
    pub fn next_sample(&mut self, sample_rate: u32) -> f32 {
        let sr = sample_rate.max(1) as f32;
        let raw = match self.waveform {
            Waveform::Sine => (self.phase * std::f32::consts::TAU).sin(),
            Waveform::Square => {
                if self.phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Saw => 2.0 * self.phase - 1.0,
            Waveform::Triangle => 1.0 - 4.0 * (self.phase - 0.5).abs(),
        };
        self.phase = (self.phase + self.freq_hz / sr).fract();
        raw * self.amplitude
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oscillator_generates_bounded_samples_into_ring_buffer() {
        let mut buf = RingAudioBuffer::new(48_000, 1, 256);
        let mut osc = Oscillator::new(Waveform::Sine, 440.0, 0.5);
        let block: Vec<f32> = (0..128).map(|_| osc.next_sample(48_000)).collect();
        buf.push_interleaved(&block);
        assert_eq!(buf.len(), 128);
        let mut out = [0.0f32; 64];
        assert_eq!(buf.drain_into(&mut out), 64);
        assert!(out.iter().all(|&s| s.abs() <= 0.5001));
    }
}
