//! Frame budget tracking, rolling percentiles, and dropped-frame detection.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Target display refresh rate used to derive the per-frame time budget.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum RefreshTarget {
    /// 60 Hz display target (`~16.67 ms` per frame).
    Hz60,
    /// 120 Hz display target (`~8.33 ms` per frame).
    Hz120,
    /// Custom refresh rate in Hertz.
    Custom(f64),
}

impl RefreshTarget {
    /// Returns the target refresh rate in Hertz.
    #[must_use]
    pub fn hz(&self) -> f64 {
        match *self {
            Self::Hz60 => 60.0,
            Self::Hz120 => 120.0,
            Self::Custom(hz) => hz.max(1.0),
        }
    }

    /// Returns the per-frame time budget in milliseconds.
    #[must_use]
    pub fn budget_ms(&self) -> f64 {
        1000.0 / self.hz()
    }
}

/// Metrics recorded for a single rendered frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameSample {
    /// Monotonic frame index.
    pub frame_index: u64,
    /// Total frame duration in milliseconds.
    pub frame_time_ms: f64,
    /// `true` when the frame used partial damage repaint rather than a full repaint.
    pub partial_repaint: bool,
    /// Number of backdrop blur surfaces rebuilt during this frame.
    pub blur_rebuilds: u32,
    /// `true` when `frame_time_ms` exceeded the active frame budget.
    pub dropped: bool,
}

/// Rolling frame-time budget tracker supporting 60 Hz and 120 Hz targets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameBudget {
    target: RefreshTarget,
    window_capacity: usize,
    samples: VecDeque<FrameSample>,
    total_frames: u64,
    dropped_frames: u64,
    partial_frames: u64,
    full_frames: u64,
    total_blur_rebuilds: u64,
}

impl FrameBudget {
    /// Creates a new tracker with the given refresh target and rolling window size.
    #[must_use]
    pub fn new(target: RefreshTarget, window_capacity: usize) -> Self {
        Self {
            target,
            window_capacity: window_capacity.max(1),
            samples: VecDeque::new(),
            total_frames: 0,
            dropped_frames: 0,
            partial_frames: 0,
            full_frames: 0,
            total_blur_rebuilds: 0,
        }
    }

    /// Creates a tracker targeting 60 Hz.
    #[must_use]
    pub fn hz60(window_capacity: usize) -> Self {
        Self::new(RefreshTarget::Hz60, window_capacity)
    }

    /// Creates a tracker targeting 120 Hz.
    #[must_use]
    pub fn hz120(window_capacity: usize) -> Self {
        Self::new(RefreshTarget::Hz120, window_capacity)
    }

    /// Returns the active refresh rate target.
    #[must_use]
    pub fn target(&self) -> RefreshTarget {
        self.target
    }

    /// Updates the active refresh rate target for subsequent frames.
    pub fn set_target(&mut self, target: RefreshTarget) {
        self.target = target;
    }

    /// Returns the active per-frame budget in milliseconds.
    #[must_use]
    pub fn budget_ms(&self) -> f64 {
        self.target.budget_ms()
    }

    /// Records a frame sample, updates cumulative and rolling metrics, and returns the sample.
    pub fn record_frame(
        &mut self,
        frame_index: u64,
        frame_time_ms: f64,
        partial_repaint: bool,
        blur_rebuilds: u32,
    ) -> FrameSample {
        let clamped_time = frame_time_ms.max(0.0);
        let dropped = clamped_time > self.budget_ms();
        let sample = FrameSample {
            frame_index,
            frame_time_ms: clamped_time,
            partial_repaint,
            blur_rebuilds,
            dropped,
        };

        self.total_frames += 1;
        if dropped {
            self.dropped_frames += 1;
        }
        if partial_repaint {
            self.partial_frames += 1;
        } else {
            self.full_frames += 1;
        }
        self.total_blur_rebuilds += u64::from(blur_rebuilds);

        if self.samples.len() == self.window_capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
        sample
    }

    /// Computes a rolling percentile (in `[0.0, 100.0]`) over the window using nearest-rank.
    #[must_use]
    pub fn percentile_ms(&self, percentile: f64) -> Option<f64> {
        if self.samples.is_empty() {
            return None;
        }
        let mut times: Vec<f64> = self.samples.iter().map(|s| s.frame_time_ms).collect();
        times.sort_by(f64::total_cmp);
        let clamped = percentile.clamp(0.0, 100.0);
        let rank = ((clamped / 100.0) * times.len() as f64).ceil() as usize;
        let idx = rank.saturating_sub(1).min(times.len() - 1);
        Some(times[idx])
    }

    /// Returns the rolling p50 (median) frame time in milliseconds.
    #[must_use]
    pub fn p50_ms(&self) -> Option<f64> {
        self.percentile_ms(50.0)
    }

    /// Returns the rolling p95 frame time in milliseconds.
    #[must_use]
    pub fn p95_ms(&self) -> Option<f64> {
        self.percentile_ms(95.0)
    }

    /// Returns the rolling p99 frame time in milliseconds.
    #[must_use]
    pub fn p99_ms(&self) -> Option<f64> {
        self.percentile_ms(99.0)
    }

