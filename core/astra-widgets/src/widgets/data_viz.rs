//! Backend-agnostic data visualization models (sparklines, bar charts, and pie/donut charts).

use serde::{Deserialize, Serialize};

/// Single `(x, y)` datum for continuous series and sparklines.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DataPoint {
    pub x: f32,
    pub y: f32,
}

/// Normalized screen-space polyline derived from raw [`DataPoint`] values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SparklineModel {
    pub points: Vec<DataPoint>,
    pub min_y: f32,
    pub max_y: f32,
}

impl SparklineModel {
    /// Builds a sparkline model computing finite `[min_y, max_y]` bounds.
    #[must_use]
    pub fn from_values(values: &[f32]) -> Self {
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let points = values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let y = if v.is_finite() { v } else { 0.0 };
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                DataPoint { x: i as f32, y }
            })
            .collect();
        if !min_y.is_finite() {
            min_y = 0.0;
            max_y = 0.0;
        }
        Self {
            points,
            min_y,
            max_y,
        }
    }

    /// Maps data points into normalized `[0.0, 1.0]` coordinates (`y = 0.0` at bottom, `1.0` at top).
    #[must_use]
    pub fn normalized_points(&self) -> Vec<(f32, f32)> {
        let n = self.points.len();
        if n == 0 {
            return Vec::new();
        }
        let span_y = (self.max_y - self.min_y).max(1e-6);
        let max_x = (n.saturating_sub(1) as f32).max(1.0);
        self.points
            .iter()
            .map(|p| {
                let nx = if n == 1 {
                    0.5
                } else {
                    (p.x / max_x).clamp(0.0, 1.0)
                };
                let ny = ((p.y - self.min_y) / span_y).clamp(0.0, 1.0);
                (nx, ny)
            })
            .collect()
    }

    /// Returns the index of the data point closest to normalized horizontal position `norm_x` (`0.0..=1.0`).
    #[must_use]
    pub fn nearest_index(&self, norm_x: f32) -> Option<usize> {
        let n = self.points.len();
        if n == 0 {
            return None;
        }
        if n == 1 {
            return Some(0);
        }
        let idx = (norm_x.clamp(0.0, 1.0) * (n - 1) as f32).round() as usize;
        Some(idx.min(n - 1))
    }
}

/// Single labeled bar in a [`BarChartModel`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarDatum {
    pub label: String,
    pub value: f32,
}

/// Computed bar layout ratios for vertical or horizontal bar charts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarChartModel {
    pub bars: Vec<BarDatum>,
    pub max_value: f32,
}

impl BarChartModel {
    #[must_use]
    pub fn new(bars: Vec<BarDatum>) -> Self {
        let max_value = bars
            .iter()
            .map(|b| {
                if b.value.is_finite() {
                    b.value.max(0.0)
                } else {
                    0.0
                }
            })
            .fold(0.0_f32, f32::max);
        Self { bars, max_value }
    }

    /// Returns each bar's normalized height ratio in `[0.0, 1.0]`.
    #[must_use]
    pub fn normalized_heights(&self) -> Vec<f32> {
        if self.max_value <= 1e-6 {
            return vec![0.0; self.bars.len()];
        }
        self.bars
            .iter()
            .map(|b| (b.value.max(0.0) / self.max_value).clamp(0.0, 1.0))
            .collect()
    }
}

/// Single slice in a [`PieChartModel`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PieSlice {
    pub label: String,
    pub value: f32,
}

/// Resolved angular arc for one [`PieSlice`] in radians (`0..=TAU`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PieArc {
    pub start_rad: f32,
    pub sweep_rad: f32,
    pub fraction: f32,
}

/// Pie / donut chart model computing proportional radian arcs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PieChartModel {
    pub slices: Vec<PieSlice>,
}

impl PieChartModel {
    #[must_use]
    pub fn new(slices: Vec<PieSlice>) -> Self {
        Self { slices }
    }

    /// Computes normalized fractions and radian sweep angles summing to `2π`.
    #[must_use]
    pub fn arcs(&self) -> Vec<PieArc> {
        let total: f32 = self
            .slices
            .iter()
            .map(|s| {
                if s.value.is_finite() {
                    s.value.max(0.0)
                } else {
                    0.0
                }
            })
            .sum();
        if total <= 1e-6 {
            return self
                .slices
                .iter()
                .map(|_| PieArc {
                    start_rad: 0.0,
                    sweep_rad: 0.0,
                    fraction: 0.0,
                })
                .collect();
        }
        let mut cursor = 0.0_f32;
        self.slices
            .iter()
            .map(|s| {
                let fraction = (s.value.max(0.0) / total).clamp(0.0, 1.0);
                let sweep_rad = fraction * std::f32::consts::TAU;
                let arc = PieArc {
                    start_rad: cursor,
                    sweep_rad,
                    fraction,
                };
                cursor += sweep_rad;
                arc
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparkline_normalizes_and_hit_tests_nearest_point() {
        let spark = SparklineModel::from_values(&[10.0, 20.0, 30.0]);
        let norm = spark.normalized_points();
        assert_eq!(norm.len(), 3);
        assert!((norm[0].0 - 0.0).abs() < 1e-5 && (norm[0].1 - 0.0).abs() < 1e-5);
        assert!((norm[1].0 - 0.5).abs() < 1e-5 && (norm[1].1 - 0.5).abs() < 1e-5);
        assert!((norm[2].0 - 1.0).abs() < 1e-5 && (norm[2].1 - 1.0).abs() < 1e-5);
        assert_eq!(spark.nearest_index(0.49), Some(1));
        assert_eq!(spark.nearest_index(1.5), Some(2));
    }

    #[test]
    fn bar_and_pie_models_compute_normalized_ratios_and_arcs() {
        let bars = BarChartModel::new(vec![
            BarDatum {
                label: "A".into(),
                value: 25.0,
            },
            BarDatum {
                label: "B".into(),
                value: 50.0,
            },
        ]);
        let h = bars.normalized_heights();
        assert!((h[0] - 0.5).abs() < 1e-5 && (h[1] - 1.0).abs() < 1e-5);

        let pie = PieChartModel::new(vec![
            PieSlice {
                label: "Rust".into(),
                value: 3.0,
            },
            PieSlice {
                label: "Other".into(),
                value: 1.0,
            },
        ]);
        let arcs = pie.arcs();
        assert!((arcs[0].fraction - 0.75).abs() < 1e-5);
        assert!((arcs[1].fraction - 0.25).abs() < 1e-5);
        assert!((arcs[0].sweep_rad + arcs[1].sweep_rad - std::f32::consts::TAU).abs() < 1e-4);
    }
}
