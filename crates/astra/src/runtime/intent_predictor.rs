//! Markov navigation intent predictor for pre-warming likely next screens before the tap lands.

use std::collections::BTreeMap;

/// Tracks route-to-route transition counts to predict likely next destinations.
#[derive(Debug, Clone, Default)]
pub struct IntentPredictor {
    transitions: BTreeMap<String, BTreeMap<String, u32>>,
}

impl IntentPredictor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a real navigation transition from `from` -> `to`.
    pub fn record_transition(&mut self, from: impl Into<String>, to: impl Into<String>) {
        let from = from.into();
        let to = to.into();
        let row = self.transitions.entry(from).or_default();
        let count = row.entry(to).or_insert(0);
        *count = count.saturating_add(1);
    }

    /// Returns up to `limit` predicted next routes ranked by empirical probability.
    #[must_use]
    pub fn predict_next(&self, from: &str, limit: usize) -> Vec<(String, f32)> {
        let Some(row) = self.transitions.get(from) else {
            return Vec::new();
        };
        let total: u32 = row.values().copied().sum();
        if total == 0 || limit == 0 {
            return Vec::new();
        }
        let mut ranked: Vec<(String, f32)> = row
            .iter()
            .map(|(dest, &c)| (dest.clone(), c as f32 / total as f32))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(limit);
        ranked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicts_highest_probability_next_route() {
        let mut pred = IntentPredictor::new();
        pred.record_transition("home", "transfer");
        pred.record_transition("home", "transfer");
        pred.record_transition("home", "transfer");
        pred.record_transition("home", "settings");
        let top = pred.predict_next("home", 2);
        assert_eq!(top[0].0, "transfer");
        assert!((top[0].1 - 0.75).abs() < 1e-5);
        assert_eq!(top[1].0, "settings");
        assert!((top[1].1 - 0.25).abs() < 1e-5);
    }
}