    /// Returns the cumulative ratio of partial repaints to total frames (`0.0..=1.0`).
    #[must_use]
    pub fn partial_ratio(&self) -> f64 {
        if self.total_frames == 0 {
            0.0
        } else {
            self.partial_frames as f64 / self.total_frames as f64
        }
    }

    /// Returns the cumulative ratio of full repaints to total frames (`0.0..=1.0`).
    #[must_use]
    pub fn full_ratio(&self) -> f64 {
        if self.total_frames == 0 {
            0.0
        } else {
            self.full_frames as f64 / self.total_frames as f64
        }
    }

    /// Returns the ratio of partial repaints inside the rolling window.
    #[must_use]
    pub fn window_partial_ratio(&self) -> f64 {
        if self.samples.is_empty() {
            0.0
        } else {
            let partial = self.samples.iter().filter(|s| s.partial_repaint).count();
            partial as f64 / self.samples.len() as f64
        }
    }

    /// Returns the ratio of full repaints inside the rolling window.
    #[must_use]
    pub fn window_full_ratio(&self) -> f64 {
        if self.samples.is_empty() {
            0.0
        } else {
            let full = self.samples.iter().filter(|s| !s.partial_repaint).count();
            full as f64 / self.samples.len() as f64
        }
    }

    /// Returns the cumulative count of recorded frames.
    #[must_use]
    pub fn total_frames(&self) -> u64 {
        self.total_frames
    }

    /// Returns the cumulative count of dropped frames.
    #[must_use]
    pub fn dropped_frames(&self) -> u64 {
        self.dropped_frames
    }

    /// Returns the number of dropped frames within the current rolling window.
    #[must_use]
    pub fn window_dropped_frames(&self) -> usize {
        self.samples.iter().filter(|s| s.dropped).count()
    }

    /// Returns `true` if the most recently recorded frame exceeded the frame budget.
    #[must_use]
    pub fn is_dropping_frames(&self) -> bool {
        self.samples.back().is_some_and(|s| s.dropped)
    }

    /// Returns the cumulative count of blur rebuilds across all recorded frames.
    #[must_use]
    pub fn blur_rebuild_count(&self) -> u64 {
        self.total_blur_rebuilds
    }

    /// Returns the total blur rebuilds within the current rolling window.
    #[must_use]
    pub fn window_blur_rebuilds(&self) -> u64 {
        self.samples
            .iter()
            .map(|s| u64::from(s.blur_rebuilds))
            .sum()
    }

    /// Returns the samples currently stored in the rolling window.
    #[must_use]
    pub fn samples(&self) -> &VecDeque<FrameSample> {
        &self.samples
    }

    /// Clears all recorded samples and cumulative counters.
    pub fn reset(&mut self) {
        self.samples.clear();
        self.total_frames = 0;
        self.dropped_frames = 0;
        self.partial_frames = 0;
        self.full_frames = 0;
        self.total_blur_rebuilds = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_targets_compute_expected_budgets() {
        assert!((RefreshTarget::Hz60.budget_ms() - 16.666_666_7).abs() < 0.001);
        assert!((RefreshTarget::Hz120.budget_ms() - 8.333_333_3).abs() < 0.001);
        assert!((RefreshTarget::Custom(144.0).budget_ms() - 6.944_444_4).abs() < 0.001);
    }

    #[test]
    fn percentiles_and_dropped_frames_track_rolling_window() {
        let mut budget = FrameBudget::hz120(10);
        assert_eq!(budget.p50_ms(), None);

        for i in 1..=10 {
            budget.record_frame(i, i as f64, i % 2 == 0, if i > 8 { 2 } else { 0 });
        }

        assert_eq!(budget.total_frames(), 10);
        assert_eq!(budget.p50_ms(), Some(5.0));
        assert_eq!(budget.p95_ms(), Some(10.0));
        assert_eq!(budget.p99_ms(), Some(10.0));
        assert_eq!(budget.dropped_frames(), 2);
        assert_eq!(budget.window_dropped_frames(), 2);
        assert!(budget.is_dropping_frames());
        assert_eq!(budget.blur_rebuild_count(), 4);
        assert!((budget.partial_ratio() - 0.5).abs() < f64::EPSILON);
        assert!((budget.full_ratio() - 0.5).abs() < f64::EPSILON);

        // Push another fast frame to confirm eviction from the 10-frame window.
        let fast = budget.record_frame(11, 2.0, true, 0);
        assert!(!fast.dropped);
        assert!(!budget.is_dropping_frames());
        assert_eq!(budget.samples().len(), 10);
        assert_eq!(budget.total_frames(), 11);
        assert_eq!(budget.dropped_frames(), 2);
        assert_eq!(budget.window_blur_rebuilds(), 4);
    }

    #[test]
    fn reset_clears_state() {
        let mut budget = FrameBudget::hz60(4);
        budget.record_frame(1, 20.0, false, 3);
        budget.reset();
        assert_eq!(budget.total_frames(), 0);
        assert_eq!(budget.dropped_frames(), 0);
        assert_eq!(budget.blur_rebuild_count(), 0);
        assert_eq!(budget.partial_ratio(), 0.0);
        assert_eq!(budget.p50_ms(), None);
    }
}
