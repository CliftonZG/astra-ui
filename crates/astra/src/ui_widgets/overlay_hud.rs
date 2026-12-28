#![forbid(unsafe_code)]

//! Opt-in gaming overlay HUD widgets and zero-allocation frametime telemetry.
//!
//! Designed for real-time performance overlays, esports HUD strips, center crosshairs,
//! and non-intrusive toast banners rendered through Astra's retained `DisplayList`
//! and `canvas_view` primitives (portable across wgpu, Metal, and software backends).

use crate::prelude::*;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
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
#[must_use]
pub fn fps_hud_pill(
    theme: &ThemeTokens,
    fps: f32,
    p1_low_fps: f32,
    frametime_ms: f32,
) -> impl View {
    let status = fps_status_color(theme, fps);
    container(
        row![8.0;
            dot(7.0).background(status),
            txt!("{:.0} FPS", fps.max(0.0)).font_size(12.0).bold(),
            txt!("1% {:.0}", p1_low_fps.max(0.0)).font_size(10.0).muted(),
            txt!("{:.1}ms", frametime_ms.max(0.0)).font_size(10.0).muted(),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(10.0, 5.0)
    .rounded(theme.radius_pill())
    .background(with_alpha(theme.background, 0.84))
    .border(1.0, with_alpha(status, 0.45))
}

/// Real-time frametime sparkline graph rendered via `canvas_view` with 60 FPS (`16.6ms`)
/// and 120 FPS (`8.3ms`) target reference hairlines.
///
/// Captures `*history` by value so rendering performs zero steady-state heap allocations.
#[must_use]
pub fn frametime_sparkline<const N: usize>(
    id: impl Into<String>,
    width: f32,
    height: f32,
    history: &FrametimeHistory<N>,
    accent: impl Into<Color>,
) -> impl View {
    let snapshot = *history;
    let line_color = to_rgba(accent.into());
    let bg_color = ColorRgba {
        r: 0.05,
        g: 0.06,
        b: 0.08,
        a: 0.80,
    };
    let border_color = ColorRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 0.14,
    };
    let target_60_color = ColorRgba {
        r: 0.96,
        g: 0.62,
        b: 0.04,
        a: 0.48,
    };
    let target_120_color = ColorRgba {
        r: 0.06,
        g: 0.73,
        b: 0.51,
        a: 0.48,
    };

    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        paint_frametime_sparkline(
            rect,
            &snapshot,
            line_color,
            bg_color,
            border_color,
            target_60_color,
            target_120_color,
            dl,
        );
    })
}

#[allow(clippy::too_many_arguments)]
fn paint_frametime_sparkline<const N: usize>(
    rect: Rect,
    history: &FrametimeHistory<N>,
    line_color: ColorRgba,
    bg_color: ColorRgba,
    border_color: ColorRgba,
    target_60_color: ColorRgba,
    target_120_color: ColorRgba,
    dl: &mut DisplayList,
) {
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: 6.0,
        color: bg_color,
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: 6.0,
        width: 1.0,
        color: border_color,
    });

    let pad = 4.0;
    let plot_x = rect.x + pad;
    let plot_y = rect.y + pad;
    let plot_w = (rect.width - pad * 2.0).max(1.0);
    let plot_h = (rect.height - pad * 2.0).max(1.0);

    let mut peak_ms = 24.0_f32;
    for ms in history.iter_ordered() {
        if ms > peak_ms {
            peak_ms = ms;
        }
    }
    let y_max = peak_ms * 1.1;

    let y_for_ms = |ms: f32| -> f32 {
        let frac = (ms / y_max).clamp(0.0, 1.0);
        plot_y + plot_h * (1.0 - frac)
    };

    // 60 FPS (16.67ms) and 120 FPS (8.33ms) reference hairlines.
    for (target_ms, color) in [
        (TARGET_60_FPS_MS, target_60_color),
        (TARGET_120_FPS_MS, target_120_color),
    ] {
        let y = y_for_ms(target_ms).round();
        dl.push(DrawCommand::Hairline {
            x0: plot_x,
            y0: y,
            x1: plot_x + plot_w,
            y1: y,
            color,
        });
    }

    let count = history.len();
    if count == 0 {
        return;
    }
    if count == 1 {
        if let Some(ms) = history.latest_ms() {
            dl.push(DrawCommand::Circle {
                center: (plot_x + plot_w * 0.5, y_for_ms(ms)),
                radius: 2.0,
                fill: Some(line_color),
                stroke: None,
            });
        }
        return;
    }

    let step_x = plot_w / (count - 1) as f32;
    let mut prev: Option<(f32, f32)> = None;
    for (i, ms) in history.iter_ordered().enumerate() {
        let pt = (plot_x + i as f32 * step_x, y_for_ms(ms));
        if let Some(start) = prev {
            dl.push(DrawCommand::Line {
                start,
                end: pt,
                width: 1.5,
                color: line_color,
            });
        }
        prev = Some(pt);
    }
}

