//! Shared live performance metrics helpers for `astra-render-wgpu` examples.
//!
//! Keeps frame-time / FPS statistics and off-UI-thread RSS/CPU sampling in one
//! reusable place so example binaries stay small and consistent.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Rolling 120-frame FPS estimator reporting `(min, max, avg, median)`.
pub struct FpsWindow {
    samples: VecDeque<f32>,
    last_frame: Option<Instant>,
}

impl FpsWindow {
    pub fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(120),
            last_frame: None,
        }
    }

    pub fn record_frame(&mut self, now: Instant) {
        if let Some(prev) = self.last_frame {
            let dt = now.duration_since(prev).as_secs_f32();
            if dt > 0.0005 && dt < 0.25 {
                if self.samples.len() >= 120 {
                    self.samples.pop_front();
                }
                self.samples.push_back(1.0 / dt);
            }
        }
        self.last_frame = Some(now);
    }

    /// Returns `(min, max, avg, median)` FPS over the rolling active window.
    pub fn summary(&self) -> (f32, f32, f32, f32) {
        if self.samples.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let mut sorted: Vec<f32> = self.samples.iter().copied().collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let min = sorted[0];
        let max = sorted[sorted.len() - 1];
        let avg = sorted.iter().sum::<f32>() / sorted.len() as f32;
        let mid = sorted.len() / 2;
        let median = if sorted.len().is_multiple_of(2) {
            (sorted[mid - 1] + sorted[mid]) * 0.5
        } else {
            sorted[mid]
        };
        (min, max, avg, median)
    }
}

/// Background resource monitor sampling RSS KB and CPU% off the UI thread every 1s.
pub struct ResourceMonitor {
    rss_kb: Arc<AtomicU64>,
    cpu_tenths: Arc<AtomicU64>,
}

impl ResourceMonitor {
    pub fn spawn() -> Self {
        let rss_kb = Arc::new(AtomicU64::new(0));
        let cpu_tenths = Arc::new(AtomicU64::new(0));
        let rss_tx = Arc::clone(&rss_kb);
        let cpu_tx = Arc::clone(&cpu_tenths);
        let pid = std::process::id().to_string();
        let _ = std::thread::Builder::new()
            .name("astra-perf-monitor".into())
            .spawn(move || loop {
                if let Ok(out) = std::process::Command::new("ps")
                    .args(["-o", "rss=,pcpu=", "-p", &pid])
                    .output()
                {
                    if let Ok(text) = std::str::from_utf8(&out.stdout) {
                        let mut parts = text.split_whitespace();
                        if let Some(rss) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                            rss_tx.store(rss, Ordering::Relaxed);
                        }
                        if let Some(cpu) = parts.next().and_then(|s| s.parse::<f64>().ok()) {
                            cpu_tx.store((cpu * 10.0).round().max(0.0) as u64, Ordering::Relaxed);
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(1));
            });
        Self { rss_kb, cpu_tenths }
    }

    pub fn rss_mb(&self) -> f32 {
        self.rss_kb.load(Ordering::Relaxed) as f32 / 1024.0
    }

    pub fn cpu_pct(&self) -> f32 {
        self.cpu_tenths.load(Ordering::Relaxed) as f32 / 10.0
    }
}
