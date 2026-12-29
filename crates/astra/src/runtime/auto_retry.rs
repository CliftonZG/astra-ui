//! Double-submit guard using idempotency keys and cooldown windows.
//!
//! Solves a classic real-world pain point: users double-tapping "Pay Now" or "Submit"
//! on a slow connection and accidentally triggering duplicate actions.

use std::collections::BTreeMap;

/// Tracks recently fired action keys to suppress accidental duplicate submissions.
#[derive(Debug, Clone, Default)]
pub struct IdempotencyGuard {
    cooldown_ms: u64,
    in_flight: BTreeMap<String, u64>,
}

impl IdempotencyGuard {
    #[must_use]
    pub fn new(cooldown_ms: u64) -> Self {
        Self {
            cooldown_ms: cooldown_ms.max(1),
            in_flight: BTreeMap::new(),
        }
    }

    /// Returns `true` if `action_key` is allowed to proceed, marking it active at `now_ms`.
    pub fn try_acquire(&mut self, action_key: &str, now_ms: u64) -> bool {
        if let Some(&started_at) = self.in_flight.get(action_key) {
            if now_ms.saturating_sub(started_at) < self.cooldown_ms {
                return false;
            }
        }
        self.in_flight.insert(action_key.to_owned(), now_ms);
        true
    }

    /// Explicitly releases `action_key` once the request completes or fails.
    pub fn release(&mut self, action_key: &str) {
        self.in_flight.remove(action_key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppresses_double_submit_within_cooldown_and_allows_after_release() {
        let mut guard = IdempotencyGuard::new(1_500);
        assert!(guard.try_acquire("pay:order_42", 0));
        assert!(!guard.try_acquire("pay:order_42", 400));
        assert!(guard.try_acquire("pay:order_42", 1_500));
        guard.release("pay:order_42");
        assert!(guard.try_acquire("pay:order_42", 1_510));
    }
}