/// Sleek translucent top-corner gaming telemetry HUD strip displaying FPS, 1% low,
/// GPU frame time, p99 latency, and VRAM usage.
#[must_use]
pub fn gaming_telemetry_bar(
    theme: &ThemeTokens,
    fps: f32,
    p1_low: f32,
    gpu_ms: f32,
    lat_p99_ms: f32,
    vram_mb: f32,
) -> impl View {
    let status = fps_status_color(theme, fps);
    container(
        row![10.0;
            row![6.0;
                dot(7.0).background(status),
                txt!("{:.0}", fps.max(0.0)).font_size(13.0).bold(),
                txt!("FPS").font_size(10.0).muted(),
            ]
            .align_items(CrossAlign::Center),
            vertical_divider(),
            telemetry_metric("1%", format!("{:.0}", p1_low.max(0.0))),
            vertical_divider(),
            telemetry_metric("GPU", format!("{:.1}ms", gpu_ms.max(0.0))),
            vertical_divider(),
            telemetry_metric("P99", format!("{:.1}ms", lat_p99_ms.max(0.0))),
            vertical_divider(),
            telemetry_metric("VRAM", format!("{:.0}MB", vram_mb.max(0.0))),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(12.0, 6.0)
    .rounded(theme.radius_md())
    .background(with_alpha(theme.background, 0.80))
    .frosted_glass(10.0)
    .border(1.0, theme.border())
}

fn telemetry_metric(label: &str, value: String) -> impl View {
    row![4.0;
        txt!("{}", label).font_size(10.0).muted(),
        txt!("{}", value).font_size(11.0).semibold(),
    ]
    .align_items(CrossAlign::Center)
}

/// Crisp pixel-aligned center crosshair rendered via `canvas_view`.
///
/// `size` is the total bounding square in logical pixels, `gap` is the center gap radius
/// from the midpoint to each arm, and `thickness` is the stroke width of each arm.
#[must_use]
pub fn crosshair_overlay(
    id: impl Into<String>,
    size: f32,
    gap: f32,
    thickness: f32,
    color: impl Into<Color>,
) -> impl View {
    let size = size.max(4.0);
    let gap = gap.max(0.0);
    let thickness = thickness.max(1.0).round();
    let rgba = to_rgba(color.into());

    canvas_view(id, size, size, move |rect: Rect, dl: &mut DisplayList| {
        let cx = (rect.x + rect.width * 0.5).round();
        let cy = (rect.y + rect.height * 0.5).round();
        let half_t = (thickness * 0.5).floor();
        let arm_len = ((rect.width.min(rect.height) * 0.5) - gap).max(1.0).round();
        let gap_px = gap.round();

        // Top, bottom, left, right pixel-aligned arms.
        let arms = [
            Rect::new(cx - half_t, cy - gap_px - arm_len, thickness, arm_len),
            Rect::new(cx - half_t, cy + gap_px, thickness, arm_len),
            Rect::new(cx - gap_px - arm_len, cy - half_t, arm_len, thickness),
            Rect::new(cx + gap_px, cy - half_t, arm_len, thickness),
        ];
        for arm in arms {
            dl.push(DrawCommand::FillRect {
                rect: arm,
                color: rgba,
            });
        }
    })
}

/// Non-intrusive achievement or status toast banner with a semantic accent bar.
#[must_use]
pub fn hud_toast(
    theme: &ThemeTokens,
    title: &str,
    subtitle: &str,
    accent: impl Into<Color>,
) -> impl View {
    let accent = accent.into();
    container(
        row![10.0;
            container(spacer())
                .width(3.0)
                .height(28.0)
                .rounded(theme.radius_pill())
                .background(accent),
            col![2.0;
                txt!("{}", title).font_size(12.0).bold(),
                txt!("{}", subtitle).font_size(11.0).muted(),
            ],
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(12.0, 9.0)
    .rounded(theme.radius_md())
    .background(with_alpha(theme.surface, 0.88))
    .frosted_glass(12.0)
    .border(1.0, with_alpha(accent, 0.45))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet};

    #[test]
    fn frametime_history_ring_buffer_wraps_and_preserves_order() {
        let mut hist: FrametimeHistory<4> = FrametimeHistory::new();
        assert!(hist.is_empty());
        assert_eq!(hist.capacity(), 4);
        assert_eq!(hist.latest_ms(), None);

        for ms in [10.0, 12.0, 14.0, 16.0, 18.0, 20.0] {
            hist.push_ms(ms);
        }
        assert_eq!(hist.len(), 4);
        assert_eq!(hist.latest_ms(), Some(20.0));
        let ordered: Vec<f32> = hist.iter_ordered().collect();
        assert_eq!(ordered, vec![14.0, 16.0, 18.0, 20.0]);
    }

    #[test]
    fn frametime_history_computes_avg_fps_p99_and_p1_low() {
        let mut hist: FrametimeHistory<100> = FrametimeHistory::new();
        for _ in 0..99 {
            hist.push_ms(8.0);
        }
        hist.push_ms(25.0);

        // Mean frametime is (99 * 8 + 25) / 100 = 8.17 ms -> ~122.4 FPS.
        assert!((hist.avg_ms() - 8.17).abs() < 0.01);
        assert!((hist.avg_fps() - (1000.0 / 8.17)).abs() < 0.1);
        // Worst 1% frametime is 25.0 ms -> 40.0 FPS 1% low.
        assert!((hist.p99_ms() - 25.0).abs() < 0.001);
        assert!((hist.p1_low_fps() - 40.0).abs() < 0.01);
    }

    #[test]
    fn frametime_history_ignores_invalid_samples_and_handles_empty() {
        let mut hist: FrametimeHistory<8> = FrametimeHistory::new();
        assert_eq!(hist.avg_fps(), 0.0);
        assert_eq!(hist.p99_ms(), 0.0);
        assert_eq!(hist.p1_low_fps(), 0.0);

        hist.push_ms(0.0);
        hist.push_ms(-5.0);
        hist.push_ms(f32::NAN);
        hist.push_ms(f32::INFINITY);
        assert!(hist.is_empty());

        hist.push_ms(16.0);
        assert_eq!(hist.len(), 1);
        assert!((hist.avg_fps() - 62.5).abs() < 0.01);

        hist.clear();
        assert!(hist.is_empty());
    }

    #[test]
    fn fps_status_color_uses_semantic_thresholds() {
        let theme = ThemeTokens::dark();
        assert_eq!(fps_status_color(&theme, 120.0), theme.success());
        assert_eq!(fps_status_color(&theme, 60.0), theme.success());
        assert_eq!(fps_status_color(&theme, 45.0), theme.warning());
        assert_eq!(fps_status_color(&theme, 24.0), theme.danger());
        assert_eq!(fps_status_color(&theme, f32::NAN), theme.danger());
    }

    #[test]
    fn sparkline_and_crosshair_emit_expected_display_commands() {
        clear_canvas_painters();
        let theme = ThemeTokens::dark();
        let mut hist = FrametimeHistory::<16>::new();
        for ms in [8.2, 8.4, 16.5, 9.1, 8.3] {
            hist.push_ms(ms);
        }

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let view = col![8.0;
            frametime_sparkline("hud-spark", 180.0, 52.0, &hist, theme.accent),
            crosshair_overlay("hud-xhair", 24.0, 4.0, 2.0, Color::WHITE),
        ];
        app.mount_and_render(
            view,
            Constraints {
                max_width: 400.0,
                max_height: 300.0,
            },
        );

        let dl = app.display_list();
        let hairlines = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
            .count();
        let lines = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Line { .. }))
            .count();
        let fills = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::FillRect { .. }))
            .count();

        assert!(hairlines >= 2, "expected 60fps & 120fps reference hairlines");
        assert_eq!(lines, 4, "expected 4 line segments for 5 samples");
        assert!(fills >= 4, "expected 4 crosshair arms");
        clear_canvas_painters();
    }

    #[test]
    fn hud_composite_widgets_mount_and_render() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let view = col![8.0;
            fps_hud_pill(&theme, 144.0, 118.0, 6.9),
            gaming_telemetry_bar(&theme, 144.0, 118.0, 4.2, 7.8, 6144.0),
            hud_toast(&theme, "Achievement Unlocked", "Zero dropped frames", theme.success()),
        ];
        let stats = app.mount_and_render(
            view,
            Constraints {
                max_width: 800.0,
                max_height: 400.0,
            },
        );
        assert!(stats.layouts_recomputed > 0);
        assert!(!app.display_list().commands.is_empty());
    }
}
