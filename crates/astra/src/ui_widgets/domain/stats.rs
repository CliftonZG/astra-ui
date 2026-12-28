//! Descriptive statistics, linear regression, and histogram binning for live data dashboards.

/// Summary statistics for a numeric sample slice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SummaryStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub std_dev: f64,
    pub median: f64,
}

/// Computes descriptive statistics for `samples`, returning `None` if empty.
#[must_use]
pub fn summarize(samples: &[f64]) -> Option<SummaryStats> {
    if samples.is_empty() {
        return None;
    }
    let count = samples.len();
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let min = sorted[0];
    let max = sorted[count - 1];
    let mean = samples.iter().sum::<f64>() / count as f64;
    let var = samples.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / count as f64;
    let mid = count / 2;
    let median = if count % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) * 0.5
    };
    Some(SummaryStats {
        count,
        min,
        max,
        mean,
        std_dev: var.sqrt(),
        median,
    })
}

/// Fits an ordinary least-squares line `y = slope * x + intercept` with `R²`.
#[must_use]
pub fn linear_regression(xs: &[f64], ys: &[f64]) -> Option<(f64, f64, f64)> {
    let n = xs.len().min(ys.len());
    if n < 2 {
        return None;
    }
    let mx = xs[..n].iter().sum::<f64>() / n as f64;
    let my = ys[..n].iter().sum::<f64>() / n as f64;
    let sxx: f64 = xs[..n].iter().map(|x| (x - mx).powi(2)).sum();
    if sxx == 0.0 {
        return None;
    }
    let sxy: f64 = xs[..n]
        .iter()
        .zip(&ys[..n])
        .map(|(x, y)| (x - mx) * (y - my))
        .sum();
    let syy: f64 = ys[..n].iter().map(|y| (y - my).powi(2)).sum();
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let r2 = if syy == 0.0 {
        1.0
    } else {
        (sxy * sxy) / (sxx * syy)
    };
    Some((slope, intercept, r2))
}

/// Partitions `samples` into `bin_count` equal-width histogram buckets.
#[must_use]
pub fn histogram_bins(samples: &[f64], bin_count: usize) -> Vec<usize> {
    let bins = bin_count.max(1);
    let mut counts = vec![0usize; bins];
    let Some(s) = summarize(samples) else {
        return counts;
    };
    let span = s.max - s.min;
    if span <= 0.0 {
        counts[0] = samples.len();
        return counts;
    }
    for &v in samples {
        let norm = ((v - s.min) / span).clamp(0.0, 1.0);
        let idx = ((norm * bins as f64).floor() as usize).min(bins - 1);
        counts[idx] += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_regresses_and_bins_cleanly() {
        let s = summarize(&[1.0, 2.0, 3.0, 4.0]).unwrap();
        assert_eq!(s.mean, 2.5);
        assert_eq!(s.median, 2.5);
        let (slope, intercept, r2) = linear_regression(&[0.0, 1.0, 2.0], &[1.0, 3.0, 5.0]).unwrap();
        assert!((slope - 2.0).abs() < 1e-9);
        assert!((intercept - 1.0).abs() < 1e-9);
        assert!((r2 - 1.0).abs() < 1e-9);
        assert_eq!(histogram_bins(&[0.0, 0.2, 0.9, 1.0], 2), vec![2, 2]);
    }
}
