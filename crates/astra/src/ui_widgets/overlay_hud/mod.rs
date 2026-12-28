#![forbid(unsafe_code)]
//! Opt-in gaming overlay HUD widgets and zero-allocation frametime telemetry.
//!
//! Designed for real-time performance overlays, esports HUD strips, center crosshairs,
//! and non-intrusive toast banners rendered through Astra's retained `DisplayList`
//! and `canvas_view` primitives (portable across wgpu, Metal, and software backends).

mod widgets;
pub use widgets::*;



use astra_render::ColorRgba;
use astra_style_layout::{Color, ThemeTokens};

/// Default ring-buffer sample capacity for [`FrametimeHistory`] (~2 seconds at 60 FPS).
pub const DEFAULT_FRAMETIME_CAPACITY: usize = 120;

/// Target frametime for 60 FPS in milliseconds (`16.667 ms`).
pub const TARGET_60_FPS_MS: f32 = 1000.0 / 60.0;

/// Target frametime for 120 FPS in milliseconds (`8.333 ms`).
pub const TARGET_120_FPS_MS: f32 = 1000.0 / 120.0;

fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

/// Maps an FPS reading to a semantic green / amber / red threshold color.
#[must_use]
pub fn fps_status_color(theme: &ThemeTokens, fps: f32) -> Color {
    if !fps.is_finite() || fps < 30.0 {
        theme.danger()
    } else if fps < 60.0 {
        theme.warning()
    } else {
        theme.success()
    }
}

/// Fixed-capacity, stack-allocated ring buffer for real-time frametime telemetry.
///
/// Performs zero heap allocations on push, iteration, and percentile calculation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrametimeHistory<const N: usize = DEFAULT_FRAMETIME_CAPACITY> {
    samples: [f32; N],
    write_idx: usize,
    len: usize,
}

impl<const N: usize> Default for FrametimeHistory<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> FrametimeHistory<N> {
    /// Creates an empty frametime ring buffer with fixed capacity `N`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            samples: [0.0; N],
            write_idx: 0,
            len: 0,
        }
    }

    /// Returns the fixed sample capacity `N`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the number of recorded samples (`<= N`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when no samples have been recorded yet.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Resets the ring buffer without allocating.
    pub fn clear(&mut self) {
        self.write_idx = 0;
        self.len = 0;
    }

    /// Records a new frametime sample in milliseconds.
    ///
    /// Non-finite or non-positive (`<= 0.0`) values are ignored so derived FPS metrics stay valid.
    pub fn push_ms(&mut self, ms: f32) {
        if N == 0 || !ms.is_finite() || ms <= 0.0 {
            return;
        }
        self.samples[self.write_idx] = ms;
        self.write_idx = (self.write_idx + 1) % N;
        if self.len < N {
            self.len += 1;
        }
    }

    /// Returns the most recently pushed frametime in milliseconds, if any.
    #[must_use]
    pub fn latest_ms(&self) -> Option<f32> {
        if self.len == 0 || N == 0 {
            return None;
        }
        let idx = if self.write_idx == 0 {
            N - 1
        } else {
            self.write_idx - 1
        };
        Some(self.samples[idx])
    }

    /// Returns the arithmetic mean frametime in milliseconds, or `0.0` if empty.
    #[must_use]
    pub fn avg_ms(&self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let mut sum = 0.0_f64;
        for ms in self.iter_ordered() {
            sum += f64::from(ms);
        }
        (sum / self.len as f64) as f32
    }

    /// Returns the average FPS derived from recorded frametimes, or `0.0` if empty.
    #[must_use]
    pub fn avg_fps(&self) -> f32 {
        let avg = self.avg_ms();
        if avg > 0.0 {
            1000.0 / avg
        } else {
            0.0
        }
    }

    /// Returns the 99th-percentile (worst 1%) frametime in milliseconds, or `0.0` if empty.
    ///
    /// Uses a stack-allocated scratch array (`[f32; N]`) so there are zero heap allocations.
    #[must_use]
    pub fn p99_ms(&self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let mut scratch = [0.0_f32; N];
        for (dst, src) in scratch.iter_mut().zip(self.iter_ordered()) {
            *dst = src;
        }
        let active = &mut scratch[..self.len];
        active.sort_unstable_by(f32::total_cmp);
        let idx = ((self.len as f32 * 0.99).floor() as usize).min(self.len - 1);
        active[idx]
    }

    /// Returns the 1%-low FPS derived from [`Self::p99_ms`], or `0.0` if empty.
    #[must_use]
    pub fn p1_low_fps(&self) -> f32 {
        let p99 = self.p99_ms();
        if p99 > 0.0 {
            1000.0 / p99
        } else {
            0.0
        }
    }

    /// Iterates recorded frametime samples in chronological order (oldest to newest).
    #[must_use]
    pub fn iter_ordered(&self) -> FrametimeIter<'_, N> {
        let start = if self.len < N { 0 } else { self.write_idx };
        FrametimeIter {
            history: self,
            start,
            front: 0,
            back: self.len,
        }
    }
}

/// Zero-allocation chronological iterator over [`FrametimeHistory`].
pub struct FrametimeIter<'a, const N: usize> {
    history: &'a FrametimeHistory<N>,
    start: usize,
    front: usize,
    back: usize,
}

impl<const N: usize> Iterator for FrametimeIter<'_, N> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.front >= self.back || N == 0 {
            return None;
        }
        let idx = (self.start + self.front) % N;
        self.front += 1;
        Some(self.history.samples[idx])
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.back.saturating_sub(self.front);
        (remaining, Some(remaining))
    }
}

impl<const N: usize> DoubleEndedIterator for FrametimeIter<'_, N> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front >= self.back || N == 0 {
            return None;
        }
        self.back -= 1;
        let idx = (self.start + self.back) % N;
        Some(self.history.samples[idx])
    }
}

impl<const N: usize> ExactSizeIterator for FrametimeIter<'_, N> {}

/// Ultra-compact high-contrast FPS / 1%-low badge with a semantic green/amber/red threshold dot.
#[cfg(test)]
mod tests;
