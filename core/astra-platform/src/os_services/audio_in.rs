//! Cross-platform microphone / audio input capture contracts and test ring buffer.

use std::collections::VecDeque;

/// Desired audio capture stream format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioInputConfig {
    pub sample_rate_hz: u32,
    pub channels: u16,
}

impl Default for AudioInputConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: 48_000,
            channels: 1,
        }
    }
}

/// OCP port implemented by native microphone backends (CoreAudio, WASAPI, PipeWire, AAudio, WebAudio).
pub trait AudioInputPort {
    fn start(&mut self, config: AudioInputConfig) -> Result<(), String>;
    fn pause(&mut self);
    fn stop(&mut self);
    fn is_recording(&self) -> bool;
    fn sample_rate_hz(&self) -> u32;
    /// Drains captured interleaved `f32` PCM samples in `[-1.0, 1.0]` without blocking.
    fn drain_samples(&mut self, max_samples: usize) -> Vec<f32>;
}

/// No-op microphone adapter for headless runners and platforms without audio capture.
#[derive(Debug, Default)]
pub struct NoopAudioInputPort {
    recording: bool,
    config: AudioInputConfig,
}

impl AudioInputPort for NoopAudioInputPort {
    fn start(&mut self, config: AudioInputConfig) -> Result<(), String> {
        self.config = config;
        self.recording = true;
        Ok(())
    }

    fn pause(&mut self) {
        self.recording = false;
    }

    fn stop(&mut self) {
        self.recording = false;
    }

    fn is_recording(&self) -> bool {
        self.recording
    }

    fn sample_rate_hz(&self) -> u32 {
        self.config.sample_rate_hz
    }

    fn drain_samples(&mut self, _max_samples: usize) -> Vec<f32> {
        Vec::new()
    }
}

/// Bounded PCM ring-buffer capture port for synthetic feeds, previews, and deterministic tests.
#[derive(Debug)]
pub struct RingAudioInput {
    samples: VecDeque<f32>,
    capacity: usize,
    recording: bool,
    config: AudioInputConfig,
}

impl RingAudioInput {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(64);
        Self {
            samples: VecDeque::with_capacity(cap.min(4096)),
            capacity: cap,
            recording: false,
            config: AudioInputConfig::default(),
        }
    }

    /// Appends PCM samples into the ring buffer, dropping oldest samples when full.
    pub fn push_samples(&mut self, chunk: &[f32]) {
        if !self.recording {
            return;
        }
        for &s in chunk {
            if self.samples.len() >= self.capacity {
                self.samples.pop_front();
            }
            self.samples.push_back(s.clamp(-1.0, 1.0));
        }
    }

    /// Number of buffered PCM samples waiting to be drained.
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

impl AudioInputPort for RingAudioInput {
    fn start(&mut self, config: AudioInputConfig) -> Result<(), String> {
        self.config = config;
        self.recording = true;
        Ok(())
    }

    fn pause(&mut self) {
        self.recording = false;
    }

    fn stop(&mut self) {
        self.recording = false;
    }

    fn is_recording(&self) -> bool {
        self.recording
    }

    fn sample_rate_hz(&self) -> u32 {
        self.config.sample_rate_hz
    }

    fn drain_samples(&mut self, max_samples: usize) -> Vec<f32> {
        let take = max_samples.min(self.samples.len());
        self.samples.drain(..take).collect()
    }
}

/// Computes `(rms, peak)` amplitude levels normalized to `0.0..=1.0`.
#[must_use]
pub fn compute_rms_peak(samples: &[f32]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq = 0.0_f64;
    let mut peak = 0.0_f32;
    for &s in samples {
        let v = s.abs().clamp(0.0, 1.0);
        peak = peak.max(v);
        sum_sq += f64::from(v) * f64::from(v);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    (rms.clamp(0.0, 1.0), peak)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_audio_input_captures_bounds_and_computes_levels() {
        let mut mic = RingAudioInput::new(64);
        mic.push_samples(&[0.5; 4]);
        assert!(mic.is_empty(), "ignores input while not recording");

        mic.start(AudioInputConfig::default()).expect("start");
        let chunk = [0.0, 0.5, -0.5, 1.0, -1.0];
        mic.push_samples(&chunk);
        let drained = mic.drain_samples(16);
        assert_eq!(drained.len(), 5);
        let (rms, peak) = compute_rms_peak(&drained);
        assert!((peak - 1.0).abs() < 1e-5);
        assert!(rms > 0.6 && rms < 0.8);

        mic.stop();
        assert!(!mic.is_recording());
    }
}
