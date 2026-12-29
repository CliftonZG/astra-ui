//! Automatic UX friction detector for rage-clicks and dead taps.
//!
//! Spots two classic invisible UI bugs in production or usability tests:
//! - **Rage clicks:** repeated rapid clicks on the same region because a control feels stuck.
//! - **Dead taps:** repeated clicks on non-interactive elements that *look* clickable.

/// Friction anomaly emitted when user interaction crosses a frustration threshold.
#[derive(Debug, Clone, PartialEq)]
pub enum FrictionSignal {
    RageClick { x: f32, y: f32, count: usize },
    DeadTap { node_id: Option<u64>, x: f32, y: f32, count: usize },
}

#[derive(Debug, Clone, Copy)]
struct TapSample {
    x: f32,
    y: f32,
    at_ms: u64,
    interactive: bool,
}

/// Sliding-window detector for rapid frustrated taps and dead-area clicks.
#[derive(Debug, Clone)]
pub struct FrictionDetector {
    window_ms: u64,
    radius_px: f32,
    threshold: usize,
    samples: Vec<TapSample>,
}

impl Default for FrictionDetector {
    fn default() -> Self {
        Self::new(1_200, 28.0, 3)
    }
}

impl FrictionDetector {
    #[must_use]
    pub fn new(window_ms: u64, radius_px: f32, threshold: usize) -> Self {
        Self {
            window_ms: window_ms.max(100),
            radius_px: radius_px.max(1.0),
            threshold: threshold.max(2),
            samples: Vec::new(),
        }
    }

    /// Records a pointer click and returns a [`FrictionSignal`] if a frustration cluster formed.
    pub fn record_click(
        &mut self,
        x: f32,
        y: f32,
        interactive: bool,
        node_id: Option<u64>,
        now_ms: u64,
    ) -> Option<FrictionSignal> {
        let cutoff = now_ms.saturating_sub(self.window_ms);
        self.samples.retain(|s| s.at_ms >= cutoff);
        self.samples.push(TapSample {
            x,
            y,
            at_ms: now_ms,
            interactive,
        });

        let r2 = self.radius_px * self.radius_px;
        let cluster: Vec<&TapSample> = self
            .samples
            .iter()
            .filter(|s| {
                let dx = s.x - x;
                let dy = s.y - y;
                dx * dx + dy * dy <= r2
            })
            .collect();

        if cluster.len() < self.threshold {
            return None;
        }
        let signal = if !interactive && cluster.iter().all(|s| !s.interactive) {
            FrictionSignal::DeadTap {
                node_id,
                x,
                y,
                count: cluster.len(),
            }
        } else {
            FrictionSignal::RageClick {
                x,
                y,
                count: cluster.len(),
            }
        };
        Some(signal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_rage_clicks_and_dead_taps() {
        let mut det = FrictionDetector::default();
        assert!(det.record_click(100.0, 100.0, true, Some(1), 0).is_none());
        assert!(det.record_click(105.0, 102.0, true, Some(1), 300).is_none());
        assert!(matches!(
            det.record_click(103.0, 99.0, true, Some(1), 600),
            Some(FrictionSignal::RageClick { count: 3, .. })
        ));

        let mut dead = FrictionDetector::default();
        assert!(dead.record_click(20.0, 20.0, false, Some(7), 0).is_none());
        assert!(dead.record_click(22.0, 20.0, false, Some(7), 200).is_none());
        assert!(matches!(
            dead.record_click(21.0, 21.0, false, Some(7), 400),
            Some(FrictionSignal::DeadTap { count: 3, node_id: Some(7), .. })
        ));
    }
}
